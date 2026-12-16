# Camera review in Rust MCP Pro 0.6.5

Use the matching server and Blender extension. Start the server with `--pro`. The two review operations work with `--exec off`. Select a single interactive Blender window containing a 3D View, pause playback, then read `scene`.

| Need | Tool | Example arguments |
| --- | --- | --- |
| See the current editor, including its UI | `look` | `{"view":"screenshot"}` |
| Review the active camera and soundtrack | `record_viewport` | `{"start":31,"end":120}` |
| Review at native resolution with 10 samples per second | `record_viewport` | `{"start":1,"end":900,"preview":true}` |
| Record actual Windows playback | `record_viewport` | `{"start":1,"end":900,"live":true}` |

Add `instance` to target the intended Blender PID. Optional `output` is an absolute, unused MP4 path in an existing folder on a filesystem supporting hard links. By default the recorder writes beside the saved project or in the temporary directory for an unsaved project.

## Native preview

Use the matching 0.6.5 server and bridge. Start with a paused 30 fps scene, overlays hidden and solid or material preview shading. This mode preserves viewport framing. It draws the active camera at 720 × 1280 in one reusable offscreen buffer, independently of window size. The window can appear paused during capture.

The bridge evaluates the first selected frame and every third frame after it. For frames 1 through 900 that means 300 samples at 1, 4, 7 through 898. Each sample is held up to three output frames. The MP4 uses a 30 fps clock for synchronized audio. The last hold ends at the requested inclusive end. `samples` counts evaluated positions and `hold_frames` counts intentional repeats. `dropped` reports missing encoded frames. Static poses can produce identical images. Use the default mode to inspect action between samples or to check a simulation that requires sequential evaluation.

Choose either `preview` or `live`. Omit both for the original frame-by-frame mode.

## Live review on Windows

Keep the whole 9:16 camera visible in the largest 3D viewport in a single, unminimized Blender window. Use a 30 fps scene with Audio Sync, preview range disabled and audible timeline sound. Keep floating panels, menus and other UI outside the camera. Don't switch scenes, resize the window or edit during capture.

The recorder starts playback automatically. It preserves zoom, pan, shading and editor layout, temporarily hides overlays and gizmos, and restores the original frame. Windows Graphics Capture receives the selected Blender window on the GPU. Only the projected camera rectangle is copied into CPU memory. The output is scaled to 540 × 960. A smaller source cannot supply native 540 × 960 detail. Check `source_px` for the actual capture size.

The file uses a 30 fps timeline. Missing samples hold the previous picture so audio stays on the original timeline. `unique` counts captured Blender timeline positions, not visually distinct pictures. `dropped` counts unobserved positions. `coverage_ok:false` warns that a gap exceeded 100 ms or the average fell below 10 samples per video second. The MP4 remains available for review. For a missed instant, use the default mode on that short range. For an exact output frame, seek to its zero-based index divided by 30 seconds.

`play_ms` measures playback through the final capture callback. It excludes preparation and final verification. `av_delta_ms` checks track timing, not lip sync. Live recording is intended for review and may miss short actions.

## Default frame-by-frame mode

- The camera preview is frame-stepped. Blender may be busy during the request. Actual elapsed time depends on scene evaluation. Use short ranges for review.
- Both endpoints are included. Output is always portrait 720 × 1280 at 30 fps, with a maximum of 1,800 output frames. Other source rates are sampled at the output timestamps. The dropped count compares decoded frames with that schedule.
- The bridge calls Blender through PyO3. GPUOffScreen draws without editor UI, gizmos or overlays. Rendered shading switches temporarily to solid. Perspective and orthographic cameras are supported. This does not run a Cycles final render.
- A plain, unedited local WAV can be read directly. Other timelines use Blender mixdown. Include voice, music and SFX in the scene before capture. Silent or very short excerpts can fail the loudness check. The tool measures the combined mix and cannot identify individual instruments or voices.
- Put FFmpeg with h264_nvenc, CUDA decoding and loudnorm, plus ffprobe on PATH. Three NVENC workers encode contiguous blocks through pipes. No image sequences are saved. The bridge checks decoded frame count, stream timing, integrated loudness (−14 ±0.5 LUFS), and first, middle and last luma samples against raw GPU buffers (minimum 30 dB PSNR).
- The reply includes a local MP4 path. A video-capable client with file access can open it. No automatic upload occurs. Timing fields cover audio preparation, scene evaluation, drawing and readback in milliseconds. Encoding and verification also contribute to elapsed time.

## Reproduce a check

Append `live` after the repeat count in the command below to check Windows playback. Set `LIVE_COUNTDOWN` in seconds for a delay before the test. The timer excludes that delay. The countdown belongs to the test harness only.

Run `node docs/record-review.mjs <server.exe> <project.blend> <unused.mp4> new 31 120 2` with BLENDER_PATH set. This opens a visible test session, checks the catalog and editor screenshot, exercises rejection cases, and records the range twice. Use an isolated copy with an active camera, timeline audio and the specified range. For a 30 fps source whose master starts on frame 1, run `node docs/record-sync.mjs <master.wav> <clip.mp4> 31 90`. Compare two 90-frame captures with `node docs/record-compare.mjs <before.mp4> <after.mp4> 90`.
