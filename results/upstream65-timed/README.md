# Direct comparison with EL4CTEO · 16 December 2026

The 2× goal was met on a geometry-heavy selection of shared MCP operations. The 100-cube batch, inspection and simple factory-scene calls did not reach 2×. These results do not measure rendering, character workflows, camera QA, live UI latency, AI planning or billing.

| 129 timed calls per build | [EL4CTEO 0.5.7](https://github.com/EL4CTEO/rust-blender-mcp/tree/96989a480a7423ba25dffed77ba09716590b7e31) | Pro 0.6.4 | Pro 0.6.5 |
|---|---:|---:|---:|
| Round 1, seconds | 3.997 | 3.730 | 0.888 |
| Round 2, seconds | 3.530 | 3.819 | 0.912 |
| Round 3, seconds | 3.576 | 3.705 | 0.972 |
| Summed MCP seconds | 11.103 | 11.253 | 2.771 |
| Initial definitions and instructions, tokens | 19,495 | 2,454 | 2,454 |
| Scored request and reply payloads, tokens | 255,573 | 225,636 | 225,636 |
| Passed task checks | 129 | 129 | 129 |

Nearest-surface calls accounted for 9.972 of upstream's 11.103 seconds and 1.695 seconds in Pro 0.6.5. The optimization avoids copying unused vertices into a Python list, orders candidates using conservative world bounds, builds surface trees only as needed and preserves original tie order. Bounds requests reuse one evaluated set of corners. No persistent scene cache is involved.

| Median call, milliseconds | Upstream | Pro 0.6.4 | Pro 0.6.5 |
|---|---:|---:|---:|
| 100 cubes in one batch | 313.28 | 332.71 | 333.33 |
| Inspect default Cube | 1.37 | 1.27 | 1.59 |
| BMW bounds | 2.24 | 2.14 | 1.28 |
| BMW nearest, 32 points | 135.61 | 138.20 | 47.40 |
| Classroom bounds | 11.86 | 9.79 | 4.98 |
| Classroom nearest, 32 points | 218.54 | 247.14 | 38.02 |

## Method

Windows, Blender 5.3 RC, isolated headless instances with factory startup and exec off. Release builds with LTO disabled. Each round launched each server once, with order rotated. For each of 14 read queries, one unscored warm-up and three timed repeats per round. Each round also included one timed atomic 100-cube batch. Startup, opening projects, verification, token counting, additional tie and radius tests, and shutdown are excluded. The initial two-server pilot ran during compilation and was discarded.

Measured from sending tools/call to receiving its parsed reply. Checks compare formatted geometry text by SHA-256, created object names and grid bounds, three factory object names, and the inspected Cube name and mesh type. These checks do not establish bitwise equality of raw mesh data. Test points were fixed across runs. Reversed-order ties and radius misses matched in additional checks. Reported speedup divides sums of elapsed times. Neither peak memory nor GPU utilization was sampled.

Token counts use js-tiktoken o200k_base on the serialized tool list plus instruction string, or on name and arguments plus the full MCP result. JSON-RPC envelopes and setup calls are excluded. Pro summarizes scene, inspect and batch output. The geometry measurement payloads used equal tokens. The reduction relative to upstream already existed in Pro 0.6.4.

[Results by task](summary.json) · [Runner](../../benchmark/upstream65.mjs) · [Analysis](../../benchmark/upstream65-summary.mjs)

Each run JSON stores server and bridge hashes, timings, tokens and output checks. The runner also writes local warm-up replies. This repository includes the measured JSON and checksums. To repeat locally set BLENDER_PATH, keep the same build and asset directories as the runner, and use a fresh label with `node benchmark/upstream65.mjs LABEL 3 3` followed by `node benchmark/upstream65-summary.mjs LABEL`.

For another checkout, set `BENCH_UP`, `BENCH_OLD` and `BENCH_PRO` to the three release folders containing the respective executable and bridge. Set `BENCH_ASSETS` to the directory containing `production/bmw27/bmw27_cpu.blend` and `production/classroom/classroom.blend`. Install the tokenizer with `npm install --prefix "$env:BENCH_ASSETS/token-study" js-tiktoken@1.0.21` in PowerShell. Use Node.js 22. The comparison requires an archived 0.6.4 build. The summary script can independently verify the provided results using `node benchmark/upstream65-summary.mjs timed` without Blender.

Input SHA-256

- bmw27_cpu.blend `4F0A12EEE016342507A672B66C3C0D317925ECEF493D42250191C16864878EA9`
- classroom.blend `5C526EA3F280566E80253673C9955640527CD0F247EA41B1742620B5BC39F7A4`
