# Compact Blender MCP

This project extends [EL4CTEO/rust-blender-mcp](https://github.com/EL4CTEO/rust-blender-mcp) 0.5.5. Use the matching 0.6.5 executable and bridge. Start the server with `--pro` for 27 tools including `pro_info`, [scene validation](validate-scene.md) and [viewport recording](record-viewport.md). Standard mode offers 28 tools. Use batch steps for `object`, `modifier` and `nodes` in Pro.

## Geometry measurements

Call `measure` with `{"action":"nearest","objects":["Cube"],"points":[[2,0,0]]}` for the closest evaluated surface, distance, normal and face. Use `{"action":"bounds","objects":["Cube"]}` for world-space extents. Both use the current frame. For checks across frames see [validate_scene](validate-scene.md).

## Project workflow

Use the Rust Pro tools for Blender project work. Keep installed Python skills unchanged. Their existing implementations serve as read-only references for comparisons. Implement improvements in Rust. If a capability is unavailable in Pro, report the gap before using another backend.

## Using Pro

1. Call `session` with `{"action":"list"}` and choose the intended instance. Read `scene` before editing. Names in a summary may be incomplete.
2. Common arguments are shown inline. Pass other tool arguments directly or under `extra` if the client filters undeclared keys. Use `pro_info` with `{"tool":"validate_scene"}` for the full definition when needed. Reuse it for that server version. For shorter lookups, see [focused tool help](pro-info.md). The Rust router always parses the original typed arguments.
3. For file info, scene, inspect, camera QA, scene validation and batch, request `"response":"full"` for the original reply. Summaries can include a report ID. Call `pro_info` with `{"report":1}` to read the original JSON result without repeating work. Reports are historical. The server holds up to 32 entries and 8 MiB of serialized data in memory across its instances. Larger replies pass through. The cache expires at restart. Reports can include scene information, so use a separate process for each trust boundary.
4. For camera issues, `"response":"issues"` lists frame, subject and issue. For placement it filters object rows and retains pairs. Camera ranges are inclusive with up to 300 samples per call. Split larger jobs. Use `look` to inspect camera previews. Numeric checks alone cannot assess art direction.
5. For changes, use an atomic batch with a fresh scene revision. Start with `dry_run:true` to validate arguments and policy. A dry run does not prove that the edits will succeed. Re-read state after manual changes. Avoid duplicate submissions. A nonempty `operation_id` up to 128 bytes is reserved before dispatch except for dry runs. A repeated ID fails closed, including after cancellation or failure. Inspect current state before assigning a new ID. IDs are local to the server process, with a limit of 16,384. There is no cross-restart guarantee.

### Verification example

For a disposable scene with an unparented cube and an active camera, this batch validates a framing check. Only use the optional local translation if explicitly authorized.

```json
{
  "atomic": true,
  "dry_run": true,
  "steps": [
    {
      "op": "verify_camera",
      "args": {
        "objects": ["Cube"],
        "margin": 0.05,
        "repair": {"object": "Cube", "location": [0, 0, 0]}
      }
    }
  ]
}
```

A final `verify_camera` step uses the matching QA arguments. Only the final step of an atomic batch may act as a gate. A failed gate can try one supplied translation for one subject. The gate runs again and a second failure invokes Blender rollback. A successful response exposes verification and repair status. Inspect rollback warnings. File writes and external side effects cannot be undone. Scene revisions are the bridge's change signal and cannot establish every manual edit. The server does not reuse computed geometry from historical reports.

See [camera methodology](camera-qa.md).

## Dependencies and attribution

Rust handles the protocol, geometry calculations, summary generation, checks and repair decisions. Blender supplies evaluated meshes, transforms, camera and timeline data, undo and previews through the existing native bridge and Blender API. Pro adds no Python computation path. The benchmark invokes existing Python references only on the official comparison server. The upstream Apache-2.0 [license](../LICENSE) is preserved. The installed Blender Authors MCP and add-on are separate GPL components. Reference skills from [blender-skills](https://github.com/EL4CTEO/blender-skills) remain external. No project assets are bundled.

See [benchmark notes](pro-benchmark.md) for measurements and limitations.
