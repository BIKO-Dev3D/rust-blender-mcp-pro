# Rig benchmark • 13 December 2026

Windows, Blender 5.3 RC, release builds. The official Blender MCP invoked the installed Python rigging references. Rust Pro ran native operations with script execution disabled. All fixtures were generated with the existing Rigify reference inside separate background sessions. No installed skill or MCP configuration was changed.

## What was measured

Each workflow checked the source armature, constructed a constrained game hierarchy and checked the result. Each server used the same three saved files, with ten fresh Blender sessions per file. One wrong-name call per fixture tested recovery. The corrected call was the first normal check. There were 90 successful calls and three expected errors per side. The three errors were included in the aggregate. Session launch, readiness, opening the files, saving comparison copies, diagnostics and shutdown are outside the timed task.

| Median per successful workflow | Official tokens | Pro tokens | Official ms | Pro ms |
|---|---:|---:|---:|---:|
| Basic human, 222 → 36 bones | 909 | 222 | 160.61 | 32.82 |
| Human, 706 → 161 bones | 940 | 225 | 195.82 | 95.88 |
| Basic quadruped, 283 → 47 bones | 865 | 219 | 170.00 | 37.84 |

| Across all fixtures | Official | Rust Pro |
|---|---:|---:|
| Initial catalog and instructions | 5,769 | 2,392 |
| Scored payload tokens | 28,535 | 6,789 |
| Requests plus reply text only | 17,443 | 4,098 |
| Wrong names only, three errors | 1,395 | 129 |
| All benchmark calls including setup and close | 35,219 | 16,449 |
| All benchmark calls plus one catalog and instructions | 40,988 | 18,841 |
| Sum of scored call times | 5.441 s | 1.725 s |
| Peak observed combined working set | 273.15 MiB | 211.86 MiB |
| Peak observed MCP chain alone | 74.48 MiB | 15.41 MiB |

Payload counts use js-tiktoken 1.0.21, o200k_base, compact JSON request names and arguments plus complete serialized MCP results. The alternative text metric excludes structured data and wrappers. The official server often includes both text and structured output. These counts describe the captured traffic. They cannot establish billed model tokens, client-side schema selection, AI reasoning or how often an AI chooses a correct call. The fixed tasks needed no schema lookups. The overhead comparison is against the prior Pro catalog of 2,393. Redundant metadata was removed as the rig tool was added.

Durations are wall-clock request to parsed response, including transport but excluding subsequent tokenization. Python setup includes the normal rigify_build.run entry point enabling Rigify. Official Blender launches are external to MCP. Pro launches through session. Their setup durations are not comparable. Memory was sampled by process name at median intervals shown in [raw results](rig-results.json). The monitor excluded already-running processes and the Node client. Shared pages may be counted twice, short spikes missed and unrelated newly started processes included. No VRAM measurement was made.

### Faster Python comparison

Three additional runs per fixture called the installed game_skeleton helper directly, skipping Rigify setup and returning only the created count. Median workflow durations were 72.52, 106.20 and 69.31 ms respectively, with 818, 849 and 774 payload tokens. This smaller trial shows how much the Python entry point matters. The main result does not isolate a language effect.

## Quality and failures

The first official builder attempt failed to enter Edit Mode without an active object. The first direct helper attempt failed similarly. Those separate diagnostic calls consumed 657 and 486 tokens. Supplying the background window context fixed both without editing Python files. Rust initially used a parent-relative Z axis to repair roll. Its postcondition failed and Blender rolled back the edit. That failed call consumed 53 tokens. Rust now reflects the armature-space rest axis and ignores isolated nondeforming handles when choosing the hierarchy root for the origin check. Diagnostic failures are separate from the scored run.

Ten intentional Rust error cases consumed 928 payload tokens. They covered duplicates, cycles, zero length, invalid chain length, occupied output name, invalid influence, wrong object type, transaction failure, confirming rollback and refusing roll repair after joint drift. A saved two-bone IK chain was reopened. The X limits read back as -1 and 1 radians, all three limit axes were active and the constraint pointed to IK_Hand.L. Changing its target changed the tip matrix. FK restored the displayed starting matrix. Influence switching does not guarantee seamless pose matching.

The exported files were independently reopened and compared by bone name. All 244 bones agreed on parenting, deform flags, head, tail and rest Z axis. Maximum observed coordinate and axis differences were zero. The chart below projects those saved coordinates. Intentional gaps between disconnected bones are preserved.

![Rest hierarchy comparison](rig-preview.png)

The three fixtures contain control skeletons without bound character meshes. The comparison does not establish mesh deformation, action baking, animation retargeting or production character quality. Python can redirect mesh bindings. Rust leaves them unchanged. A passing skeleton check still needs warnings reviewed before export.

## Reproduction

Use the Windows environment described in [Pro benchmark setup](pro-benchmark.md), with the installed Blender character rigging scripts. From the Pro checkout, create target/rig-study and use fresh output paths. The harness launches separate Blender processes. The controls and trial modes save test files under target/rig-study.

```powershell
cargo build --release --locked --offline --workspace
cargo test --release --locked --offline --workspace
New-Item -ItemType Directory -Force target/rig-study
node docs/rig-bench.mjs official fixtures 1
node docs/rig-bench.mjs official context 1
node docs/rig-bench.mjs pro trial 1
node docs/rig-bench.mjs pro controls 1
node docs/rig-bench.mjs pro pose 1
node docs/rig-bench.mjs pro quality 1
& ./docs/rig-memory.ps1
& ./docs/rig-memory.ps1 -Sides official -Mode helper -Times 3
node docs/rig-results.mjs
& ./docs/rig-preview.ps1
```

The native implementation extends EL4CTEO/rust-blender-mcp under the existing Apache-2.0 license. The separate installed MIT-licensed blender-skills references rig_check.py and rigify_build.py informed the algorithm and served as benchmark baselines. Blender, Rigify and the official MCP remain external. Blender supplies RNA, edit mode, dependency updates, constraint evaluation and undo. Rust performs hierarchy planning, vector math, validation, repair decisions and output comparisons within the tool. The test harness checks cross-server results independently.
