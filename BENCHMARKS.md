# Rust Blender MCP Pro benchmark study

## Pro 0.6.5 against unmodified EL4CTEO 0.5.7

![Summed call times on shared geometry tasks](docs/brand/geometry.svg)

| December 16, 2026 | EL4CTEO 0.5.7 | Pro 0.6.4 | Pro 0.6.5 |
|---|---:|---:|---:|
| Summed time across 129 calls | 11.103 s | 11.253 s | 2.771 s |
| Definitions and instructions | 19,495 tokens | 2,454 tokens | 2,454 tokens |
| Requests and full replies | 255,573 tokens | 225,636 tokens | 225,636 tokens |
| Task checks passed | 129 | 129 | 129 |

Pro 0.6.5 took 75.0% less call time on this geometry-heavy suite. Nearest-surface work dominated. The 100-cube batch remained slower at the median. Pro used 87.4% fewer initial tokens and 11.7% fewer task payload tokens than upstream. Pro 0.6.4 already had these token savings. These figures measure serialized traffic and MCP calls. They do not measure billing, Python execution speed or final rendering.

[Method and limitations](results/upstream65-timed/README.md) · [Raw timings and hashes](results/upstream65-timed/) · [Runner](benchmark/upstream65.mjs)

The earlier studies below address different workloads. **Rust extended** in the December 13 results refers to our older local development build.

## What changed when we switched servers?

On Windows with Blender 5.3 RC, the December 13, 2026 suite scored 522 calls per server. Compared with the Blender Authors MCP, the tested Pro build used **94.4% fewer serialized payload tokens** and **37.1% less summed call time**. The extended Rust build finished slightly faster than Pro. All three passed the checks for all 522 calls, including expected errors.

![Server comparison of payload tokens, total call time and peak memory](docs/server-comparison.svg)

| Metric | Blender Authors MCP | Rust extended | Pro |
|---|---:|---:|---:|
| Tool definitions and instructions, tokens | 5,769 | 19,653 | 2,393 |
| Scored requests and full replies, tokens | 988,313 | 4,459,157 | 55,085 |
| Scored requests and text replies only, tokens | 555,137 | 133,465 | 44,772 |
| Sum of scored call times, seconds | 45.25 | 28.17 | 28.48 |
| Peak observed Blender and server working set, MiB | 357.39 | 320.36 | 320.41 |

These are historical builds. Pro returned shorter summaries and offered details on demand. The response formats and amount of detail differed. The payload counts cannot establish a reduction in model billing. The camera checks evaluated framing, not the time required to render the frames. The suite also included a placement tool that was later retired.

[Methodology and exceptions](docs/pro-benchmark.md) · [Measurements](docs/pro-results.json) · [Runner](docs/pro-bench.mjs)

## What changed when we kept the server fixed?

The December 14 pilot used Rust MCP Pro 0.6.0 in Blender access mode. Each method made one workload call to create 100 independently editable cubes. Each strategy had one fresh AI trial, one warm-up and five timed replays.

![100-cube comparison of median execution, verification time and payload tokens](docs/cube-comparison.svg)

| Metric | Dedicated batch | Python via exec | Free choice, chose Python |
|---|---:|---:|---:|
| Median workload call, ms | 333.01 | 13.18 | 16.66 |
| Median through verification, ms | 382.42 | 52.02 | 56.32 |
| Workload payload, tokens | 5,339 | 1,175 | 1,274 |
| Fresh trial through verification, seconds | 50.14 | 31.70 | 32.29 |
| Fresh trial reported total tokens | 235,075 | 144,132 | 145,127 |
| Accepted submissions | 7/7 | 7/7 | 7/7 |

The Python BMesh workflow completed the median workload call **25.3 times as fast** as the dedicated batch. It built the geometry once and populated 100 independent meshes. The batch invoked Blender's primitive operator for each cube. The timing includes Blender, the bridge and MCP communication. No internal timer isolated the cost of each component.

The checker verified the grid, mesh independence by datablock, basic topology, selection and undo. Exact equivalence of UVs, winding and normals was not established. Unequal cache conditions and tool discovery confound the single AI trials. Actual charges and separate reasoning time were unavailable. No general language winner follows from this pilot.

[Pilot observations](results/01-grid100-run01/observations.md) · [Audit](results/01-grid100-audit.md) · [Next tests](BENCHMARK_PLAN.md)

## Reproduce the charts

Run `node benchmark/charts.mjs` from the repository root. The [chart generator](benchmark/charts.mjs) reads the [server results](docs/pro-results.json) and the [cube replay data](results/01-grid100-run01/metrics.json). Each panel uses a linear scale starting at zero.

## Other evidence

| Study | Report | Data |
|---|---|---|
| Camera QA | [Paired runs](docs/camera-paired.md) | [Paired](docs/camera-paired-results.json) · [Initial](docs/camera-results.json) |
| Rigging | [Rig benchmark](docs/rig-benchmark.md) | [Results](docs/rig-results.json) |
| Retargeting | [Method](docs/retarget.md) | [Results](docs/retarget-results.json) |
| Animation QA | [Method](docs/animation-qa.md) | [Results](docs/animation-results.json) |
| Facial controls | [Method](docs/facial.md) | [Results](docs/facial-results.json) · [Adaptive](docs/facial-adaptive.json) |
| Skinning, retired | [Method](docs/skin.md) | [Initial](docs/skin-results.json) · [Human mesh](docs/human-results.json) |
| Collision, retired | [Method](docs/collision-advanced.md) | [Results](docs/collision-results.json) |

[Garment fitting](docs/garment.md), [simulation](docs/simulation.md) and [render planning](docs/render-plan.md) have separate documentation. A functional check alone does not establish a performance advantage.

## Project credits

[Abdellah Oubouhouch](https://github.com/abdellah-oubouhouch) directed development, selected workloads and reviewed the results. OpenAI Codex assisted with implementation and analysis, including three specialist AI agents covering character, motion and dynamics. The project extends [EL4CTEO/rust-blender-mcp](https://github.com/EL4CTEO/rust-blender-mcp) under the [Apache License 2.0](LICENSE). The extended Rust column describes a local build. Upstream's published benchmark uses a different comparison server and workload.
