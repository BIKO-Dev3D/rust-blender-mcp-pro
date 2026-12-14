# Three-server benchmark

The suite compares the installed Blender Authors MCP, the 23-tool extended Rust server and the Pro build. All runs use portable Blender 5.3 RC on Windows. The official MCP uses its installed background command on a loopback port and calls the existing camera_frame and qa_check references. Rust and Pro use the same native QA algorithms through a loaded bridge, with script execution disabled. Each server runs separately. The user's live scene is excluded.

## Results from 13 December 2026

| Measured quantity | Official | Rust extended | Pro |
|---|---:|---:|---:|
| Definitions + instructions | 5,769 | 19,653 | 2,393 |
| First trial of each task, including one error and recovery | 99,455 | 446,516 | 5,648 |
| All 522 scored calls, full payload tokens | 988,313 | 4,459,157 | 55,085 |
| All 522 scored calls, requests + text only | 555,137 | 133,465 | 44,772 |
| All calls including setup, plus one catalog and instructions | 995,169 | 4,479,464 | 58,132 |
| Wrong name plus corrected query, tokens | 693 | 667 | 155 |
| Total measured time for scored calls | 45.25 s | 28.17 s | 28.48 s |
| Peak observed working set, Blender + server | 357.39 MiB | 320.36 MiB | 320.41 MiB |
| Peak observed server chain alone | 74.89 MiB | 15.72 MiB | 17.31 MiB |

Pro used 94.4% fewer serialized task tokens and 37.1% less summed call time than official on this camera-heavy suite. Pro took 1.1% longer than Rust extended overall. Small timing and memory differences may be noise. The protocol payload reduction reflects summarization and differing reference output formats. It does not imply the same reduction in model fees.

### Median tokens / milliseconds per task

| Task | Official | Rust extended | Pro |
|---|---:|---:|---:|
| File | 149 / 6.98 | 135 / 0.87 | 62 / 0.45 |
| Scene | 575 / 9.98 | 252 / 0.43 | 128 / 0.45 |
| Cube | 416 / 11.79 | 617 / 1.11 | 105 / 1.04 |
| Animated 100 | 2,644 / 45.87 | 9,264 / 16.72 | 98 / 17.51 |
| Animated 500 | 13,304 / 295.24 | 46,496 / 83.67 | 490 / 89.72 |
| Animated 1,000 | 26,630 / 573.78 | 93,041 / 169.10 | 982 / 179.26 |
| BMW 100 | 2,668 / 23.92 | 9,409 / 6.23 | 99 / 5.58 |
| BMW 500 | 13,340 / 114.98 | 47,045 / 30.63 | 495 / 27.34 |
| BMW 1,000 | 26,681 / 266.58 | 94,095 / 61.16 | 992 / 56.41 |
| Classroom 100 | 468 / 163.00 | 8,905 / 147.32 | 96 / 154.75 |
| Classroom 500 | 2,340 / 927.14 | 44,565 / 739.38 | 480 / 775.35 |
| Classroom 1,000 | 4,681 / 1841.11 | 89,142 / 1508.82 | 961 / 1492.27 |
| Floating 100 objects | 4,866 / 131.24 | 2,883 / 3.27 | 505 / 3.15 |

### Quality and exceptions

All three returned the expected facts or expected missing-object error in 522/522 scored calls each. They agreed on the failure counts for each 100-frame chunk checked in the first 1,000-frame runs. For the animated fixture, 997 frames failed framing. BMW had 1,000 failures and Classroom zero. The reference returns at most 20 failing examples per chunk. In 400 returned examples, the issue lists matched Rust and maximum absolute normalized bounds difference was 0.000000571. The reference and original Rust identified the same 50 floating names. Separately, Pro historical reports matched the original Rust frame arrays across 3,000 frames and all 100 placement records.

Visual inspection of the BMW and Classroom previews and the animated fixture confirmed a limitation of framing-only checks. The Screen object blocked 9/9 samples at frame 1 despite the subject being in frame. A separate isolated preview showed the cube inside the frame at 1, entering the unsafe bottom margin at 4 and outside the frame at 20. Pass occluders explicitly when visibility matters.

The separate Pro guard run exercised eight deliberate errors (1,003 tokens in failed calls). It also fetched all 23 detailed schemas for 20,731 tokens. That would erase the initial catalog advantage if done routinely. In separate quality checks, retrieving 31 historical reports cost 304,398 tokens. One full 100-frame report lookup alone took 10,173 tokens, exceeding the original 9,264-token direct Rust call. Request full output directly if needed. These are separate diagnostic runs, excluded from the three-way summary workload.

## Scope

- File state, three named objects and Cube identity/type are checked ten times in the factory scene.
- One intentionally wrong name followed by one corrected Cube lookup adds two measured calls. That recovery sequence is scripted.
- Each camera task covers 100, 500 or 1,000 consecutive frames in the saved animated Cube, BMW and Classroom projects. Each case runs ten times in 100-frame chunks on every server. Larger tasks include all chunk requests and replies. The camera ranges overlap. The saved Cube animation holds its end pose for much of the range.
- The placement task checks 100 named meshes against Base ten times. The reference examines detached islands and includes additional mesh checks. Rust evaluates support gaps. The controlled fixture is comparable for the floating classification only. This does not benchmark equivalent penetration depth or mesh intersection implementations.
- Task success means producing the checked facts, including correctly identifying failing frames. The check is narrower than equivalence of complete outputs. These scripted calls cannot establish an AI's first-attempt success rate.

## Accounting

The tokenizer is js-tiktoken 1.0.21 with o200k_base. Counts use compact serialized tool names plus arguments and complete MCP results, including duplicated text and structured data where present. They exclude JSON-RPC envelopes. The catalog is the serialized tools array. An alternate request-plus-text metric is included in [the JSON](pro-results.json). Neither measures billing, cached inputs, model reasoning or which tool schemas a particular client loads. No independent billed model sessions were used.

The trial records the wall duration from sending each tools/call to receiving its parsed reply, including Blender evaluation and transport. Tokenization happens afterwards and is excluded from that duration. Multi-call durations sum the calls. Setup and file loads are logged separately. The official server needs separate background launches for projects and readiness checks with a fixed delay. No startup speed ranking follows from those numbers. First calls and medians are both recorded. Runs are sequential in fixed order. The timed requests ask for the same facts, but response detail differs. Pro sends a summary and stores bounded historical reports. Requesting the reports costs extra.

Memory is the maximum sampled sum of process working sets in MiB, including Blender and the MCP server chain. The harness excludes processes already running at the start of each side and the Node client. Shared pages can be counted more than once. Sampling can miss transient spikes. No GPU memory or exact private allocation measurement is claimed.

## Failures and corrections

The initial official single-use CLI route timed out repeatedly at 120 seconds. One captured request and error cost 156 payload tokens. Earlier timeout payloads were not fully logged. Waiting for the background add-on's stdout message also timed out. A real file-info readiness check resolved that startup problem. The first scoring code missed the official result wrapper. This was corrected and the affected trials rerun.

An early Pro preview dropped Light. A direct 500-frame request hit both Rust servers' 300-sample limit and cost 69 payload tokens per rejected call. Pro now includes the limit and preserves the three factory object names. A batch routing regression replaced a specific error message. The original handler now returns that error. The integration suite was repeated. Development failures are outside the final controlled trial. They are disclosed here because an all-development token total is unavailable.

## Reproduction

Use an isolated checkout with the native bridge next to the executable. The Node scripts expect the extended checkout at ../rust-blender-mcp-extended or BASELINE. Its target directory supplies the project files and token-study/node_modules/js-tiktoken. See the fixture paths in [pro-bench.mjs](pro-bench.mjs). Set BLENDER_PATH and OFFICIAL to the portable Blender and official MCP executables. The existing Blender reference scripts must be installed in the user skill directory. These tests are Windows-specific. Keep the two checkouts separate.

```powershell
cargo build --release --locked --offline --workspace
cargo test --release --locked --offline --workspace
$env:BMCP_TEST_PRO="1"
cargo test --release --offline --locked --test e2e -- --ignored --test-threads=1 full_workflow batch_atomic_transactions_dry_run_and_revisions collision_advanced_checks_cubes_and_ground camera_qa_reports_framing_and_restores_the_frame instance_argument_routes_a_call_whatever_is_active
node docs/pro-bench.mjs pro guard
& ./docs/pro-memory.ps1 -Sides official,rust,pro -Times 10
node docs/pro-results.mjs
node docs/pro-bench.mjs pro visual
node docs/pro-bench.mjs pro occlusion
```

Local first-repetition payload captures and sampled working sets remain under target. The JSON report omits local scene paths and raw geometry.
