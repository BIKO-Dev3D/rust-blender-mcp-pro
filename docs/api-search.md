# Blender API search in Rust MCP Pro

Use the existing `inspect` tool in Pro mode. The server indexes declarations from the local Blender API reference on first use. Offline search requires no running Blender instance. The optional live check reads metadata through the existing Blender bridge. It does not execute the operator being researched.

| Question | Action |
| --- | --- |
| How do I perform a workflow? | `manual` |
| Which method or operator is documented? | `api` |
| What does my running Blender report? | `docs` |

## Look up a declaration

```json
{"action":"api","query":"Object.ray_cast"}
```

A bare `ray_cast` matches multiple owners. Check the returned symbol, source file and line before choosing a result. Object and scene methods use different coordinate spaces. Qualified names constrain typo suggestions to the same namespace. The search also accepts keywords such as `camera focal length`. Keyword ordering is heuristic.

To read the arguments and return description, repeat the query with the zero-based hit index.

```json
{"action":"api","query":"Object.ray_cast","extra":{"index":0}}
```

Results default to four hits. Use `extra.limit` (1–20) and `extra.context` (0–3 additional lines). Follow `next_start` with `extra.start`. It counts results in lists and characters within an expanded declaration. Expanded pages contain up to 3,500 characters. A shortened signature carries a truncation flag.

## Check the active Blender version

```json
{"action":"api","query":"bpy.types.Camera.lens","extra":{"live":true}}
```

Select the intended Blender session first. Supply a unique symbol or choose an explicit index. Live checks support operators and members of Blender RNA types. The response includes a short live summary. `live.resolved` checks the returned name only. Compare the actual values and use `docs` for full details. The local snapshot describes the camera lens range as [1, inf], while the tested Blender 5.3 instance reports 1–5000. Prefer the installed version for runtime constraints.

## Local setup and verification

Keep `blender-api.zip` beside `rust-blender-mcp.exe`. This is a data file for the server. To refresh it from a local RST directory, run the following in PowerShell from the project root and restart the MCP server.

```powershell
.\docs\pack-manual.ps1 -Scope api -Source 'C:\path\to\blmcp\data\api'
node docs/api-review.mjs
node docs/manual-review.mjs
node docs/api-live-review.mjs <BlenderProcessId>
```

Replace the process ID placeholder with the numeric ID of an open Blender instance running the bridge. The review scripts test the release binary through MCP. API results are written under `target/api-study`.

The local archive contains 2,062 RST files from the installed Blender MCP reference and an attribution notice. Credit goes to the Blender Authors. See the [Blender API reference](https://docs.blender.org/api/current/). The snapshot version is unconfirmed. Keep the data local pending review of applicable redistribution terms.
