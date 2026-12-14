# Grid 100 pilot

## Outcome

No winner selected. [Measurements](observations.md) include all five pairs, warm-ups, first submissions, memory and wire counts. See [model counters](usage.jsonl), [prompt and context differences](prompt.md) and [per-attempt metrics](metrics.json). All three trials used gpt-6.3-astra at medium effort. Each had one verified success and no correction. All three warm-ups and 15 paired replays passed on the first attempt. All 21 one-step resets matched. The replay runner exited with code 0. Both tracking files contain all 21 outcomes.

The four measured manifests match on binary, runner and checker hashes, PID 28792, policy blender and schema counts. Each fresh strategy matched its replay JSON. Each method used a fresh MCP process for its AI trial. Replays shared one process. Blender remained open. No cold Blender timings were taken.

| Method | Captured path | Mean warm MCP ms per success | Median warm MCP ms |
|---|---|---:|---:|
| A | [Atomic batch](A-2026-12-14T08-06-11-627Z/strategy.json) of 100 object creates and selection restoration | 327.78 | 333.01 |
| B | [One exec](B-2026-12-14T08-07-05-250Z/strategy.json) building one BMesh cube and writing 100 independent meshes | 13.28 | 13.18 |
| C | [One exec](C-2026-12-14T08-08-00-595Z/strategy.json) building one mesh with from_pydata and making 99 independent copies | 16.68 | 16.66 |

Rust dispatched A through PyO3 to Blender's primitive operator. B and C used Python loops with Blender's BMesh or mesh data APIs. The 25.3-fold A/B median ratio compares different workflows. It cannot isolate Rust versus Python computation. The timer measures the workload MCP round trip including serialization and response handling. There is no separate Blender kernel timer.

B had the lowest measured replay time in all five rounds and the fewest total model tokens in one trial. C finished its full turn first. B reached the independent check first. Their fresh gaps are below 10%. B and C had extra authorization exchanges, and cached inputs differed. One turn each cannot establish end-to-end reliability. The agent turns exclude parent orchestration. Outer tool timestamps include discovery but do not isolate nested discovery MCP latency. No separate thinking clock, actual charge or GPU sample was available. Memory sampling can miss entire B and C workload calls. Do not rank RAM or infer a price. Counts and turn times are per successful fresh trial. The controls and setup errors are separate.

The first category still has untested sizes 10 and 1000. No D strategy has been selected. Future trials require separate authorization.

Preflight matched the saved baseline and exited with code 0 on the existing visible test window. This checks runner cleanup without repeating the separate launch path. The earlier discovery and shutdown failures remain in Phase 0.

## Frozen before the first trial

Use the [setup record](../telemetry.md) hardware and binary. Blender PID 28792 only. Fresh contexts run sequentially A, B, C. Each submits one writable transaction through the same pinned JavaScript client, with one correction allowed after a verified reset. MCP timeout 120 seconds per request. Include discovery, checks, retries and final response in fresh task time. No estimate for missing cost or thinking. Count actual cached inputs and reasoning as subsets. Use recorded model and effort to check comparability.

Create Bench_000 through Bench_099 as 100 independent editable unit cubes at (2*(i%10), 2*floor(i/10), 0). Identity rotation and unit scale. Each must belong directly to the scene root or its existing Collection. Preserve unrelated observed state, active Cube and selection. Require 8 corners, 12 edges and 6 quad faces, tolerance 0.00001. Undo once must restore the observed baseline. The checker accepts both existing collection destinations so Blender's active collection and scene root are equally valid. No visual or GPU measurement for this numeric fixture.

One warm-up ABC then BCA, CAB, ABC, BCA, CAB. First workload calls on separate fresh server processes are distinct from warmed replays. Blender stays warm and model cache is uncontrolled. Each method appears once or twice in each position. Report paired raw times and spread. A 10% median difference is a screening threshold only. No pilot winner. Each directory has a manifest, calls, checks and memory samples. Method path files identify successful captured submissions. First and retry files preserve failures. Replay uses frozen successful payloads only. Independent review overhead outside trial contexts is excluded.
