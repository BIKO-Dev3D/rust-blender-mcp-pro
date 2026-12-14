# Frame objects in a live 3D viewport

Use Rust Pro extension 0.5.8 and the matching MCP server. The `look` tool accepts `view=focus` on a bridge advertising `focus`. The operation changes the viewport and requires write access.

Frame the current object selection with this request.

```json
{"view":"focus"}
```

Frame named objects without selecting them.

```json
{"view":"focus","targets":["Character","Jacket"]}
```

The operation returns an object count, up to 12 target names, a world-space center, view distance, projection mode and normalized rectangle in left, top, right, bottom order. Use `{"view":"viewport"}` separately to request a picture.

## Behavior

Rust evaluates the world-space bounding corners and computes a perspective or orthographic fit. It verifies the projected corners using Blender's updated matrix. Projection checks cover the viewport rectangle and clipping planes. They cannot detect obstructions by other objects or interface panels. Framing preserves object selection and object transforms. In Edit Mode the unit of framing is still an object, not individual vertices.

Use one interactive window in the target Blender process. Focus chooses its largest 3D area. If none exists, call `scene` with `{"workspace_action":"editor","name":"3D Viewport"}`. Leave quad view or locked view first. Focus exits an unlocked camera view. It refuses to move a locked camera, reveal hidden objects or change clipping distances. Empty selections and zero-size bounds produce errors. If the projected bounds fail verification, the operation attempts to restore the previous viewport.

## Review

Build the release workspace and set BLENDER_PATH. Run `node docs/focus-review.mjs interactive` to test a separate factory scene. The review script changes only that disposable scene and leaves its window open. The `background` option tests rejection without an interactive viewport.

The reference behavior was reviewed in Blender Authors' Blender MCP `jump_to_view3d_object_by_name` (GPL-3.0-or-later). Rust Pro uses Blender RNA through PyO3 for evaluated bounds, viewport state and projection updates.
