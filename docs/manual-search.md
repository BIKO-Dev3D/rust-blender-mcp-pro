# Offline Blender manual search

Use the Rust Pro server with `blender-manual.zip` beside its executable. Keep the existing Blender extension. The server reads the archive on the first search and retains its index for the process lifetime. No Blender session, Python interpreter or network connection is required. Restart the server after replacing the archive.

## Search

Call `inspect` with these arguments.

```json
{"action":"manual","query":"cloth self collision"}
```

Search returns four ranked passages by default. Each result includes a zero-based index, manual path, source line, section breadcrumb, relevance score and excerpt. Query terms can occur in the same paragraph, its section titles or its path. Matching ignores case and common English filler words. The index matches common word forms such as bake and baking. For an unknown ASCII word of 5 to 32 characters, search tries a single edit or adjacent letter swap, favoring a spelling that occurs with the other terms. Short identifiers stay exact. If no match exists, the engine can drop a generic verb such as fix when at least two terms remain. The corrections field identifies spelling and fallback changes. Check it before relying on a result. Scores rank passages within one query. Repeated sections receive a lower score. This searches the local text snapshot. It does not retrieve images or guarantee that the documentation matches the running Blender version.

## Get context

```json
{"action":"manual","query":"cloth self collision","extra":{"limit":2,"context":1}}
```

Limit accepts 1 through 20. Context includes up to three paragraphs on each side inside the section. Use `extra.start` for the first hit on a results page. Use the same query and index to expand a section.

```json
{"action":"manual","query":"cloth self collision","extra":{"index":0}}
```

Expanded text is paged in 3,500-character chunks. Supply `next_start` as `extra.start` alongside the same index to continue. The hit line refers to the source file. The displayed text normalizes spacing and some RST markup. Use a standalone call outside batches. The existing `docs` action still queries the live API.

## Refresh and test

After building the release server, run `./docs/pack-manual.ps1 -Source <path-to-English-manual-RST-root>` in PowerShell. The root must include index.rst and copyright.rst. This replaces the local data archive. Run `node docs/manual-review.mjs` to test the release server with a complete English snapshot.

## Attribution

The [Blender Manual](https://docs.blender.org/manual/en/dev/) is by the Blender Documentation Team. Its text is available under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) or later except as noted in copyright.rst. The local archive retains the original RST files and attribution. Excerpts are reformatted. Respect the separate exceptions for trademarks, code and other assets.

Reference behavior was reviewed in Blender Authors' Blender MCP manual search (GPL-3.0-or-later). Search and ranking are implemented in Rust.
