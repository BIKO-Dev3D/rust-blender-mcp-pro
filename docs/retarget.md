# Retarget motion in Rust Pro

Use the local release with `--pro`. The tool reads evaluated source transforms and writes a new quaternion action on an unanimated FK target. Start with a copy and matching rest poses. Preview first, review unmapped bones, bake, then check playback.

```json
{"action":"preview","source":"Armature","target":"Receiver"}
{"action":"bake","source":"Armature","target":"Receiver","frames":[1,48],"name":"Walk"}
{"action":"check","source":"Armature","target":"Receiver","frames":[1,48]}
```

An explicit `map` replaces automatic matching. Each key names a target bone and each value names its source. Use `hips` for a nonstandard target pelvis name. Pass the same options to check. The `in_place` option omits hip translation. An inclusive range accepts up to 10,000 frames and 500,000 mapped bone samples. The source action supplies the default range.

## Behavior and limits

- Rust measures world rotation change from rest and applies it in the target parent space. Quaternion signs stay continuous across frames. Blender evaluates the scene and stores linear F-curves in a slotted action.
- Scale comes from paired rest-height differences below the hips. Moving the whole rig vertically leaves those differences unchanged. With no lower pair, the solver tries local hip height and then object scale. Unusual root helpers and non-upright poses can bias that choice.
- The check reads back actual evaluated poses over the requested frames. It reports maximum rotation error in degrees and hip displacement error in Blender units. A missing hip match disables that measurement. The error check shares the solver's scale estimate, so validate the reported scale against known proportions.
- Existing actions, NLA tracks, target drivers, constrained target bones, ambiguous source matches, unsupported transforms and unkeyed target offsets can prevent a bake. Unmapped bones may remain at rest. The solver transfers rotation and one translation channel group. It has no foot locking, IK correction, automatic rest-pose alignment or general scale animation.

## Measured results

[Per-trial results and replay checks](retarget-results.json) cover Blender 5.3 RC on Windows. The source was [Cesium Man](https://github.com/KhronosGroup/glTF-Sample-Assets/tree/main/Models/CesiumMan), © 2017 Cesium, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The local tests renamed the pelvis, created separate target rigs, changed proportions and added comparison labels. The installed blender-animation retarget.py was the unchanged reference.

| Frames | Python ms | Rust ms | Python MiB | Rust MiB | Python tokens | Rust tokens |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 48 | 95.3 | 42.0 | 261.7 | 203.4 | 272 | 135 |
| 100 | 147.1 | 90.0 | 263.0 | 204.6 | 272 | 135 |
| 500 | 635.2 | 345.9 | 267.2 | 211.8 | 272 | 135 |
| 1,000 | 1,354.3 | 703.0 | 273.7 | 220.2 | 275 | 137 |

Three fresh Blender trials per row and method, all 24 bakes completed. Medians cover the bake request after loading the same neutral target. Memory is the median sampled maximum summed working set of the benchmark Blender and server processes through 30 ms after reply. Shared pages may count twice and short peaks can be missed. Tokens count the serialized tool name, arguments and full response using o200k_base. Lifecycle, preview, replay checks, dialogue and model billing are excluded. Catalog plus instructions measured 5,769 tokens for the official server and 2,607 for Pro.

The walk contains 48 animated frames. Longer ranges extend the last pose. The neutral-target mesh check compared 112,224 world-space vertex samples per method at 1 mm export resolution. Both had roughly 1.09 mm mean and 4.24 mm maximum differences from the source. Earlier tests using an uncleared target pose gave different results.

For the elevated target, the known scale was 1.15 and the elevation was two units. The official script reported 4.0955 and Rust reported 1.15. Maximum hip errors over 48 frames were 0.14008 units and under 0.000001 units respectively. A second test rebuilt the target with DEF-prefixed names and changed rest axes. It also mapped all 19 bones. These tests cover one clip and do not establish accuracy on unrelated character families.

## Reproduction

The local harness uses the existing human-study/authored.blend, the official executable in OFFICIAL, Blender in BLENDER_PATH and js-tiktoken in the baseline checkout. Run from the project root. For each pair below use `node docs/retarget-bench.mjs SIDE MODE`.

1. Run official setup, pro reset and pro scaled.
2. Run `./docs/retarget-memory.ps1 -Times 3` in PowerShell.
3. Run pro qa, pro raised, official raised and pro verify.
4. Run pro demo, official demo and pro platform-view. The review file is target/retarget-study/Retarget-platform.blend.
5. Run `node docs/retarget-report.mjs`.

