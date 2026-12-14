# Camera QA

`camera_qa` checks evaluated object bounds against a perspective or orthographic camera. It supports read-only sessions and `--exec off`. It needs a server and bridge built from this checkout. No add-on installation or change to client settings is required for the benchmark.

## Calling the tool

Pass these arguments to `camera_qa` to check two subjects, with a named mesh as an optional obstruction.

```json
{
  "objects": ["Actor", "Bag"],
  "start": 1,
  "end": 97,
  "step": 4,
  "margin": 0.05,
  "occluders": ["Pillar"]
}
```

| Argument | Behavior |
|---|---|
| `objects` | Required nonempty list of subject names or matching patterns. Each object needs evaluated bounds. |
| `camera` | A fixed camera name. Omit to follow the scene camera at each sampled frame. |
| `start`, `end` | Integer frame range. Start defaults to the current frame. End defaults to start. Omitting both preserves subframe evaluation. |
| `step` | Positive integer, default 1. Samples stop at the last step at or before the end. |
| `margin` | Symmetric inset as a fraction of image width and height, default 0.05. Range 0 inclusive to 0.5 exclusive. |
| `occluders` | Optional mesh names or patterns, disjoint from subjects. Empty disables ray checks. |

Use the existing `instance` argument to target a specific Blender process. Call this tool outside a batch. Split ranges longer than 300 samples or reports exceeding the response budget. The tool rejects oversized inputs instead of silently truncating the report.

## Reading the result

Inspect `structuredContent.pass` for the overall check. A successful tool call can report framing failures. The report lists failed frames, first and last failures, camera changes and one record per sampled frame. The worst frame has the most failing subjects, then the most issues. Ties use the earliest sample. This ranking measures counts, not displacement.

Each subject reports bounds in bottom-left image coordinates `[left, bottom, right, top]`. The full frame spans 0 to 1. Values can extend beyond it. Depth is the signed near and far extent in scene units. Positive depth faces the camera. A perspective box crossing the eye plane has null bounds.

Issue codes include `behind`, `near_clip`, `far_clip`, `left`, `right`, `bottom`, `top` and `hide_render`. Safe edges use a tolerance of 0.00001 in normalized image coordinates.

For optional occlusion checks, Rust tests the eight corners and center of the evaluated box against opaque, two-sided triangles. Rays start on the near plane. The report includes `samples` and `blocked`. Any hit adds `some_samples_blocked` or `all_samples_blocked`. A maximum of one million combined triangles applies, with additional per-mesh limits.

**Limitations.** The box may exceed the object's silhouette. Thin obstacles may fall between samples. These checks do not model transparent materials, collection-level visibility, panoramic lenses, motion blur, render crops or all render-time modifiers. A camera change is recorded at the first differing sample. A short cut can fall between samples. Use step 1 for every integer frame. Frame evaluation may invoke project handlers. The tool restores frame, subframe and scene camera after sampling.

## Implementation and attribution

The existing PyO3 bridge reads evaluated Blender objects, camera frame geometry and triangulated meshes, and changes the evaluation time when requested. Rust performs transform inversion, projection, classification and BVH segment queries in `bmcp-geom`. No new crate or runtime Python script is required. The server checks the bridge capability before sending the operation.

This branch extends [EL4CTEO's Apache-2.0 project](../LICENSE). The behavior reference is [camera_frame.py by EL4CTEO](https://github.com/EL4CTEO/blender-skills/blob/ab56338e2c785a959d99fbaf31424e3dbae301fd/skills/blender-camera-framing/scripts/camera_frame.py), [MIT, copyright 2026 EL4CTEO](https://github.com/EL4CTEO/blender-skills/blob/ab56338e2c785a959d99fbaf31424e3dbae301fd/LICENSE). The reference runs separately for comparisons. It is not bundled. No new Cargo dependencies were introduced. Distribution of the embedded bridge still needs licensing review before release.

## Reproduction

Set `BLENDER_PATH` to a Blender executable. Run from the checkout root with Rust and Node 20 or later.

```sh
cargo build --release --locked
cargo test --workspace --release --locked
cargo test --release -p rust-blender-mcp --test e2e -- --ignored --test-threads=1 camera_qa_reports full_workflow batch_atomic_transactions
node docs/bench_camera.mjs
```

The benchmark starts an isolated factory session, saves a moving cube and blocker, reopens the project, tests occlusion and frame restoration, and saves an orthographic version. The printed directory contains the two projects and JSON results. Set `CAMERA_ASSET_CHECK=1` for an optional online Poly Haven smoke test. Set `CAMERA_FIXTURE` to the generated framing.blend for a single cold run.

For the independent reference, run the existing script on each generated project. Substitute the absolute paths for the fixture and script.

```sh
blender --background --factory-startup --disable-autoexec framing.blend --python camera_frame.py -- --objects Cube --camera Camera --frames 1-20:1
```

## Measurements

Windows, Blender 5.3.0 RC c956fd684542, Rust 1.100.1 GNU, release profile. [Raw observations](camera-results.json) cover two small synthetic Blender projects with the same linear animation. They provide no evidence about performance on complex production shots.

| Check | Perspective | Shifted orthographic |
|---|---:|---:|
| Matching frame classifications | 20/20 | 20/20 |
| Failing frames in both implementations | 17 | 12 |
| Maximum absolute difference in reported failed-frame bounds | 5.71e-7 | 5.22e-7 |

The reference rounds bounds to six decimals and only reports individual bounds for failed frames. Issue lists agreed for all 29 failures. The separate blocker test returned nine blocked samples out of nine.

After five warmups, 30 consecutive 20-frame MCP requests returned identical reports. Median latency was 3.73 ms and p95 was 4.05 ms. No equivalent warm Python measurement was taken.

| Cold launch measurement, median of five alternating runs | Rust MCP | Python CLI |
|---|---:|---:|
| Client launch to exit | 926 ms | 884 ms |
| Blender peak working set sampled every 20 ms | 182.5 MiB | 189.6 MiB |
| Separate MCP server peak working set | 15.0 MiB | N/A |

The Rust route includes the Node client, MCP server and file open. The Python route starts Blender with the fixture and script. Memory excludes the Node harness. Process peaks are separate and may occur at different times. These measurements do not establish an algorithm speedup or total memory saving.
