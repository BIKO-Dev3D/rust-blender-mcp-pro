//! Real playback. The draw handler only reads the already displayed camera rectangle.
//! The normal bridge timer owns the operation until playback and cleanup finish.
use super::*;
use crate::transport::{Job, Shared};
use bmcp_proto::{BridgeMsg, FailKind, Failure, Op};
use crossbeam_channel::{Sender, bounded};
use std::{cell::RefCell, thread::JoinHandle, time::Instant};
const WIDTH: usize = 540;
const HEIGHT: usize = 960;
type Frame = (usize, Vec<u8>);
#[cfg(windows)]
mod window;
struct Capture {
    args: RecordViewportArgs,
    n: usize,
    original: i64,
    sub: f64,
    scene: Py<PyAny>,
    undo: Vec<(Py<PyAny>, &'static str, Py<PyAny>)>,
    handler: Option<Py<PyAny>>,
    source: (usize, usize),
    playing: bool,
    region: u64,
    tx: Option<Sender<Frame>>,
    encoder: Option<JoinHandle<Result<()>>>,
    path: PathBuf,
    folder: Temp,
    started: Instant,
    stamps: Vec<usize>,
    saw_picture: bool,
    presented: Option<(usize, i32, i32, i32, i32)>,
    #[cfg(windows)]
    camera: Option<window::Camera>,
    #[cfg(windows)]
    since: i64,
    error: Option<String>,
    end: bool,
    ready: bool,
    direct: bool,
}
thread_local! {
 static LIVE:RefCell<Option<Capture>>=const{RefCell::new(None)};
 static PENDING:RefCell<Option<Job>>=const{RefCell::new(None)};
}
pub fn active() -> bool {
    PENDING.with_borrow(Option::is_some)
}
pub fn defer(job: Job) {
    PENDING.set(Some(job))
}

// Project the camera's physical gate using Blender's current view matrix.
// Do not alter camera zoom, pan, lens, editor size or workspace.
fn camera_rect(py: Python<'_>, ctx: &Obj<'_>) -> Result<(i64, i64, usize, usize)> {
    let scene = ctx.g("scene")?;
    let region = ctx.g("region")?;
    let rv = ctx.g("region_data")?;
    ensure!(
        rv.string("view_perspective")? == "CAMERA",
        "Open camera view before live recording"
    );
    let cam = ctx.path("space_data.camera")?;
    ensure!(
        cam.eq(scene.g("camera")?)?,
        "Viewport must show the active scene camera"
    );
    let data = cam.g("data")?;
    ensure!(
        matches!(data.string("type")?.as_str(), "ORTHO" | "PERSP"),
        "Unsupported panoramic camera"
    );
    let (w, h) = (region.i("width")?, region.i("height")?);
    let proj = rv.g("perspective_matrix")?.call_method1(
        "__matmul__",
        (cam.g("matrix_world")?.call_method0("normalized")?,),
    )?;
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for corner in data
        .call_method("view_frame", (), Some(&kwargs!(py,"scene"=>&scene)))?
        .each()?
    {
        let p = proj.call_method1("__matmul__", (corner.call_method0("to_4d")?,))?;
        let depth = p.f("w")?;
        ensure!(depth > 0., "Camera frame behind view");
        for (j, v) in [p.f("x")?, p.f("y")?].iter().enumerate() {
            let px = (v / depth + 1.) * 0.5 * [w, h][j] as f64;
            ensure!(px.is_finite(), "Invalid projected camera");
            lo[j] = lo[j].min(px);
            hi[j] = hi[j].max(px);
        }
    }
    let (x, y) = (lo[0].ceil() as i64, lo[1].ceil() as i64);
    let (right, top) = (hi[0].floor() as i64, hi[1].floor() as i64);
    ensure!(
        x >= 0 && y >= 0 && right <= w && top <= h && right - x >= 16 && top - y >= 16,
        "The entire camera must be visible for live capture"
    );
    Ok((x, y, (right - x) as usize, (top - y) as usize))
}
fn resize(pixels: Vec<u8>, w: usize, h: usize) -> Result<Vec<u8>> {
    if (w, h) == (WIDTH, HEIGHT) {
        return Ok(pixels);
    }
    let img =
        image::RgbaImage::from_raw(w as u32, h as u32, pixels).context("Invalid source image")?;
    Ok(image::imageops::resize(
        &img,
        WIDTH as u32,
        HEIGHT as u32,
        image::imageops::FilterType::Triangle,
    )
    .into_raw())
}
pub fn begin(py: Python<'_>, job: &Job) -> Result<()> {
    ensure!(cfg!(windows), "Live window capture requires Windows");
    let Op::RecordViewport(a) = &job.op else {
        anyhow::bail!("Expected recording")
    };
    ensure!(!a.preview, "Choose either preview or live");
    let api = bpy(py)?;
    let ctx = api.g("context")?;
    ensure!(
        !api.g("app")?.b("background")? && ctx.path("window_manager.windows")?.len()? == 1,
        "Choose one interactive window"
    );
    let ov = ctx::enter(py)?;
    ensure!(
        ctx.path("area.type")?.extract::<String>()? == "VIEW_3D"
            && !ctx.g("screen")?.b("is_animation_playing")?,
        "Pause playback and open a 3D view"
    );
    let scene = ctx.g("scene")?;
    let render = scene.g("render")?;
    let rate = render.f("fps")? / render.f("fps_base")?;
    ensure!((rate - 30.).abs() < 1e-6, "Live requires 30 fps");
    ensure!(
        (render.f("resolution_x")? * render.f("pixel_aspect_x")?
            / (render.f("resolution_y")? * render.f("pixel_aspect_y")?)
            - 0.5625)
            .abs()
            < 0.00001,
        "Live requires a 9:16 camera"
    );
    ensure!(
        scene.opt("camera")?.is_some() && scene.string("sync_mode")? == "AUDIO_SYNC",
        "Select camera and Audio Sync playback"
    );
    ensure!(
        a.start as i64 >= scene.i("frame_start")? && a.end as i64 <= scene.i("frame_end")?,
        "Range outside scene"
    );
    ensure!(
        !scene.b("use_preview_range")?,
        "Disable preview range first"
    );
    let n = count(a.start, a.end, rate)?;
    let id = crate::transport::random_hex(8)?;
    let path = destination(a, &api.g("data")?.string("filepath")?, &id)?;
    let root = path.parent().unwrap().join(format!(".bmcp-{id}"));
    fs::create_dir(&root)?;
    let folder = Temp(root);
    let out = folder.0.join("preview.mp4");
    let (audio, direct) = mix(py, &api, &scene, a, &folder.0, n)?;
    let original = scene.i("frame_current")?;
    let sub = scene.f("frame_subframe")?;
    let (_, _, sw, sh) = camera_rect(py, &ctx)?;
    drop(ov);
    let (tx, rx) = bounded::<Frame>(40);
    let encoder = std::thread::Builder::new()
        .name("live-nvenc".into())
        .spawn(move || {
            let mut previous: Option<Vec<u8>> = None;
            let mut next = None;
            encode(
                n,
                WIDTH,
                HEIGHT,
                false,
                |i| {
                    if next.is_none() {
                        next = Some(rx.recv().context("Live stream cancelled")?);
                    }
                    if next.as_ref().is_some_and(|(stamp, _)| *stamp == i) {
                        previous = Some(resize(next.take().context("Missing sample")?.1, sw, sh)?);
                    }

                    previous.clone().context("Missing first frame")
                },
                &audio,
                &out,
            )
            .and_then(|refs| verify_pixels(&out, refs, WIDTH, HEIGHT))
        })?;

    LIVE.set(Some(Capture {
        args: a.clone(),
        n,
        original,
        sub,
        scene: scene.unbind(),
        undo: vec![],
        handler: None,
        source: (sw, sh),
        playing: false,
        region: 0,
        tx: Some(tx),
        encoder: Some(encoder),
        path,
        folder,
        started: Instant::now(),
        stamps: vec![],
        saw_picture: false,
        presented: None,
        #[cfg(windows)]
        camera: None,
        #[cfg(windows)]
        since: 0,
        error: None,
        end: false,
        ready: false,
        direct,
    }));
    Ok(())
}

impl Capture {
    fn set<'py, T: IntoPyObject<'py>>(
        &mut self,
        obj: &Obj<'py>,
        key: &'static str,
        value: T,
    ) -> Result<()> {
        let v = obj.g(key)?;
        if !v.is_truthy()? {
            return Ok(());
        }
        self.undo.push((obj.clone().unbind(), key, v.unbind()));
        obj.setattr(key, value)?;
        Ok(())
    }
    fn setup(&mut self, py: Python<'_>, ctx: &Obj<'_>) -> Result<()> {
        let region = ctx.g("region")?;
        self.region = region.call_method0("as_pointer")?.extract()?;
        let api = bpy(py)?;
        let space = ctx.g("space_data")?;

        let scene = ctx.g("scene")?;
        self.set(&space.g("overlay")?, "show_overlays", false)?;
        self.set(&space, "show_gizmo", false)?;
        scene.call_method1("frame_set", (self.args.start,))?;
        #[cfg(windows)]
        {
            let win = ctx.g("window")?;
            self.camera = Some(window::Camera::open(
                win.i("width")? as i32,
                win.i("height")? as i32,
                self.source,
            )?);
        }
        let cb = wrap_pyfunction!(on_draw, py)?;
        self.handler = Some(
            api.path("types.SpaceView3D.draw_handler_add")?
                .call1((cb, pyo3::types::PyTuple::empty(py), "WINDOW", "POST_PIXEL"))?
                .unbind(),
        );
        ctx.g("area")?.call_method0("tag_redraw")?;
        self.ready = true;
        Ok(())
    }
    fn read(&mut self, py: Python<'_>) -> Result<()> {
        let ctx = bpy(py)?.g("context")?;
        let r = ctx.g("region")?;
        if r.call_method0("as_pointer")?.extract::<u64>()? != self.region {
            return Ok(());
        }
        let f = ctx.g("scene")?.i("frame_current")? - self.args.start as i64;
        if f < 0 || f >= self.n as i64 || self.stamps.last().is_some_and(|&i| i > f as usize) {
            self.end = true;
            return Ok(());
        }
        let i = f as usize;
        if self.stamps.last() == Some(&i) {
            return Ok(());
        }
        ensure!(!self.stamps.is_empty() || i == 0, "Missed initial frame");
        let (x, y, sw, sh) = camera_rect(py, &ctx)?;
        ensure!(
            sw.abs_diff(self.source.0) <= 2 && sh.abs_diff(self.source.1) <= 2,
            "Camera size changed during playback"
        );
        let win = ctx.g("window")?;
        let height = win.i("height")?;
        #[cfg(windows)]
        if self.presented.as_ref().map(|p| p.0) != Some(i) {
            self.since = window::now()?;
        }
        self.presented = Some((
            i,
            (x + r.i("x")?) as i32,
            (height - r.i("y")? - y - self.source.1 as i64) as i32,
            win.i("width")? as i32,
            height as i32,
        ));
        Ok(())
    }
    #[cfg(windows)]
    fn collect(&mut self) -> Result<()> {
        let Some((i, x, y, w, h)) = self.presented else {
            return Ok(());
        };
        let Some(pixels) = self
            .camera
            .as_ref()
            .context("Missing Windows GPU session")?
            .camera(x, y, w, h, self.since)?
        else {
            return Ok(());
        };
        self.presented = None;
        self.saw_picture |= has_picture(&pixels);
        self.tx
            .as_ref()
            .context("Closed stream")?
            .try_send((i, pixels))
            .map_err(|_| anyhow::anyhow!("NVENC queue stalled"))?;
        self.stamps.push(i);
        self.end |= i + 1 == self.n;
        Ok(())
    }
    fn step(&mut self, py: Python<'_>) -> Result<bool> {
        ensure!(!runtime::cancelled(), "Cancelled");
        if let Some(e) = &self.error {
            anyhow::bail!("{e}")
        }
        let _ov = ctx::enter(py)?;
        let api = bpy(py)?;
        let ctx = api.g("context")?;
        ensure!(ctx.g("scene")?.eq(self.scene.bind(py))?, "Scene changed");
        ensure!(
            self.started.elapsed().as_secs_f64() < self.n as f64 / FPS + 5.,
            "Playback timeout at frame {}, {} displayed frames, playing={}",
            ctx.g("scene")?.i("frame_current")?,
            self.stamps.len(),
            self.playing
        );
        if !self.ready {
            self.setup(py, &ctx)?;
            return Ok(false);
        }
        #[cfg(windows)]
        self.collect()?;
        if self.end {
            return Ok(true);
        }
        if self.stamps.is_empty() {
            ctx.g("area")?.call_method0("tag_redraw")?;
            return Ok(false);
        }
        if !self.playing {
            let status = api.path("ops.screen.animation_play")?.call0()?;
            ensure!(status.contains("FINISHED")?, "Playback did not start");
            self.playing = true;
            self.started = Instant::now();
        } else {
            ensure!(
                ctx.g("screen")?.b("is_animation_playing")?,
                "Playback interrupted"
            );
        }
        Ok(false)
    }

    fn finish(&mut self, py: Python<'_>, status: Result<bool>) -> Result<Value> {
        let elapsed = self.started.elapsed().as_millis();
        #[cfg(windows)]
        let adapter = self.camera.take().map(|cam| cam.adapter.clone());
        if let Some(tx) = self.tx.take() {
            if status.is_ok() {
                let _ = tx.send((self.n, Vec::new()));
            }
        }
        let cleanup = (|| -> Result<()> {
            let api = bpy(py)?;
            if let Some(h) = self.handler.take() {
                api.path("types.SpaceView3D.draw_handler_remove")?
                    .call1((h, "WINDOW"))?;
            }
            let _ov = ctx::enter(py)?;
            if self.playing && api.path("context.screen")?.b("is_animation_playing")? {
                api.path("ops.screen.animation_cancel")?
                    .call((), Some(&kwargs!(py,"restore_frame"=>false)))?;
            }
            Ok(())
        })();
        let mut restored = true;
        for (o, k, v) in self.undo.drain(..).rev() {
            restored &= o.bind(py).setattr(k, v).is_ok();
        }
        let frame = self.scene.bind(py).call_method(
            "frame_set",
            (self.original,),
            Some(&kwargs!(py,"subframe"=>self.sub)),
        );

        let encoder = self.encoder.take().context("Missing encoder")?;
        let encoded = py.detach(move || encoder.join());
        cleanup?;

        frame?;
        ensure!(restored, "Viewport restoration failed");
        status?;
        encoded.map_err(|_| anyhow::anyhow!("Encoder panicked"))??;
        ensure!(
            self.saw_picture,
            "No usable camera image. Refusing to publish an empty recording"
        );
        let out = self.folder.0.join("preview.mp4");
        let mut report = verify_size(&probe(&out)?, self.n, WIDTH, HEIGHT)?;
        let gaps = gaps(&self.stamps, self.n);
        report["dropped"] = json!(self.n - self.stamps.len());
        report["unique"] = json!(self.stamps.len());
        report["max_gap_ms"] = json!((gaps * 1000 + 15) / 30);
        report["coverage_ok"] = json!(gaps <= 3 && self.stamps.len() * 3 >= self.n);
        report["source_px"] = json!(self.source);
        report["play_ms"] = json!(elapsed);
        #[cfg(windows)]
        {
            report["capture_gpu"] = json!(adapter);
        }
        report["audio"] = json!(if self.direct { "wav" } else { "mix" });
        publish(&out, &self.path, &mut report)?;
        Ok(report)
    }
}
fn has_picture(pixels: &[u8]) -> bool {
    let samples = pixels.chunks_exact(4).step_by(13);
    let threshold = samples.len() / 100;
    let Some(base) = pixels.get(..3) else {
        return false;
    };
    samples
        .filter(|p| p[..3].iter().zip(base).any(|(&v, &b)| v.abs_diff(b) > 12))
        .take(threshold + 1)
        .count()
        > threshold
}
fn gaps(stamps: &[usize], n: usize) -> usize {
    stamps
        .iter()
        .zip(stamps.iter().copied().skip(1).chain([n]))
        .map(|(a, b)| b - a)
        .max()
        .unwrap_or(n)
}
#[pyfunction]
fn on_draw(py: Python<'_>) {
    LIVE.with(|s| {
        if let Ok(mut state) = s.try_borrow_mut() {
            if let Some(cap) = state.as_mut() {
                if !cap.end && cap.error.is_none() {
                    if let Err(e) = cap.read(py) {
                        cap.error = Some(format!("{e:#}"));
                    }
                }
            }
        }
    });
}
pub fn poll(py: Python<'_>, shared: &Shared, stop: bool) {
    if !active() {
        return;
    }
    let mut cap = LIVE.take().expect("pending capture");
    let status = if stop {
        Err(anyhow::anyhow!("Bridge stopped"))
    } else {
        cap.step(py)
    };
    if matches!(status, Ok(false)) {
        LIVE.set(Some(cap));
        return;
    }
    let job = PENDING.take().expect("pending job");
    let result = cap
        .finish(py, status)
        .map(|v| Reply::text(v.to_string()))
        .map_err(|e| Failure::new(FailKind::Invalid, format!("live: {e:#}")));
    py.detach(|| shared.finish());
    runtime::clear_interrupt(py);
    let id = job.id;
    py.detach(move || job.conn.send(&BridgeMsg::Done { id, result }));
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn black_frame() {
        assert!(!has_picture(&[0, 0, 0, 255].repeat(4096)));
        assert!(!has_picture(&[64, 64, 64, 255].repeat(4096)));
        assert!(has_picture(&[90, 140, 75, 255, 0, 0, 0, 255].repeat(4096)));
    }
    #[test]
    fn scaling() {
        let scaled = resize([32, 100, 200, 255].repeat(240 * 428), 240, 428).unwrap();
        assert_eq!(scaled.len(), WIDTH * HEIGHT * 4);
        assert!(scaled.chunks_exact(4).all(|p| p == [32, 100, 200, 255]));
    }
    #[test]
    fn coverage() {
        assert_eq!(gaps(&[0, 3, 6], 9), 3);
        assert_eq!(gaps(&[0, 1, 2, 6], 9), 4);
        assert_eq!(gaps(&[0, 1], 9), 8);
    }
}
