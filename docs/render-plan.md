# Check a render before starting it

In Rust MCP Pro, call `render` with an explicit action. Omitting the action still defaults to a blocking render for compatibility.

```json
{"action":"plan","frames":[1,1000,3],"extra":{"resolution":[1920,1080],"samples":64}}
```

This checks a proposed background job in the selected Blender instance. It uses the bridge's temporary render settings, restores them and returns before checkpoint creation. No worker starts. The response includes the engine, output format, camera cells, paths, warnings, free disk space when available and the configured minimum. The example schedules 334 frames per view. The total counts frame and view combinations before skipping existing files. It excludes passes and exposure variants.

If automatic_output is true, the temporary destination is illustrative. Supply an explicit output for a stable destination. A plan neither reserves disk space nor measures final output size. The actual start performs its own checks, including checkpoint size. A successful plan does not establish GPU availability, image quality, sound or encoder performance.

Use `action=settings` for current scene configuration and `action=configure` for persistent changes. For plan, start and run, choose one of frame or frames, specify a positive frame step and avoid mixing camera with cameras or viewpoints. Use an explicit job action for job_id.

## Verification

Run `node docs/render-plan-review.mjs <PID>` with the numeric process ID of an open Blender instance using the Rust bridge. It compares settings and jobs before and after the checks. The success fixture expects a scene camera. A scene without a camera exercises the error path.
