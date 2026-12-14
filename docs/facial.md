# Facial controls

The `facial` tool uses Rust to inspect relative shape keys, separate expressions, mirror deltas and validate poses. Blender provides mesh and key storage, animation evaluation and viewport drawing through RNA. The extension requires a matching bridge with the facial capability.

| Action | Example arguments in Pro mode |
|---|---|
| Inspect sculpted channels | `{"action":"report","object":"Head","extra":{"detail":true}}` |
| Create missing blank channels | `{"action":"arkit","object":"Head"}` or `visemes` |
| Split a sculpt | `{"action":"split","object":"Head","source":"Smile","extra":{"falloff":0.02}}` |
| Reflect an existing side | `{"action":"mirror","object":"Head","source":"Smile_L"}` |
| Set selected values | `{"action":"pose","object":"Head","weights":{"SmileLeft":0.7,"SmileRight":0.2}}` |

Use single-user editable meshes in Object Mode. Use `extra.center` for a known local X plane. Omit falloff for the adaptive Rust split. Specify a positive half-width for the linear compatibility mode. The default plane is zero when bounds straddle zero, otherwise the midpoint of X bounds. A bounding box can be biased by accessories or asymmetry. Positive local X means character left. Falloff is the half-width in mesh coordinates. Split requires a nonempty result on both sides. Mirror requires unique symmetric Basis matches. Existing destination sculpts are protected. Pose sets values without inserting keyframes. Drivers and animation may override these values. Driver creation remains outside this implementation.

Report compares each key to its relative key. Names ending in .L, .R, _L and _R are recognized as alternatives to Left and Right. This helps discovery. Exporters requiring literal ARKit spelling may still require renaming. Empty channels need an artist or corresponding geometry.

## Linear baseline validation

The [Face Cap example](https://threejs.org/examples/webgl_morphtargets_face.html) by Face Cap was imported locally from the Three.js example assets. SHA-256 `6BFCE6D0FCBB5839F5102B79733007859FEF7C5DF6D9EB49E2264542810B5F64`. Keep the test asset and derivative scenes local pending permission to redistribute. The Python comparator is the unchanged installed MIT-licensed blender-facial-shapekeys reference.

Each method receives the same Blender file. One measured task requests a detailed 55-key report and splits Smile, Blink and Frown, each captured from paired authored sculpts. Both use a 320-unit half-width. The two fixtures have identical world geometry. One uses the imported local coordinates, the other recenters local X. The demo plays matching left and right control values in 30-frame intervals on the imported mesh.

[Measurements](facial-results.json) include five fresh Blender runs per method per fixture. Each trial sums the four MCP call times and excludes startup, opening, saving and visual checks. First-call module loading is included. Working sets are sampled for Blender plus server processes through 30 ms after the final response, shared pages may be double-counted and short peaks missed. Tokens are o200k_base counts over serialized tool names, arguments and results, including duplicated structured content if present. No RPC envelopes, model dialogue or billing data. The separate withSetup count includes session calls. Official Blender launches outside MCP. Pro explicitly launches, opens and closes through MCP.

To reproduce with the project toolchain, configure BLENDER_PATH, OFFICIAL and BASELINE, place face.glb in target/facial-study, then run docs/facial-bench.mjs with Node for official setup and official prepare. Run docs/facial-memory.ps1 with five repetitions, then official geometry, official authored and node docs/facial-report.mjs. Geometry compares the first saved output of each group across all 2,694 vertices. The harness requires the local reference skill, official add-on, js-tiktoken and release binaries.

## Linear baseline results

| Fixture and method | Median task time | Median sampled peak | Task tokens | With session calls |
|---|---:|---:|---:|---:|
| Centered, official | 181.45 ms | 268.86 MiB | 2,607 | 2,951 |
| Centered, Pro | 30.06 ms | 200.43 MiB | 921 | 1,266 |
| Imported, official | 169.81 ms | 268.78 MiB | 2,607 | 2,947 |
| Imported, Pro | 33.20 ms | 200.46 MiB | 924 | 1,267 |

The initial catalog and instructions cost 4,534 + 1,235 tokens for official and 2,650 + 112 for Pro. The report includes all peak offsets on both paths. Official duplicates structured content in text and lists 36 literal ARKit names that Pro recognizes through aliases. The timing includes MCP transport, different result formats, Python imports and Blender calls. These figures cannot isolate language speed.

All 20 measured tasks returned successfully. The centered controls matched exactly between methods. On the imported mesh the official zero-plane split assigned the full expression to the left control for each pair and left the right control empty. Rust inferred X = 5,593. The artist-authored unilateral shapes supplied an independent check. Relative error below is the L2 norm of the difference from those displacements divided by the L2 norm of the authored displacements, combining both sides across all vertices. Lower is better.

| Expression | Centered, both | Imported, official | Imported, Pro |
|---|---:|---:|---:|
| Smile | 9.95% | ~100% | 9.95% |
| Blink | 0% | 100% | 0% |
| Frown | 6.04% | ~100% | 6.04% |

A linear split cannot recover every authored detail around the center of the lips. Prefer the artist's controls when available. The left/right convention was verified from the signed displacement centroids. Both methods reported an empty tongueOut. One character and three expression pairs are insufficient to establish general facial performance.

The comparison scene uses outputs from the explicit-center run. Its imported Rust coordinate dump matched the automatic run byte for byte. The original fixture preparation encountered a blocked factory reset and an unsupported animation import option. A fresh isolated scene and direct removal of imported animation data resolved those issues before timing. The initial Rust catalog and instructions measured 2,818 tokens. The linear rerun followed a shorter guide and reuse of the Basis coordinates in reports.

## Adaptive Rust split

The default split reads only the reference mesh and selected bilateral sculpt. It weights each moved vertex by squared displacement, sorts by distance from the local plane and measures the inner tenth of the motion energy. This gives a transition width in the local scale of the expression. A cubic smoothstep fades between sides. If the moving regions leave a substantial gap near the plane, the transition stays inside that gap to preserve independent movement. An explicit falloff still selects the linear mode.

The [adaptive benchmark](facial-adaptive.json) removes all six authored unilateral targets from both input files before running the 49-key reports and three splits. The saved targets are used only for scoring. The method was calibrated on this face. This is an in-sample comparison against the same fixed-width Python reference. Python can be tuned per expression by supplying other widths. Generalization to unseen characters remains untested.

Reproduce with FACE_ADAPTIVE=1. Copy the original fixture.blend, centered.blend and authored.json into target/facial-adaptive. Run official blind to remove the six keys. Repeat the memory harness, official geometry, official view, pro snap, then the report. The live adaptive comparison uses the centered input to isolate the effect of the transition. The previous window demonstrates the offset origin case.


| Final run | Official Python | Rust Pro |
|---|---:|---:|
| Centered median task | 168.47 ms | 26.13 ms |
| Centered sampled peak | 268.52 MiB | 200.70 MiB |
| Centered task tokens | 2,455 | 872 |
| Centered with session calls | 2,684 | 1,223 |
| Imported median task | 177.49 ms | 21.23 ms |
| Imported sampled peak | 268.49 MiB | 200.77 MiB |
| Imported task tokens | 2,455 | 875 |
| Imported with session calls | 2,682 | 1,224 |

All 20 tasks completed. Sampling yielded 1–4 memory observations per Pro trial, so brief peaks may be missing. Every trial verified counts and the chosen plane. Geometry checks used the first saved result per group. On the centered mesh, adaptive splitting reduced smile displacement error from 9.95% to 5.63% and frown error from 6.04% to 4.37%. Blink remained exact. The same Rust errors held on the offset mesh to two decimal places. The largest two-half reconstruction difference was 0.000977 local units. This is a small rounding cost compared with the fixed-width baseline. Widths were 1,102.5 units for Smile, 707 for Blink and 1,060.5 for Frown.
