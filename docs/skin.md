# Skin in Rust Pro

Use `skin` with a fresh single-user mesh in object mode. Bind once, then use check after posing. This build refuses rebind, existing parents, deform groups and existing armature modifiers. Check all requested objects before editing. Keep a separate copy of hand-painted work.

```json
{"action":"bind","armature":"Rig","meshes":["Body"],"limit":4,"clean":0.01}
```

```json
{"action":"check","armature":"Rig","meshes":["Body"]}
```

The solver works in world coordinates. It partitions the mesh by edge connectivity, filters candidates by shell bounds, and measures distance to deform bone segments. On straight chains it estimates the local radius around a shared joint and blends across a common plane. One damped neighbor pass smooths mixed weights. Normalization uses 4,096 discrete units per vertex. Blender provides mesh and bone data, stores vertex groups, manages parenting and evaluates the armature modifier. The Rust path uses no Python weight solver.

Small accessories with no bone midpoint in their bounds follow the nearest segment to their center. This heuristic may fail for clothing or partial meshes. Connected limbs can still share weights. There is no automatic repaint of existing rigs.

Check requires matching vertex count and ordering. The weight verdict covers modifier linkage, weight sums, coverage and influence limits. Edge counts flag lengths outside 50–150% of rest length. The absolute signed volume ratio assumes closed consistently wound geometry. Shell overlaps count separately. Whole-body volume can hide local collapse. Inspect joints visually.

## Benchmark protocol

The comparison uses the installed blender-character-rigging bind_mesh.run reference through the official MCP and the local Pro release with execution disabled. The reference calls Blender's native bone heat solver and Python cleanup. Timing covers one tools/call after file load, including the first reference import. It excludes process startup, scene loading, subsequent audits and screenshots. Differences include solver choice, cleanup and transport. They cannot isolate language performance.

The Windows harness requires BLENDER_PATH, OFFICIAL and the existing js-tiktoken installation under the baseline checkout. From the project root, use skin-fixture.rs to generate target/skin-study/geometry.json, then run node docs/skin-bench.mjs pro fixtures. Keep archived pro-adult.blend, pro-mini.blend and pro-bench.json in target/skin-study/baseline-v1 for historical comparisons. Run docs/skin-memory.ps1 -Times 10, then run node docs/skin-bench.mjs pro with each mode qa, pair and display. Run node docs/skin-report.mjs for [trial data](skin-results.json).

The two scales use one synthetic multipart mannequin. The joint curve was tuned on this mesh. All poses use the same local Z rotations on the left elbow, right elbow, left knee and right thigh. Flex uses −90°, 55°, 45°, −32°. Stress uses −135°, 115°, 90°, −70°. The leg crossings are deliberate. The experiment does not establish accuracy on unseen characters or natural motion.

Token counts use o200k_base on the actual serialized tool arguments including tool name and the full result object. They exclude JSON-RPC envelopes and dialogue. Host billing and cached context are unknown. Memory is the median sampled maximum of summed working sets for fresh Blender and server processes from request start through 30 ms after reply. Shared pages may count twice and short peaks can be missed. The monitoring client is excluded.

