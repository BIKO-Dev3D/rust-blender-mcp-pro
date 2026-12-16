//! Camera playblast. Blender supplies evaluated camera matrices, GPU pixels and its audio mix.
//! Rust owns timing, streaming, verification and cleanup. No frame files or render operators.
use crate::{
    ctx,
    error::{OpResult, invalid},
    kwargs,
    px::{Obj, Px, Saved, bpy},
    runtime,
};
use anyhow::{Context, Result, ensure};
use bmcp_proto::{RecordViewportArgs, Reply};
use pyo3::prelude::*;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

const W: usize = 720;
const H: usize = 1280;
const FPS: f64 = 30.;
const MAX: usize = 1800;
pub(crate) mod live;

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn cmd(bin: &str) -> Command {
    let mut c = Command::new(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c.args(["-hide_banner", "-loglevel", "error"])
        .stdin(Stdio::null());
    c
}
fn checked(result: std::process::Output) -> Result<Vec<u8>> {
    ensure!(
        result.status.success(),
        "Media process failed: {}",
        String::from_utf8_lossy(&result.stderr)
            .chars()
            .take(500)
            .collect::<String>()
    );
    Ok(result.stdout)
}
fn probe(path: &Path) -> Result<Value> {
    let bytes=checked(cmd("ffprobe").args(["-threads","6","-count_frames","-show_entries","stream=codec_type,codec_name,width,height,avg_frame_rate,nb_read_frames,duration,start_time,sample_rate","-of","json"]).arg(path).output().context("ffprobe is required on PATH")?)?;
    Ok(serde_json::from_slice(&bytes)?)
}
fn seconds(s: &Value, key: &str) -> Result<f64> {
    Ok(s[key]
        .as_str()
        .context("Missing media timestamp")?
        .parse()?)
}
fn verify(p: &Value, n: usize) -> Result<Value> {
    verify_size(p, n, W, H)
}
fn verify_size(p: &Value, n: usize, width: usize, height: usize) -> Result<Value> {
    let streams = p["streams"].as_array().context("No media streams")?;
    ensure!(
        streams.len() == 2,
        "Expected exactly one video and one audio stream"
    );
    let v = streams
        .iter()
        .find(|x| x["codec_type"] == "video")
        .context("Missing video")?;
    let a = streams
        .iter()
        .find(|x| x["codec_type"] == "audio")
        .context("Missing audio")?;
    ensure!(
        v["codec_name"] == "h264"
            && v["width"] == width
            && v["height"] == height
            && v["avg_frame_rate"] == "30/1"
            && a["codec_name"] == "aac"
            && a["sample_rate"] == "48000",
        "Unexpected output format: {p}"
    );
    let got: usize = v["nb_read_frames"]
        .as_str()
        .context("Missing frame count")?
        .parse()?;
    ensure!(
        got == n,
        "Expected {n} frames, decoded {got}, dropped {}",
        n.saturating_sub(got)
    );
    let duration = seconds(v, "duration")?;
    let drift = (seconds(a, "duration")? - duration)
        .abs()
        .max((seconds(a, "start_time")? - seconds(v, "start_time")?).abs());
    ensure!(
        (duration - n as f64 / FPS).abs() < 0.001 && drift <= 0.022,
        "Stream timing mismatch ({drift:.4}s)"
    );
    Ok(
        json!({"frames":got,"dropped":n-got,"seconds":(duration*1000.).round()/1000.,"av_delta_ms":(drift*1000.).round() as u64}),
    )
}
fn count(start: i32, end: i32, rate: f64) -> Result<usize> {
    ensure!(
        start <= end && rate.is_finite() && rate > 0.,
        "Invalid frame range or scene FPS"
    );
    let n = ((i64::from(end) - i64::from(start) + 1) as f64 * FPS / rate).round() as usize;
    ensure!(
        (1..=MAX).contains(&n),
        "Choose a range producing 1–{MAX} frames at 30 fps"
    );
    Ok(n)
}
fn destination(a: &RecordViewportArgs, blend: &str, id: &str) -> Result<PathBuf> {
    let path = match &a.output {
        Some(s) => PathBuf::from(s),
        None => {
            let parent = if blend.is_empty() {
                std::env::temp_dir()
            } else {
                Path::new(blend)
                    .parent()
                    .context("No project directory")?
                    .to_owned()
            };
            parent.join(format!("viewport-{}-{}-{id}.mp4", a.start, a.end))
        }
    };
    ensure!(
        path.is_absolute()
            && path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("mp4"))
            && path.parent().is_some_and(Path::is_dir),
        "Use an absolute .mp4 path in an existing directory"
    );
    ensure!(!path.try_exists()?, "Output exists. Choose a new MP4 name");
    Ok(path)
}
fn loudness_report(log: &str) -> Result<Value> {
    let start = log.rfind('{').context("Audio analysis failed")?;
    let end = log[start..].find('}').context("Incomplete audio report")? + start;
    Ok(serde_json::from_str(&log[start..=end])?)
}
// Fast path only for an unmodified, single local WAV. Unknown Blender RNA
// or a nontrivial timeline always goes through Blender's own mixdown.
fn plain_wav(scene: &Obj<'_>, a: &RecordViewportArgs, raw: &Path) -> Result<()> {
    let editor = scene.g("sequence_editor")?;
    let strips = editor.g("strips_all")?;
    ensure!(
        strips.len()? == 1
            && scene.b("use_audio")?
            && scene.f("audio_volume")? == 1.
            && scene.opt("animation_data")?.is_none()
    );
    let t = strips.get_item(0)?;
    ensure!(
        t.string("type")? == "SOUND" && !t.b("mute")? && t.f("volume")? == 1. && t.f("pan")? == 0.
    );
    for field in [
        "sound_offset",
        "content_trim_start",
        "content_trim_end",
        "left_handle_offset",
        "right_handle_offset",
    ] {
        ensure!(t.f(field)? == 0.);
    }
    ensure!(t.g("modifiers")?.len()? == 0 && t.g("retiming_keys")?.len()? == 0);
    for channel in editor.g("channels")?.each()? {
        ensure!(!channel.b("mute")?);
    }
    for obj in scene.g("objects")?.each()? {
        ensure!(obj.string("type")? != "SPEAKER" && obj.opt("instance_collection")?.is_none());
    }
    let sound = t.g("sound")?;
    ensure!(
        sound.opt("packed_file")?.is_none()
            && !sound.b("use_mono")?
            && sound.opt("library")?.is_none()
    );
    let path = PathBuf::from(sound.string("filepath")?);
    ensure!(
        path.is_absolute()
            && path.is_file()
            && path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("wav"))
    );
    let origin = t.f("content_start")?;
    ensure!(
        origin == t.f("left_handle")?
            && origin <= a.start as f64
            && t.f("right_handle")? > a.end as f64
    );
    let render = scene.g("render")?;
    let rate = render.f("fps")? / render.f("fps_base")?;
    let begin = (a.start as f64 - origin) / rate;
    let length = (a.end as f64 + 1. - a.start as f64) / rate;
    let temp = raw.with_extension("direct.wav");
    checked(
        cmd("ffmpeg")
            .args([
                "-protocol_whitelist",
                "file",
                "-f",
                "wav",
                "-ss",
                &format!("{begin:.9}"),
                "-i",
            ])
            .arg(path)
            .args([
                "-t",
                &format!("{length:.9}"),
                "-ac",
                "2",
                "-ar",
                "48000",
                "-c:a",
                "pcm_s16le",
            ])
            .arg(&temp)
            .output()?,
    )?;
    ensure!((seconds(&probe(&temp)?["streams"][0], "duration")? - length).abs() < 0.001);
    fs::rename(temp, raw)?;
    Ok(())
}

fn mix(
    py: Python<'_>,
    api: &Obj<'_>,
    scene: &Obj<'_>,
    a: &RecordViewportArgs,
    dir: &Path,
    n: usize,
) -> Result<(PathBuf, bool)> {
    let raw = dir.join("mix.wav");
    let direct = plain_wav(scene, a, &raw).is_ok();
    if !direct {
        let mut old = Saved::default();
        let capture = (|| -> Result<()> {
            if scene.b("use_preview_range")? {
                old.set(scene, "use_preview_range", false)?;
            }
            old.set(scene, "frame_start", a.start)?;
            old.set(scene, "frame_end", a.end)?;
            let status=api.path("ops.sound.mixdown")?.call((),Some(&kwargs!(py,
     "filepath"=>raw.to_string_lossy().as_ref(),"check_existing"=>false,"container"=>"WAV","codec"=>"PCM","format"=>"S16","channels"=>"STEREO","mixrate"=>48000,"accuracy"=>1024)))?;
            ensure!(
                status.contains("FINISHED")?,
                "Blender audio mixdown cancelled"
            );
            Ok(())
        })();
        old.restore();
        capture?;
    }
    let wav = dir.join("master.wav");
    let samples = n * 1600;
    let input = probe(&raw)?;
    let src = seconds(&input["streams"][0], "duration")?;
    ensure!(
        (src - n as f64 / FPS).abs() < 0.06,
        "Mixdown length {src}s does not match the selected range"
    );
    // Normalize only the combined scene mix. Reject silence before capturing any images.
    let analysis = cmd("ffmpeg")
        .args(["-loglevel", "info", "-i"])
        .arg(&raw)
        .args([
            "-af",
            "loudnorm=I=-14:TP=-1.5:LRA=11:print_format=json",
            "-f",
            "null",
            "-",
        ])
        .output()
        .context("FFmpeg is required on PATH")?;
    let log = String::from_utf8_lossy(&analysis.stderr);
    let m = loudness_report(&log)?;
    let loud = seconds(&m, "input_i")?;
    ensure!(
        loud.is_finite(),
        "No measurable audio. Select a longer range with unmuted voice, music and SFX"
    );
    let filter = format!(
        "loudnorm=I=-14:TP=-1.5:LRA=11:measured_I={loud}:measured_TP={}:measured_LRA={}:measured_thresh={}:offset={}:linear=true,aresample=48000,apad,atrim=end_sample={samples}",
        seconds(&m, "input_tp")?,
        seconds(&m, "input_lra")?,
        seconds(&m, "input_thresh")?,
        seconds(&m, "target_offset")?
    );
    checked(
        cmd("ffmpeg")
            .arg("-i")
            .arg(&raw)
            .args(["-af", &filter, "-c:a", "pcm_s16le"])
            .arg(&wav)
            .output()?,
    )?;
    Ok((wav, direct))
}
struct Worker(Option<Child>);
impl Drop for Worker {
    fn drop(&mut self) {
        if let Some(c) = self.0.as_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
impl Worker {
    fn start(size: &str, sampled: bool, frames: usize) -> Result<Self> {
        let child = cmd("ffmpeg")
            .args([
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-video_size",
                size,
                "-framerate",
                if sampled { "10" } else { "30" },
                "-i",
                "pipe:0",
                "-vf",
                if sampled {
                    "vflip,format=yuv420p,fps=30"
                } else {
                    "vflip,format=yuv420p"
                },
                "-frames:v",
                &frames.to_string(),
                "-c:v",
                "h264_nvenc",
                "-preset",
                "p4",
                "-b:v",
                "40M",
                "-bf",
                "0",
                "-g",
                "30",
                "-f",
                "h264",
                "pipe:1",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        Ok(Self(Some(child)))
    }
}
// In preview each camera sample owns three output timestamps, except the
// final partial group. Keep the 30 Hz audio timeline and exact inclusive end.
fn lane_frames(start: usize, end: usize, n: usize, stride: usize) -> usize {
    (end * stride).min(n) - start * stride
}
fn encode(
    n: usize,
    width: usize,
    height: usize,
    sampled: bool,
    mut draw: impl FnMut(usize) -> Result<Vec<u8>>,
    audio: &Path,
    out: &Path,
) -> Result<Vec<(usize, Vec<u8>)>> {
    let stride = if sampled { 3 } else { 1 };
    let samples = n.div_ceil(stride);
    let mut mux = Worker(Some(
        cmd("ffmpeg")
            .args([
                "-fflags",
                "+genpts",
                "-framerate",
                "30",
                "-f",
                "h264",
                "-i",
                "pipe:0",
                "-i",
            ])
            .arg(audio)
            .args([
                "-map",
                "0:v:0",
                "-map",
                "1:a:0",
                "-c:v",
                "copy",
                "-c:a",
                "aac",
                "-b:a",
                "192k",
                "-video_track_timescale",
                "30",
                "-movflags",
                "+faststart",
            ])
            .arg(out)
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?,
    ));
    let mut mux_in = mux.0.as_mut().unwrap().stdin.take().unwrap();
    let mut refs = Vec::new();
    // Bound compressed buffers and keep camera evaluation in monotonically increasing order.
    std::thread::scope(|scope| -> Result<()> {
        let mut pending = Vec::<std::thread::ScopedJoinHandle<Result<Vec<u8>>>>::new();
        let chunk = if sampled { 72 } else { 36 };
        for first in (0..samples).step_by(chunk) {
            let total = (samples - first).min(chunk);
            let lanes = total.min(3);

            // Draw in timeline order. Bound raw memory to two chunks.
            let mut blocks = Vec::new();
            for lane in 0..lanes {
                let mut block = Vec::new();
                let begin = first + lane * total / lanes;
                let end = first + (lane + 1) * total / lanes;
                for i in begin..end {
                    ensure!(!runtime::cancelled(), "Recording cancelled");
                    let frame = draw(i * stride)?;
                    ensure!(
                        frame.len() == width * height * 4,
                        "Unexpected GPU readback size {}",
                        frame.len()
                    );
                    for target in [0, n / 2, n - 1] {
                        if target / stride == i {
                            refs.push((target, frame.clone()));
                        }
                    }
                    block.push(frame);
                }
                blocks.push((block, lane_frames(begin, end, n, stride)));
            }
            for job in pending.drain(..) {
                mux_in.write_all(
                    &job.join()
                        .map_err(|_| anyhow::anyhow!("NVENC worker panicked"))??,
                )?;
            }
            pending = blocks
                .into_iter()
                .map(|(block, frames)| {
                    scope.spawn(move || -> Result<Vec<u8>> {
                        let mut worker =
                            Worker::start(&format!("{width}x{height}"), sampled, frames)?;
                        let mut input = worker.0.as_mut().unwrap().stdin.take().unwrap();
                        std::thread::scope(|writer| {
                            let feed = writer.spawn(move || -> std::io::Result<()> {
                                for frame in block {
                                    input.write_all(&frame)?;
                                }
                                Ok(())
                            });
                            let bytes = checked(worker.0.take().unwrap().wait_with_output()?)?;
                            feed.join()
                                .map_err(|_| anyhow::anyhow!("Frame writer panicked"))??;
                            Ok(bytes)
                        })
                    })
                })
                .collect();
        }
        for job in pending {
            mux_in.write_all(
                &job.join()
                    .map_err(|_| anyhow::anyhow!("NVENC worker panicked"))??,
            )?;
        }
        Ok(())
    })?;
    drop(mux_in);
    checked(mux.0.take().unwrap().wait_with_output()?)?;
    Ok(refs)
}

// Decode the first, middle and last pictures independently using NVIDIA hardware.
// Compare the encoded luminance against the untouched bottom-up GPU buffers.
fn verify_pixels(
    out: &Path,
    refs: Vec<(usize, Vec<u8>)>,
    width: usize,
    height: usize,
) -> Result<()> {
    std::thread::scope(|scope| {
        let workers: Vec<_> = refs
            .into_iter()
            .map(|(i, raw)| {
                scope.spawn(move || -> Result<()> {
                    // Seek to a nearby keyframe. Accurate input seeking decodes to the
                    // requested timestamp. Round down so a fractional tick is never skipped.
                    let position = format!("{}us", i * 1_000_000 / 30);
                    let decoded = checked(
                        cmd("ffmpeg")
                            .args(["-ss", &position, "-c:v", "h264_cuvid", "-i"])
                            .arg(out)
                            .args([
                                "-an",
                                "-vf",
                                "format=rgba",
                                "-frames:v",
                                "1",
                                "-threads",
                                "1",
                                "-f",
                                "rawvideo",
                                "pipe:1",
                            ])
                            .output()?,
                    )?;
                    ensure!(decoded.len() == raw.len(), "Missing decoded QC frame {i}");
                    let mut total = 0f64;
                    for (row, reference) in decoded
                        .chunks_exact(4 * width)
                        .zip(raw.chunks_exact(4 * width).rev())
                    {
                        for (p, q) in row.chunks_exact(4).zip(reference.chunks_exact(4)) {
                            let luma = |p: &[u8]| {
                                0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64
                            };
                            total += (luma(p) - luma(q)).powi(2);
                        }
                    }
                    let psnr = 10. * (255. * 255. * (width * height) as f64 / total).log10();
                    ensure!(psnr >= 30., "QC frame {i} has low luma PSNR {psnr:.2} dB");
                    Ok(())
                })
            })
            .collect();
        for worker in workers {
            worker
                .join()
                .map_err(|_| anyhow::anyhow!("QC worker panicked"))??;
        }
        Ok(())
    })
}

pub fn run(py: Python<'_>, a: &RecordViewportArgs) -> OpResult {
    if a.live {
        return Err(invalid(
            "Live playback requires a standalone interactive call",
        ));
    }
    record(py, a)
        .map(|data| Reply::text(data.to_string()))
        .map_err(|e| invalid(format!("record_viewport: {e:#}")))
}
fn record(py: Python<'_>, a: &RecordViewportArgs) -> Result<Value> {
    let api = bpy(py)?;
    let ctx = api.g("context")?;
    ensure!(
        !api.g("app")?.b("background")? && ctx.path("window_manager.windows")?.len()? == 1,
        "Choose one interactive window with a 3D viewport"
    );
    let _ov = ctx::enter(py)?;
    let area = ctx.opt("area")?.context("Open a 3D viewport")?;
    ensure!(area.string("type")? == "VIEW_3D", "Open a 3D viewport");
    let space = area.path("spaces.active")?;
    let region = ctx.g("region")?;
    let layer = ctx.g("view_layer")?;
    let scene = ctx.g("scene")?;
    let render = scene.g("render")?;
    ensure!(
        !ctx.g("screen")?.b("is_animation_playing")?,
        "Pause playback first"
    );
    ensure!(
        scene.opt("camera")?.is_some(),
        "Scene needs an active camera"
    );
    ensure!(
        a.start as i64 >= scene.i("frame_start")? && a.end as i64 <= scene.i("frame_end")?,
        "Range must be inside scene start and end"
    );
    let rate = render.f("fps")? / render.f("fps_base")?;
    let n = count(a.start, a.end, rate)?;
    if a.preview {
        ensure!(
            (rate - 30.).abs() < 1e-6,
            "Native preview requires a 30 fps timeline"
        );
        ensure!(
            space.g("shading")?.string("type")? != "RENDERED",
            "Choose solid or material preview shading for native preview"
        );
        ensure!(
            !space.g("overlay")?.b("show_overlays")?,
            "Hide overlays for clean native preview. Your view was left unchanged."
        );
    }
    let id = crate::transport::random_hex(8)?;
    let path = destination(a, &api.g("data")?.string("filepath")?, &id)?;
    let folder = path.parent().unwrap().join(format!(".bmcp-{id}"));
    fs::create_dir(&folder)?;
    let dir = Temp(folder);
    let out = dir.0.join("preview.mp4");
    let mut profile = [0u128; 4];
    let mut direct = false;
    let mut sampled_frames = 0usize;
    let original = scene.i("frame_current")?;
    let subframe = scene.f("frame_subframe")?;
    let mut old = Saved::default();
    let result = (|| -> Result<Vec<(usize, Vec<u8>)>> {
        let tm = std::time::Instant::now();
        let (audio, used_direct) = mix(py, &api, &scene, a, &dir.0, n)?;
        direct = used_direct;
        let mix_ms = tm.elapsed().as_millis();
        let gpu = py.import("gpu")?;
        let off = gpu
            .getattr("types")?
            .getattr("GPUOffScreen")?
            .call1((W, H))?;
        let shading = space.g("shading")?;
        if shading.string("type")? == "RENDERED" {
            old.set(&shading, "type", "SOLID")?;
        }
        if !a.preview {
            old.set(&space.g("overlay")?, "show_overlays", false)?;
            old.set(&space, "show_gizmo", false)?;
        }
        let display = scene.g("display")?;
        if !a.preview
            && shading.string("type")? == "SOLID"
            && display.string("viewport_aa")? == "FXAA"
        {
            old.set(&display, "render_aa", "FXAA")?;
        }
        let mut eval_ms = std::time::Duration::ZERO;
        let mut draw_ms = eval_ms;
        let mut read_ms = eval_ms;
        let advance = |time: f64| -> Result<()> {
            scene.call_method(
                "frame_set",
                (time.floor() as i32,),
                Some(&kwargs!(py,"subframe"=>time-time.floor())),
            )?;
            Ok(())
        };
        let draw = |i: usize| -> Result<Vec<u8>> {
            let t = std::time::Instant::now();
            let time = (a.start as f64 + i as f64 * rate / FPS).min(a.end as f64);
            if !a.preview || i == 0 {
                advance(time)?;
            }
            let deps = ctx.call_method0("evaluated_depsgraph_get")?;
            if a.preview {
                ensure!(
                    deps.g("scene_eval")?.i("frame_current")? == time.floor() as i64,
                    "Stale evaluated frame at {time}"
                );
                ensure!(i == sampled_frames * 3, "Out of sequence camera sample");
                sampled_frames += 1;
            }
            let camera = scene.g("camera")?.call_method1("evaluated_get", (&deps,))?;
            ensure!(
                matches!(
                    camera.path("data.type")?.extract::<String>()?.as_str(),
                    "ORTHO" | "PERSP"
                ),
                "Unsupported panoramic camera"
            );
            let view = camera
                .g("matrix_world")?
                .call_method0("normalized")?
                .call_method0("inverted")?;
            let projection = camera.call_method(
                "calc_matrix_camera",
                (&deps,),
                Some(&kwargs!(py,"x"=>W,"y"=>H)),
            )?;
            eval_ms += t.elapsed();
            let t = std::time::Instant::now();
            off.call_method(
                "draw_view3d",
                (&scene, &layer, &space, &region, view, projection),
                Some(&kwargs!(py,"do_color_management"=>true,"draw_background"=>true)),
            )?;
            draw_ms += t.elapsed();
            // The offscreen retains its last image until the next draw. Let Blender
            // evaluate the following sample while the GPU finishes this image.
            if a.preview && i + 3 < n {
                let t = std::time::Instant::now();
                advance(a.start as f64 + (i + 3) as f64)?;
                eval_ms += t.elapsed();
            }
            let t = std::time::Instant::now();
            let pixels = off.g("texture_color")?.call_method0("read")?;
            let frame = pyo3::buffer::PyBuffer::<u8>::get(&pixels)?.to_vec(py)?;
            read_ms += t.elapsed();
            Ok(frame)
        };
        let result = encode(n, W, H, a.preview, draw, &audio, &out);
        profile = [
            mix_ms,
            eval_ms.as_millis(),
            draw_ms.as_millis(),
            read_ms.as_millis(),
        ];
        off.call_method0("free")?;
        result
    })();
    old.restore();
    if scene.i("frame_current")? != original || scene.f("frame_subframe")? != subframe {
        scene.call_method(
            "frame_set",
            (original,),
            Some(&kwargs!(py,"subframe"=>subframe)),
        )?;
    }
    let refs = result?;
    let qc = std::time::Instant::now();
    let (mut report, level) = std::thread::scope(|s| -> Result<(Value, f64)> {
        let media = s.spawn(|| probe(&out));
        let loudness = s.spawn(|| verify_audio(&out));
        verify_pixels(&out, refs, W, H)?;
        let report = verify(
            &media
                .join()
                .map_err(|_| anyhow::anyhow!("Probe thread failed"))??,
            n,
        )?;
        let level = loudness
            .join()
            .map_err(|_| anyhow::anyhow!("Audio check failed"))??;
        Ok((report, level))
    })?;
    if a.preview {
        report["qc_ms"] = json!(qc.elapsed().as_millis());
        ensure!(sampled_frames == n.div_ceil(3), "Missing camera samples");
        report["samples"] = json!(sampled_frames);
        report["hold_frames"] = json!(n - sampled_frames);
        report["source_px"] = json!([W, H]);
        report["sample_fps"] = json!(10);
    }
    publish_verified(&out, &path, &mut report, level)?;
    report["audio"] = json!(if direct { "wav" } else { "mix" });
    report["ms_audio_eval_draw_read"] = json!(profile);
    Ok(report)
}
fn publish(out: &Path, path: &Path, report: &mut Value) -> Result<()> {
    ensure!(!runtime::cancelled(), "Recording cancelled");
    publish_verified(out, path, report, verify_audio(out)?)
}
fn verify_audio(out: &Path) -> Result<f64> {
    let scan = cmd("ffmpeg")
        .args(["-loglevel", "info", "-i"])
        .arg(&out)
        .args([
            "-vn",
            "-af",
            "loudnorm=I=-14:TP=-1.5:LRA=11:print_format=json",
            "-f",
            "null",
            "-",
        ])
        .output()?;
    ensure!(scan.status.success(), "Audio QC failed");
    let level = seconds(
        &loudness_report(&String::from_utf8_lossy(&scan.stderr))?,
        "input_i",
    )?;
    ensure!(
        (level + 14.).abs() <= 0.5,
        "Audio QC measured {level} LUFS, expected -14 ±0.5"
    );
    Ok(level)
}
fn publish_verified(out: &Path, path: &Path, report: &mut Value, level: f64) -> Result<()> {
    ensure!(!runtime::cancelled(), "Recording cancelled");
    fs::hard_link(out, path).context("Cannot publish MP4 without overwriting an existing file")?;
    report["path"] = json!(path);
    report["lufs"] = json!(level);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_lanes_preserve_duration() {
        for n in 1usize..=MAX {
            for stride in [1, 3] {
                let samples = n.div_ceil(stride);
                let mut count = 0;
                let chunk = if stride == 3 { 72 } else { 36 };
                for first in (0..samples).step_by(chunk) {
                    let total = (samples - first).min(chunk);
                    let lanes = total.min(3);
                    for lane in 0..lanes {
                        let len = lane_frames(
                            first + lane * total / lanes,
                            first + (lane + 1) * total / lanes,
                            n,
                            stride,
                        );
                        assert!(len > 0);
                        count += len;
                    }
                }
                assert_eq!(count, n);
            }
        }
    }
    #[test]
    fn parse_loudnorm() {
        assert_eq!(
            loudness_report("log {\"input_i\":\"-14\"} trailing stats").unwrap()["input_i"],
            "-14"
        );
    }
    #[test]
    fn ranges() {
        assert_eq!(count(31, 90, 30.).unwrap(), 60);
        assert_eq!(count(1, 24, 24.).unwrap(), 30);
        assert_eq!(count(1, 60, 60.).unwrap(), 30);
        assert!(count(5, 2, 30.).is_err());
        assert!(count(i32::MIN, i32::MAX, 30.).is_err());
    }
    #[test]
    fn media_validation() {
        let mut p = json!({"streams":[{"codec_type":"video","codec_name":"h264","nb_read_frames":"30","avg_frame_rate":"30/1","width":720,"height":1280,"start_time":"0","duration":"1"},{"codec_type":"audio","codec_name":"aac","sample_rate":"48000","duration":"1","start_time":"0"}]});
        assert!(verify(&p, 30).is_ok());
        assert!(verify(&p, 31).is_err());
        p["streams"][1]["start_time"] = json!("0.100");
        assert!(verify(&p, 30).is_err());
        p["streams"][1] = Value::Null;
        assert!(verify(&p, 30).is_err());
    }
}
