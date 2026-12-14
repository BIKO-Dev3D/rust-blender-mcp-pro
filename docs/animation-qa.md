# Animation QA

Use `animation_qa` on an existing animation. The native bridge reads Blender's evaluated poses and mesh data. Blender handles dependency graph evaluation. The checks run in Rust and do not repair the clip.

- `{"action":"audit","object":"Receiver","frames":[1,48],"feet":["leg_joint_L_5","leg_joint_R_5"],"in_place":true,"ground_z":0}` checks the active action and samples foot contact. Use actual bone names. Review suspected sliding in playback, especially around toe-off. The original walk triggered a possible false positive on frames 43–48.
- `{"action":"loop","object":"Receiver","frames":[1,48]}` compares the seam, including changes in linear velocity. Use a matching end pose for this check. A cyclic clip ending one sample before the repeat can show a mismatch. Check `speed_checked` on short clips. Nonuniform scale and shear limit pose decomposition.

## Local measurements

[Trial data and diagnostic output](animation-results.json) cover one repeated 48-frame walk using [Cesium Man](https://github.com/KhronosGroup/glTF-Sample-Assets/tree/main/Models/CesiumMan) by Cesium, © 2017, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), retargeted with a separate floor-dip variant for verification. The live comparison shows inputs. Both implementations inspect the same clips.

Three fresh Blender runs per length and method. The median audit time excludes startup and file loading. Memory is the median sampled peak of summed Windows working sets for Blender and server processes through 30 ms after each call. Sampling can miss peaks and shared pages can count twice. Token counts use o200k_base on serialized MCP parameters and results, excluding RPC envelopes, model dialogue and billing overhead.

| Frames | Official ms | Pro ms | Official MiB | Pro MiB | Official audit tokens | Pro audit tokens |
|---|---:|---:|---:|---:|---:|---:|
|100|465.5|82.4|262.6|203.8|321|242|
|500|1976.3|374.7|263.4|204.3|321|242|
|1000|3799.7|716.8|263.6|204.4|323|238|

Including setup and teardown calls, the respective median token totals were 542/580, 542/580 and 546/578. The official harness launched Blender outside MCP. Pro used explicit launch, open and close calls. Catalog plus instructions are separate at 5769/2725. Timing differences include both the bridge and analysis algorithms.

Both found the frame 24 dip, flagged the position jump and passed a stationary control. Only Pro caught the seeded reversal with matching endpoint positions. Early attempts failed on Rust keyframe access and an invalid official result wrapper. Both were corrected before the 18 timed trials. The installed reference stayed unchanged.

With the local fixtures and environment configured, run `./docs/animation-memory.ps1 -Times 3` then `node docs/animation-report.mjs` from the repository root. The report also requires both cases runs from the benchmark harness.
