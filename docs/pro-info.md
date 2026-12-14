# Tool discovery in Rust MCP Pro

The read-only `pro_info` helper works from the active server's registered schemas. It never calls a tool it describes.

If `pro_info` is missing from the tool list, check that your MCP client launches the server with `--pro`. Restart the server after changing the launch arguments and refresh the tool list. To verify discovery without editing a scene, call `pro_info` with `{"tool":"pro_info","fields":"*"}`. The response should list the helper’s own fields.

| Task | Arguments |
| --- | --- |
| Find a tool by keywords | `{"search":"camera framing"}` |
| List field names and required inputs | `{"tool":"render","fields":"*"}` |
| Read one action and one field | `{"tool":"render","fields":"action=plan,frames"}` |
| Inspect a nested argument | `{"tool":"batch","fields":"steps"}` |
| List the helper’s own fields | `{"tool":"pro_info","fields":"*"}` |
| Read the helper’s own definition | `{"tool":"pro_info"}` |
| Read the complete tool schema | `{"tool":"render"}` |
| Fetch a previous result by its report number | `{"report":1}` |

Search accepts 1–12 keywords within 256 bytes. All keywords must match. It returns up to five ranked tools and up to six matched field names per tool. Search results are hints. Check the actual field or full schema before calling a tool.

Use a comma-separated string of up to 16 distinct fields within 512 bytes. For an enum, `field=value` selects help for that choice. Unrecognized values return an error. Field selection preserves top-level required names and relevant nested schema definitions. Tool-specific dependencies may require additional fields. Request the complete schema when needed.

Reports are historical and local to one running server. Restarting it clears its in-memory report cache. A lookup never reruns a previous operation.

## Verification

Run `node docs/pro-info-review.mjs` after building the release server. Supply the numeric PID of a connected Blender instance as an optional final argument to check report retrieval from a scene summary. This test assumes the local js-tiktoken installation used for the previous token study. If a local before.json snapshot exists in target/info-study, the review compares complete schemas with that snapshot. Counts use o200k_base on serialized JSON and exclude conversational context and transport overhead.
