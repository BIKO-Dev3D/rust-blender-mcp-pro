# Rust MCP Pro benchmark plan

Revision 1 · 2026-12-14 · [Resume](PROGRESS.md) · [Winners](WIN.md) · [Evidence](results/README.md)

## Objective

For each Blender task and workload, find which method reaches a verified result fastest, which uses the fewest model tokens, and which has the lowest actual cost. Include planning, discovery, code or argument generation, verification, mistakes and retries. Keep execution speed distinct from total workflow time.

Use the same Rust MCP Pro 0.6.0 server, bridge, Blender build, hardware and execution policy for all methods. [Historical three-server results](docs/pro-benchmark.md) used different servers and are excluded from this decision table.

## Methods

| ID | Strategy | Boundary |
| --- | --- | --- |
| A | Dedicated tools only | Use typed MCP operations and supported batches. No exec in the measured workload. |
| B | Python only | Use MCP exec for the workload. Allow efficient combined calls. No external Python process. |
| C | Free AI choice | Let the model select its approach. Log what it actually used, even if identical to A or B. |
| D | Planned hybrid | Later, freeze a mix informed by prior results. Evaluate on new tasks excluded from tuning. |

Setup and independent checks use the same test harness across methods. Record them separately. Include any checks the AI performs in its workflow totals. An unavailable method is unsupported. Never silently substitute another method.

Trace each operation to Rust computation, Rust calling Blender through PyO3, Python computation, an add-on such as MPFB, or Blender's own engine. Tool names alone do not prove where computation occurred. Claim a language advantage only for verified equivalent algorithms. A dedicated-tool call generates arguments, not new Rust source code.

## Phase 0 — Verify measurement access

1. Confirm the live session, executable and bridge versions, policy, selected instance and tool inventory. Record hardware, model, reasoning effort, tokenizer, software versions and cache conditions.
2. Reconcile one real turn with provider-reported input, cached input, output, reasoning and total tokens. Record whether each counter is a subset. Never add cached or reasoning tokens twice. Store counts only.
3. Identify observable timestamps for request, model responses, MCP calls, checks and verified completion. Use a monotonic timer for durations. Report combined model latency when planning and generation cannot be separated. Do not label unexplained elapsed time as thinking time.
4. Verify whether actual per-task charges can be attributed. Keep any published-rate estimate separate, with model, currency, rate date and source. Subscription time, token counts and serialized payloads do not establish billed cost.
5. If required model telemetry, reasoning timing or cost is unavailable, document the gap and report it before expanding. Do not declare an end-to-end winner from engine data.

## Phase 1 — Pilot

Use a separate visible Blender window with a clean, reproducible scene. Proposed fixture: 100 independent, editable, unit-size cubes on a 10 by 10 grid. For zero-based index i, use name `Bench_000` through `Bench_099`, location `(2*(i%10), 2*floor(i/10), 0)`, identity rotation and unit scale. Freeze the fixture and acceptance rules before collecting results.

- Check exactly 100 new mesh objects, 100 distinct mesh datablocks, expected names, world transforms, eight vertices and six quad faces per cube. Check geometry dimensions, scene membership, unrelated scene state and undo behavior. Proposed coordinate tolerance is 0.00001 Blender units. Specify required selection and undo state before timing.
- Prove the checker rejects a deliberately misplaced object and a shared mesh. Label these controls and exclude them from competitive totals. Verify baseline restoration after every attempt.
- Run one fresh AI trial each for A, B and C under the same model, effort, context and task wording apart from strategy. Log discovery, calls, checks, retries and final outcome. Fresh contexts require separate authorization. A replay cannot measure AI thinking.
- Use a local JavaScript runner to replay each captured strategy through MCP. Separate cold starts, warm up once per method, then run five paired rounds with rotated order. Record the schedule and any remaining order imbalance. Keep timeouts, retry limits and verification identical. A replay of C measures its recorded choices only.
- Pilot success requires attributable measurements, complete attempt logs, a working negative control and repeatable scene resets. The pilot validates the system. Do not select a winner from it.

## Test order

Proceed one category at a time. Report each before advancing. Start at medium size, then expand uncertain, costly, failing or quality-sensitive comparisons. Record untested sizes explicitly.

| ID | Category | Planned coverage |
| --- | --- | --- |
| 01 | Create and position | 10, 100 and 1,000 independently editable objects |
| 02 | Procedural modeling | Simple and complex shapes, topology and dimensions |
| 03 | Mesh editing | Small and dense meshes, vertex positions and connectivity |
| 04 | Materials and nodes | Simple and complex graphs, assignments and visible output |
| 05 | Lighting | Single and multiple lights, transforms, energy and appearance |
| 06 | Camera setup | Lens, transforms and framing |
| 07 | Animation | 100, 500 and 1,000 frames, keyframes, interpolation and evaluated motion |
| 08 | Rigging | Small and complex armatures, hierarchy, rest transforms and poses |
| 09 | Facial controls | Equal shape keys, weights and evaluated deformation |
| 10 | Geometry measurements | Reference sizes and known numerical answers |
| 11 | Camera QA | 100, 500 and 1,000 frames with known framing failures |
| 12 | Animation QA | 100, 500 and 1,000 frames with known motion errors |
| 13 | Still rendering | Same scene, engine, GPU, samples, seed, resolution and image checks |
| 14 | Production workflow | Held-out mixed tasks including add-on dependencies where appropriate |

Test batching and error recovery across applicable categories. Track Python-only dependencies separately. Respect the user's live-view, GPU, media and project rules. No production video is required.

## Measurements and decisions

- Record request-to-verified-result time and request-to-final-response time. Include retries, discovery, checks and recovery. Track MCP round trips separately. Do not add overlapping intervals twice.
- Report serialized MCP request and reply tokens using a named tokenizer, separately from model usage. Record initial schemas and instructions once per applicable session. Do not add protocol estimates to actual provider totals.
- Sample Blender and server memory separately. Report baseline, peak, change, units, sampling interval and GPU usage where relevant. Short spikes can be missed. Do not sum unrelated peaks.
- Keep raw run times, paired differences, median, spread, sample count, failure rate and first-pass success. Five repetitions are screening only. Do not report a reliable P95 from five runs. Expand close results with balanced repeats and report uncertainty.
- Freeze tolerances, equal timeouts, retry budgets and a meaningful win threshold per task before measuring. Compare outputs with an independent checker and matched views where relevant. A wrong result fails even if the call succeeded.
- Divide all attributable time, tokens and charges, including failed attempts, by verified successes. With zero successes report failure, never zero cost. Report cold and warm results separately.
- Use [WIN.md](WIN.md) for per-task recommendations. If fastest and cheapest differ, show both and state the trade-off. Leave close or incomplete results undecided. No automatic router or implementation changes during benchmarking.
