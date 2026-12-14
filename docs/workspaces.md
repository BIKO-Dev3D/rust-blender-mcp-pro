# Workspace navigation

Rust Pro extension 0.5.6 adds workspace navigation to the existing `scene` tool. The extension advertises the `workspaces` capability. A matching server checks it before sending UI requests.

Call `scene` with the following arguments to inspect an interactive Blender instance.

```json
{"workspace_action":"list"}
```

The response includes the workspace names in `available`, the current tab for each window in `windows`, and the selected window index and active workspace. Use the exact name from that file, including spaces and capitalization.

```json
{"workspace_action":"switch","name":"UV Editing"}
```

When several Blender processes are open, select the PID with `instance`. When several windows share the same process, select a zero-based window within it.

```json
{"workspace_action":"switch","name":"Layout","extra":{"window":0}}
```

The server submits the change once and checks the active workspace on subsequent Blender UI cycles. An already active workspace returns `changed:false`. If confirmation times out, list workspaces before retrying. Use separate calls for navigation and subsequent edits. Window order can change when windows open or close.

The bridge uses Blender's window and workspace data API through PyO3. A background process has no interactive workspace to switch. See [editor navigation](editors.md) for editor discovery and switching by editor type.

Reference behavior was reviewed in Blender Authors' Blender MCP `jump_to_tab_by_name` (GPL-3.0-or-later). This implementation uses Rust and does not bundle that tool.
