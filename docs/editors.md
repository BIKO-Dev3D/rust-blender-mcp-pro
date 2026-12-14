# Editor navigation

Rust Pro extension 0.5.7 adds editor discovery and navigation to `scene`. Use the matching server and extension. The bridge advertises `editors`. Earlier extensions still support their original tools.

## Discover

```json
{"workspace_action":"editors"}
```

The `visible` map describes the areas of the selected window, including their Blender type, UI subtype and pixel size. The `available` map associates each recognized editor with a candidate workspace. It includes secondary panels. Blender files can define different layouts.

## Navigate

```json
{"workspace_action":"editor","name":"Shader Editor"}
```

Supply a name from `available` or a label such as `Geometry Nodes`, `UV Editor`, `Python Console`, or `3D Viewport`. A generic `NODE_EDITOR` accepts several node tree types. Choose a specific label when the subtype matters.

Rust first checks the active screen, then looks for the largest matching area across saved workspace screens. It submits at most one workspace change, then checks the active tab and visible editor before reporting success. If a workspace has multiple layouts, the screen Blender activates can differ from the candidate. A failed verification can leave the window on the requested workspace. Inspect the active layout before retrying.

Use top-level `instance` to identify a Blender process and `extra.window` for the zero-based window within that process. With multiple windows, choose the index explicitly for navigation. Use interactive mode and standalone calls. Navigation does not move the cursor, create tabs, replace editor types or change the scene selection directly.

## Local review

Build the release workspace and set BLENDER_PATH. From the project root, run `node docs/editor-review.mjs interactive` to test a new factory window. The review restores the starting workspace and leaves the window open. The `background` mode checks refusal of UI navigation.

Reference behavior was reviewed in Blender Authors' Blender MCP `jump_to_tab_by_space_type` (GPL-3.0-or-later). Rust Pro uses Blender RNA through PyO3 for window, screen, and editor access. The search, ranking and result checks run in Rust.
