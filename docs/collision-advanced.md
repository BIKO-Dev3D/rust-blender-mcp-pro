# Collision checks for evaluated meshes

`collision_advanced` checks the current evaluated frame without changing the scene. The native bridge advertises this capability to the server. Use a matching build and call the tool directly. It supports read-only sessions and `--exec off`.

## Example

Check two props against a shelf and the floor. The tolerance is in world-space Blender units.

```json
{
  "action": "all",
  "objects": ["Cup", "Plate"],
  "supports": ["Shelf", "Floor"],
  "tolerance": 0.001
}
```

This request checks four subject-to-support pairs. Omit `supports` to compare each pair of subjects and test their bottoms against a horizontal plane. The plane defaults to world Z = 0. Set `ground_z` to change it. Other subjects do not implicitly count as supports. Specify either a plane or a list of supports.

| Action | Result |
|---|---|
| `all` (default) | Surface intersections, penetration and floating checks |
| `intersections` | Surface contacts only, including coplanar contact and touching |
| `penetration` | Surface contacts and available depth measurements |
| `floating` | Support status and vertical gap for each subject |

Use distinct mesh names or globs. Contacts involving other objects are outside the query. Supply `instance` to address a specific Blender process.

## Interpreting a report

- `pairs[].intersects` refers to triangle surfaces. A fully enclosed object can have positive penetration depth and no surface intersection.
- `method: convex_sat` reports the minimum translation distance to separate two closed convex polyhedra, up to numerical precision. Touching yields zero. Full containment includes the distance to move the inner object completely outside.
- `method: bounds` proves disjoint bounds. Depth is zero when requested.
- `method: sampled_intrusion` reports the deepest observed interior surface sample, measured to the nearest surface of an edge-closed mesh. This is a different quantity from minimum separating translation. The algorithm tests vertices and centroids of up to 128 triangles per direction. Thin intrusions can be missed. Open meshes may provide sample points but cannot define the enclosing volume.
- `method: surface_only` reports contacts without an interior depth. A null depth can also mean no positive interior sample was found. Check `depth_unavailable` before using a result to automate corrections.
- `objects[].gap` is the minimum signed bottom height above a ground plane. For explicit supports it measures downward clearance. Contact or embedding counts as zero. A null gap means no support was found beneath the object. `floating` is true if the gap is absent or exceeds tolerance. `below_ground` flags a plane violation beyond tolerance. Do not treat a side contact as proof of physical stability.
- `tolerance` defaults to 0.001. It controls the floating and depth summary thresholds. It does not inflate triangle geometry.

## Implementation limits

The existing PyO3 bridge reads evaluated mesh buffers and object transforms. Rust handles world-space transformation, triangle bounding volume hierarchies, separating axes, projected support gaps, parity and nearest-point queries. No additional dependencies or runtime Python scripts are required.

The tool checks different objects at one frame. It does not detect self-intersections, evaluate continuous motion, simulate gravity or determine balance. Geometry must be finite. Degenerate triangles are skipped and counted. Solid tests require paired edges with opposite winding. This condition cannot rule out every nonmanifold or self-intersecting solid.

The request budget is 120 meshes, 400 reported pairs and one million triangles in total. Individual meshes are limited to two million vertices and three million loops. Split requests exceeding the reply size budget. Convex analysis is bounded at 2,048 triangles per mesh, 65,536 candidate axes and four million vertex projections per construction or query. Larger inputs use sampled intrusion when possible.

## Reproducing the checks

Set `BLENDER_PATH` to the Blender executable. Run these commands from the checkout root with Rust and Node 20 or newer.

```sh
cargo build --release --locked
cargo test --workspace --release --locked
cargo test --release -p rust-blender-mcp --test e2e -- --ignored --test-threads=1 collision_advanced_checks camera_qa_reports full_workflow batch_atomic_transactions
node docs/bench_collision.mjs
```

The harness starts a separate factory session and writes a saved project and report under `target`. With no environment options it runs with script execution disabled. For the optional Python comparison only, set `QA_REFERENCE` to a trusted directory containing the existing `qa_check.py` and `_bpyx.py`. This enables the server's full execution policy for that separate benchmark process. Leave it unset when opening external projects.

The Python reference is [EL4CTEO's MIT-licensed asset QA tool](https://github.com/EL4CTEO/blender-skills/blob/ab56338e2c785a959d99fbaf31424e3dbae301fd/skills/blender-asset-qa/scripts/qa_check.py). Its detached-island check is comparable on the controlled fixture. The script also checks unrelated mesh properties, so its runtime cannot establish a direct algorithm speedup. It does not compute general solid penetration depth.

The public [Blender demo archive](https://download.blender.org/demo/test/) provides BMW27_2.blend.zip and classroom.zip. Keep their project structure intact. Neither project is redistributed here.

```sh
node docs/bench_collision.mjs target/production/bmw27/bmw27_cpu.blend carShell Window Interior SideMirror rearDiffuser plate
node docs/bench_collision.mjs target/production/classroom/classroom.blend corkboard.001 drawing.001 drawing.002 thumbtack.000 thumbtack.004 wall.011
```

## Benchmark results

The [raw results](collision-results.json) cover Windows, Blender 5.3.0 RC c956fd684542, Rust 1.100.1, and a release build. All times are median milliseconds for a complete MCP call, including result transfer. Each case had two warmups. The test reversed the call order on alternating rounds in a shared Blender process.

### Surface intersections

Each project used six named meshes, giving 15 unique pairs. The new action stops at the first contact per pair. The existing `measure overlaps` also counts triangle pairs, so it performs additional work.

| Selection | Evaluated triangles | New median / p95 | Existing median / p95 | Faster rounds |
|---|---:|---:|---:|---:|
| BMW | 119,416 | 49.60 / 52.14 | 78.61 / 81.15 | 50/50 |
| Classroom | 2,084 | 2.40 / 3.30 | 2.52 / 3.14 | 36/50 |

Both tools found the same five BMW and four Classroom contacts. All 30 pair classifications agreed. None of the nine production contacts returned a supported depth measurement. They are reported as surface contacts with null depth. These results validate contact agreement only.

The 10-round pilot also favored the new tool on BMW (50.66 versus 78.21 ms). Classroom reversed direction in that pilot (3.51 versus 3.07 ms). Treat Classroom throughput as inconclusive.

### Controlled support and depth

The saved fixture uses cubes over a common solid base, at offsets of 0, 0.5, −0.25 and 2 world units. The harness verifies contact, floating, gap and depth independently against those offsets. It also checks containment, a narrow support, a missing support, an open sheet, signed plane clearance, negative nonuniform scale and an evaluated bevel modifier.

| Subjects | All new checks | Floating only | Existing placement | Python asset QA, UV off |
|---|---:|---:|---:|---:|
| 10 | 0.76 | 0.68 | 2.01 | 10.21 |
| 50 | 2.20 | 1.75 | 7.26 | 44.47 |
| 100 | 4.20 | 3.16 | 13.38 | 89.21 |

The 100-subject case had 25 touching, 25 penetrating and 50 floating cubes. All 100 analytical depths matched. All three fixture sizes agreed with the Python detached-object list. The existing placement tool also measures tilt and overhang. Its signed vertical gap is different from the new tool's solid penetration depth.

All 240 controlled calls and 300 production calls in the main timing runs completed with repeatable results. A separate memory pass on 100 subjects observed 214.68 MiB for all new checks and 214.75 MiB for Python. These are sampled Blender working sets in the same process, with unequal sample counts. They do not establish a memory saving.
