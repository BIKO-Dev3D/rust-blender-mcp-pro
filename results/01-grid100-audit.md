# Grid 100 baseline audit · 2026-12-14

**Correction.** The measurements establish a latency difference between two workflows. They do not prove the cause or isolate a language penalty. All 21 checked results met the same acceptance rules. Exact scene identity was never measured.

[Preserved observations](01-grid100-baseline/01-grid100-run01/observations.md) · [Model counters](01-grid100-baseline/01-grid100-run01/usage.jsonl) · [Attempt metrics](01-grid100-baseline/01-grid100-run01/metrics.json) · [SHA-256 inventory](01-grid100-baseline/SHA256SUMS.txt)

## Model usage

Each isolated turn ran gpt-6.3-astra at medium effort. The completed turn counters reconcile with sums of individual response usage. No cache writes. Reasoning is included in output. Cached input is included in input. The additive identity is cached input + uncached input + non-reasoning output + reasoning.

| Method | Responses | Input | Cached | Uncached | Output | Reasoning within output | Other output | Total |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| A | 9 | 234173 | 216448 | 17725 | 902 | 33 | 869 | 235075 |
| B | 6 | 143655 | 140800 | 2855 | 477 | 25 | 452 | 144132 |
| C | 6 | 144512 | 141440 | 3072 | 615 | 29 | 586 | 145127 |
| A minus B | 3 | 90518 | 75648 | 14870 | 425 | 8 | 417 | 90943 |

A used 90943 more tokens. Cached input accounted for 83.2% of that difference. Repeated context is counted at each response. A had eight outer tool exchanges, including five intervening local calls between session discovery and submission, four of which used source searches. B and C each had five outer exchanges including two authorization-related exchanges. A's responses 7–9 alone contributed 84380 tokens. That is an arithmetic decomposition, not a counterfactual estimate of savings.

Cache conditions differed from the very first response. A started with 12151 uncached input tokens and B with 499. This initial 11652 difference accounts for 78.4% of the uncached gap. Cache allocation cannot be attributed to method from this pilot. The discovery and authorization histories also differ. Actual charges and separate thinking durations are unavailable. Token totals include the isolated agent turns only.

### Response-level reconciliation

Each cell gives input / cached subset / output / reasoning subset. These are counts only, transcribed from the matched token usage events.

| Response | A | B | C |
|---|---|---|---|
| 1 | 22903 / 10752 / 134 / 18 | 22899 / 22400 / 75 / 25 | 22897 / 22400 / 70 / 17 |
| 2 | 24646 / 22912 / 67 / 0 | 22986 / 22912 / 21 / 0 | 22979 / 22912 / 21 / 0 |
| 3 | 25196 / 24576 / 98 / 0 | 23092 / 22912 / 87 / 0 | 23085 / 22912 / 115 / 0 |
| 4 | 25317 / 25216 / 80 / 0 | 24550 / 23040 / 48 / 0 | 24804 / 23168 / 48 / 0 |
| 5 | 25800 / 25344 / 80 / 0 | 24932 / 24448 / 200 / 0 | 25185 / 24704 / 313 / 12 |
| 6 | 26277 / 25728 / 97 / 0 | 25196 / 25088 / 46 / 0 | 25562 / 25344 / 48 / 0 |
| 7 | 27580 / 26240 / 80 / 0 | — | — |
| 8 | 28094 / 27520 / 201 / 15 | — | — |
| 9 | 28360 / 28160 / 65 / 0 | — | — |

## MCP payloads and call counts

The client counted serialized JSON-RPC envelopes with js-tiktoken 1.0.21, o200k_base. Counts are separate from provider usage. JavaScript expanded A's loop locally. The model did not have to generate every byte of the expanded request. The checker consumed the large scene replies locally. Adding these counts to model usage would be wrong.

| Fresh harness | Work request | Work reply | Work total | All recorded requests | All recorded replies |
|---|---:|---:|---:|---:|---:|
| [A](01-grid100-baseline/01-grid100-run01/A-2026-12-14T08-06-11-627Z/calls.jsonl) | 3555 | 1784 | 5339 | 5238 | 34591 |
| [B](01-grid100-baseline/01-grid100-run01/B-2026-12-14T08-07-05-250Z/calls.jsonl) | 135 | 1040 | 1175 | 1818 | 33947 |
| [C](01-grid100-baseline/01-grid100-run01/C-2026-12-14T08-08-00-595Z/calls.jsonl) | 234 | 1040 | 1274 | 1917 | 33947 |

Each fresh harness logged nine request/reply pairs. Two were initialize and tools/list. Seven were tools/call, comprising session list, initial baseline read, pre-attempt read, one workload, result read, undo and reset read. Each agent also issued one external session listing, making eight Blender MCP tool calls per fresh trial including discovery. The external listing and one-way initialized notification are outside the payload table. Initial schemas (2479) and instructions (91) are already represented in the corresponding protocol replies.

Each replay used five tool calls per attempt including one workload. The shared process logged four setup requests plus 18 × 5 = 94 request/reply pairs. Across three fresh harnesses and the replay process there were 121 logged pairs, including 21 workload calls. Preflight, controls and parent session checks are excluded.

## Scene equivalence

All 21 saved checks reported 100 objects, 100 distinct referenced mesh names, no issues and successful one-step restoration. The [checker](01-grid100-baseline/benchmark/grid.mjs) required 100 Bench_ mesh datablocks, unique object names, expected world matrices and unit scale, dimensions, eight corners, 12 edges and six quad faces covering the cube at tolerance 0.00001. It checked scene membership, visibility flags, selection, active object, modifiers and the tracked baseline fields. The [controls](01-grid100-baseline/2026-12-14T07-57-51-830Z-validation/checks.json) caught a misplaced cube and a shared mesh with 99 distinct references.

The creation paths and distinct names support independent mesh data for the 100 cubes. No edit-and-propagation test was performed. The checker accepted either the scene root or Collection. It did not compare UV layers, vertex order, face winding, normals, or every scene property. Only summary checks survived for generated objects. Full snapshots were consumed in memory, so exact equality cannot be reconstructed. C used from_pydata and copies, B used BMesh, A used primitive creation. Treat them as equivalent under the frozen rules only.

## Blender operations per submission

Counts follow the preserved strategies and local bridge source. No runtime operator trace was recorded. Counts cover explicit calls, excluding Blender's internal operations.

| Path | Workload MCP | Geometry operators | Explicit view-layer update calls including commit | Undo bookkeeping |
|---|---|---|---:|---|
| A | 1 atomic batch, 101 steps | 100 bpy.ops.mesh.primitive_cube_add | 101 | 1 undo_push and 1 later undo |
| B | 1 exec | 0 bpy.ops, 1 bmesh.ops.create_cube | 1 | 1 undo_push and 1 later undo |
| C | 1 exec | 0 bpy.ops, 0 BMesh operators | 1 | 1 undo_push and 1 later undo |

A's last step restores selection with select_set and an active-object assignment. B writes one BMesh into 100 new meshes. C builds one mesh with from_pydata, calls mesh.update once and makes 99 independent copies. Both create and link 100 objects. Across seven submissions per method this implies 700 A cube operator calls, seven B BMesh cube calls and 693 C mesh copies. Including explicit undo bookkeeping, the inferred bpy.ops counts per submission through reset are 102, 2 and 2. A BMesh operator is a separate API.

Source references under crates/bridge/src include ops/object.rs lines 28, 142–165, 592, 652 and 1442, ops/util.rs lines 10–23 and 49–79, ops/io.rs lines 156–169 and 1571–1593, ops/batch.rs lines 230–305, ops/exec.rs lines 216–245 and ctx.rs lines 67–90. The initial scene is interactive and in object mode. Background baseline pushes and conditional mode switches do not apply. This source inspection is not independent proof of machine-code provenance.

## Milliseconds and causality

Five paired warm rounds. Each column is a separate median in milliseconds. Medians need not sum. The local residual is calculated within each round before taking its median.

| Method | Work MCP | Result read MCP | Other time through check | Total through check | Undo MCP | Reset read MCP |
|---|---:|---:|---:|---:|---:|---:|
| A | 333.01 | 14.23 | 34.34 | 382.42 | 14.03 | 2.32 |
| B | 13.18 | 9.76 | 29.27 | 52.02 | 14.06 | 2.78 |
| C | 16.66 | 10.59 | 29.07 | 56.32 | 12.13 | 2.38 |

The [runner](01-grid100-baseline/benchmark/pilot.mjs) starts a monotonic timer before sending JSON and stops it after parsing the reply, before token counting. The interval includes transport, scheduling, Rust server and bridge, PyO3, Python API and Blender work. The separate residual includes local token counting, logging, parsing the scene and checking it. None of the three internal execution layers has an exclusive measured millisecond value. Missing times are unknown, never zero.

A was slower than B in all five pairs. The median paired difference was 319.83 ms. The ratio of their median workload times was 25.27. Repeated operators are a plausible contributor. A also requested 100 extra view-layer updates, performed repeated argument handling, readbacks and result formatting, and transferred a larger payload. No internal profile or matched control separated these effects. The evidence cannot prove that repeated operators alone or primarily caused the gap. A later controlled attribution study would need separate operator and update timing with matched output. No such test was run.

## Preservation

The [baseline directory](01-grid100-baseline/) contains the original run, benchmark code, controls, telemetry, plan and pre-audit tracking files. All 68 copied files matched the original SHA-256 digests. The saved runner and checker hashes matched all measured manifests. The 18 replay and warm-up payloads matched the corresponding fresh strategies. The archive is a local snapshot with a digest list, not immutable storage. No implementation or measurement was changed during this audit.
