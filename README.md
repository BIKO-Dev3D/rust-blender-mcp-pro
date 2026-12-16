<p align="center">
  <img src="docs/brand/stop-rendering-blind.png" width="720" alt="Rust Blender MCP Pro. Preview a walk cycle with audio and check where a boot meets the ground before rendering." />
</p>

<p align="center"><strong>Rust Blender MCP Pro 0.6.5</strong> · 27 tools · Apache 2.0 · Experimental</p>

<p align="center">
  <a href="#quick-start"><strong>Quick start</strong></a>　·　
  <a href="docs/pro.md">Tool guide</a>　·　
  <a href="BENCHMARKS.md">Benchmarks</a>　·　
  <a href="CONTRIBUTORS.md">Contributors</a>　·　
  <a href="https://github.com/abdellah-oubouhouch/rust-blender-mcp-pro/archive/refs/heads/main.zip">Download source ↓</a>
</p>

**Catch animation problems before the final render.**

- **See it** with [`record_viewport`](docs/record-viewport.md). Preview the camera view with dialogue, music and sound effects from Blender’s timeline.
- **Measure it** with [`measure`](docs/pro.md#geometry-measurements). Check the gap between a boot and the ground or find the closest point on a prop to a fingertip.
- **Validate it** with [`validate_scene`](docs/validate-scene.md). Find the exact frames where a planted foot slides or lifts, and see how far it moved.

**Try a foot contact check** in your MCP client. Adapt the frame range and bone name to your shot.

> Preview frames 1–90 with audio. The left foot should stay planted on the floor at Z = 0 from frames 32–46. Track the `sole.L` bone on `Rig`. Report any frame where it drifts more than 0.01 Blender units horizontally or moves more than 0.005 units above or below the floor. Leave the animation unchanged.

The highlighted boot illustrates the problem. Pro returns an MP4 and a separate diagnostic report.

<sub>The [94% token reduction](docs/pro-benchmark.md) compares serialized payloads with Blender Authors MCP on camera-heavy tasks. The [4× speedup](results/upstream65-timed/README.md) compares geometry-heavy calls with EL4CTEO 0.5.7. Neither measures final render speed.</sub>

## Choose a workflow

| | Start here | What you can do |
|---|---|---|
| 🎥 | [Camera](docs/camera-qa.md) · [Render](docs/render-plan.md) | Find framing issues and check render settings before rendering. |
| 🎬 | [Viewport recording](docs/record-viewport.md) · [Scene validation](docs/validate-scene.md) | Record an MP4 with timeline audio, then locate missed contacts, sliding feet and obstructed views by frame. |
| 📐 | [Geometry measurements](docs/pro.md#geometry-measurements) | Find the closest surface to a set of points or measure object bounds. |
| 🦴 | [Rig](docs/rig.md) · [Retarget](docs/retarget.md) | Check a skeleton, build a game rig and transfer motion. |
| 🎭 | [Facial](docs/facial.md) · [Garment](docs/garment.md) | Adjust expressions and fit a shell to selected faces. |
| 🏃 | [Animation QA](docs/animation-qa.md) | Flag possible foot sliding and loop discontinuities. |
| 🧭 | [Workspaces](docs/workspaces.md) · [Editors](docs/editors.md) · [Focus](docs/focus.md) | Switch layouts and bring the right editor into view. |
| 🔎 | [Tool fields](docs/pro-info.md) · [API](docs/api-search.md) · [Manual](docs/manual-search.md) | Look up one operation without loading every schema. |

<details>
<summary><strong>See the rig comparison from three saved Blender projects</strong></summary>

![Orthographic plots of the human and quadruped rest skeletons read from Blender files](docs/rig-preview.png)

The lines compare joint positions at rest. Matching positions alone cannot establish motion quality. [Read the rig tests and limitations](docs/rig-benchmark.md).

</details>

## Quick start

**1. Build on Windows.** Use a Rust toolchain supporting edition 2024. From the repository root, run these PowerShell commands.

~~~powershell
cargo build --release --locked --workspace
cargo test --locked --workspace
.\target\release\rust-blender-mcp.exe install --zip Rust-MCP-Pro-Blender.zip
~~~

**2. Connect Blender.** Install the ZIP from disk in Blender and enable the extension. Launch the matching server executable from your MCP client with `--pro`. The default execution policy is guarded. [Review permissions](docs/blender-access.md) before allowing broader Python access.

**3. Try a read-only request.** Paste this into your connected client.

> List Blender sessions. If more than one is open, ask which to use. Inspect the scene and report the active camera, resolution and frame range. Leave the scene unchanged.

<details>
<summary><strong>Client configuration and tool discovery</strong></summary>

Replace the example path with the absolute path to your built executable. Merge this entry into your existing client configuration.

~~~json
{
  "mcpServers": {
    "blender-pro": {
      "command": "C:/path/to/target/release/rust-blender-mcp.exe",
      "args": ["--pro", "--exec", "guarded"]
    }
  }
}
~~~

Call `session` with `{"action":"list"}` to confirm the bridge. Ask `pro_info` for `{"tool":"render","fields":"action=plan,frames"}` to inspect render planning arguments.

</details>

## Measured performance

### Direct comparison with EL4CTEO

[![129 geometry-heavy calls per build. Upstream 11.103 seconds, Pro 0.6.4 11.253 seconds, Pro 0.6.5 2.771 seconds.](docs/brand/geometry.svg)](results/upstream65-timed/README.md)

Pro 0.6.5 completed this workload **4.01× as fast** as unmodified EL4CTEO 0.5.7. Nearest-surface queries accounted for most of the gain. The 100-cube batch took **333 ms** versus **313 ms** upstream at the median. Initial tool definitions and instructions used 2,454 tokens versus 19,495. [Read the measurements and limitations](results/upstream65-timed/README.md).

### Earlier experiments

[![Historical camera-heavy suite against Blender Authors MCP. Pro used 94.4% fewer payload tokens and 37.1% less summed call time. All 522 Pro checks passed.](docs/brand/stats.svg)](BENCHMARKS.md)

The December 13 suite compared historical builds on Windows with Blender 5.3 RC. Pro returned shorter replies. These figures measure serialized MCP traffic and call time. AI billing and frame rendering speed remain unproven.

**Python won the 100-cube pilot.** Inside Pro 0.6.0, the BMesh workflow took **13.18 ms** median versus **333.01 ms** for the dedicated batch. It built the geometry once. The batch ran a Blender operator for every cube.

<details>
<summary><strong>Compare time, memory and tokens across both experiments</strong></summary>

![Three servers compared on payload size, total time and memory](docs/server-comparison.svg)

![100-cube strategies compared on call time, time through verification and payload size](docs/cube-comparison.svg)

</details>

[Study and raw data](BENCHMARKS.md) · [Cube pilot audit](results/01-grid100-audit.md) · [Rig benchmark](docs/rig-benchmark.md)

## How it works

![The AI client calls the Rust server. Dedicated tools and Python exec use the bridge to reach Blender.](docs/brand/architecture.svg)

The Rust bridge uses PyO3 to reach Blender’s Python API. Native Rust routines handle supported calculations. Blender evaluates the scene and renders frames. The optional `exec` route runs Python under the selected policy.

---

**Built on [EL4CTEO/rust-blender-mcp](https://github.com/EL4CTEO/rust-blender-mcp)** · [Team and attribution](CONTRIBUTORS.md) · [Apache 2.0](LICENSE) · [Change history](CHANGELOG.md)
