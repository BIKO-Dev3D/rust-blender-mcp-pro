# Camera QA comparison in warm Blender sessions

The current Rust MCP had lower median latency in all nine comparisons. It won 52 of 54 paired runs. The two reversals occurred in Classroom at 500 frames. The small Classroom difference is workload-specific.

| Scene | Frames | Rust ms | Python ms | Python time / Rust time | Peak Blender MiB, Rust / Python |
|---|---:|---:|---:|---:|---:|
| Animated cube | 100 | 17.81 | 42.55 | 2.39 | 193.58 / 193.63 |
| Animated cube | 500 | 88.50 | 222.51 | 2.51 | 194.31 / 194.32 |
| Animated cube | 1,000 | 180.36 | 451.06 | 2.50 | 194.41 / 194.43 |
| BMW | 100 | 6.21 | 17.46 | 2.81 | 209.85 / 209.86 |
| BMW | 500 | 28.72 | 81.20 | 2.83 | 210.39 / 210.41 |
| BMW | 1,000 | 55.49 | 160.77 | 2.90 | 210.39 / 210.41 |
| Classroom | 100 | 166.17 | 180.15 | 1.08 | 277.49 / 277.51 |
| Classroom | 500 | 827.27 | 880.29 | 1.06 | 277.83 / 277.84 |
| Classroom | 1,000 | 1,571.29 | 1,665.81 | 1.06 | 277.97 / 277.99 |

## What was measured

One isolated Blender 5.3.0 RC process per scene on Windows. The same process hosted the release bridge and the unmodified [Python reference](https://github.com/EL4CTEO/blender-skills/blob/ab56338e2c785a959d99fbaf31424e3dbae301fd/skills/blender-camera-framing/scripts/camera_frame.py). Each implementation ran two 100-frame warmups before measurement. Each length used six pairs, alternating which ran first. All 108 timed workloads completed with identical repeated reports within each implementation.

Both paths checked frames 1 through N in consecutive 100-frame requests with a fixed camera, one subject, a 5% inset and no occluders. The Rust tool limits one call to 300 samples. Timings sum complete MCP request latencies, excluding startup, loading, checking results and memory marker writes. Rust used the typed tool. Python used the same server's read-only exec request to invoke the loaded reference. The tools differ in dispatch and result serialization. Rust reports every frame and Python summarizes failures. These are workflow timings, and do not isolate either projection algorithm.

Memory is the largest observed Blender process working set during each path. The collector waited 5 ms between polls, with additional scheduler and polling overhead. A separate 40-pair repeat covered missed short BMW samples. Both implementations shared resident libraries and caches. Small differences cannot establish a memory advantage.

## Accuracy and scope

The animated fixture extends the cube motion through frame 1,000. [BMW](https://download.blender.org/demo/test/BMW27_2.blend.zip) uses carShell and Camera, with 129 objects and 62,436 reported triangles. [Classroom](https://download.blender.org/demo/test/classroom.zip) uses corkboard.001 and renderCam, with 985 objects and 208,878 reported triangles. BMW framing was static. Classroom's configured range ends at 145. Later frames were evaluated beyond that range. The workloads do not represent 1,000 distinct animated production poses.

Python returns at most 20 detailed failures per request. A separate verification pass used 20-frame windows to compare every frame's issue list against the Rust 1,000-frame results. The tools agreed on all 3,000 classifications, including 876 animated framing failures, 1,000 BMW framing failures and zero Classroom failures. The largest absolute difference across failed-frame bounds and 20-frame union bounds was 0.000000641 in normalized coordinates. Python rounds to six decimals. This is agreement with the reference, not independent ground truth. Camera previews were inspected for both public projects. Occlusion, camera cuts and other tools were outside the comparison.

[Raw timing samples, memory summaries and accuracy results](camera-paired-results.json)
