# Rust Blender MCP Pro

An experimental extension of [EL4CTEO/rust-blender-mcp](https://github.com/EL4CTEO/rust-blender-mcp) for Blender automation. Pro exposes 28 tools, including on-demand argument discovery, camera checks, rigging, retargeting, animation QA, facial controls and garment fitting.

[Benchmark study](BENCHMARKS.md) · [Usage](docs/pro.md) · [Execution permissions](docs/blender-access.md) · [Tool discovery](docs/pro-info.md) · [Render planning](docs/render-plan.md)

## What we measured

![Server comparison of payload tokens, total call time and peak memory](docs/server-comparison.svg)

In a camera-heavy suite of 522 scored calls per server, the tested Pro build used **94.4% fewer serialized payload tokens** and **37.1% less summed call time** than the Blender Authors MCP. These measurements do not establish lower AI bills or faster frame rendering.

![100-cube comparison of median execution, verification time and payload tokens](docs/cube-comparison.svg)

In a separate 100-cube pilot within Pro 0.6.0, Python through exec took **13.18 ms** median versus **333.01 ms** for dedicated tools. The Python approach reused mesh construction while the dedicated workflow repeated a Blender operator. See the [pilot audit](results/01-grid100-audit.md) for limitations.

## Build from source

Use a Rust toolchain supporting edition 2024 and a compatible Blender installation. The study used Windows and Blender 5.3 RC. Run these commands from the repository root in PowerShell.

~~~powershell
cargo build --release --locked
cargo test --locked
.\target\release\rust-blender-mcp.exe install --zip Rust-MCP-Pro-Blender.zip
~~~

Install the ZIP from disk in Blender and enable the extension. Configure your MCP client to launch the built executable with the argument `--pro`. Check the connection with `session`. Keep the server and bridge from the same build.

The Rust bridge uses PyO3 to call Blender's Python API. Blender evaluates scenes and renders frames. Dedicated operations can also run native Rust calculations. Guarded execution is the default. Broad Python execution gives scripts access to your computer with your account permissions. Only enable it for trusted clients and code.

## Credits and license

[Abdellah Oubouhouch](https://github.com/abdellah-oubouhouch) directed the project with ChatGPT Codex as development lead and three specialist AI agents covering character, motion and dynamics. The [Blender skills collection](https://github.com/EL4CTEO/blender-skills) served as a reference.

This fork modifies the upstream server, bridge, tool schemas, geometry processing, tests and documentation. Original work by EL4CTEO. See the [Apache 2.0 license](LICENSE) and [change history](CHANGELOG.md). Historical benchmark data includes retired tools.

[Contributor roles and acknowledgments](CONTRIBUTORS.md) · [Original source archive](rust-blender-mcp-pro-0.6.0-source.zip)
