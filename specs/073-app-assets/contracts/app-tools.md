# Contract: driver tools

Changes to two existing tools of the app's chat (category `apps`). Every refusal is a `status` result, never an error, as in spec 072. No tool is added, renamed or retired.

## `app_edit`: new `assets` field

```jsonc
{
  "base_version": 4,
  "edits": [{ "find": "</body>", "replace": "<script type=module src=\"./src/main.js\"></script></body>" }],
  "assets": [
    { "op": "write",   "path": "src/main.js",          "content": "import { draw } from './chart.js'; draw();" },
    { "op": "edit",    "path": "styles/app.css",       "edits": [{ "find": "#333", "replace": "#0a6" }] },
    { "op": "promote", "path": "lib/three.module.js",  "file": "three.module.js" },
    { "op": "remove",  "path": "old/legacy.js" }
  ]
}
```

Model-facing docs (`///`) on the new types:

- `assets`: "Changes to the app's files besides the page, applied in order: write or edit text files you author, promote a file of this conversation (a library you saved, a build output, an image), or remove one. Paths are relative (`src/main.js`), the page loads them by that path. Saved in the same version as the rest of this edit."
- `write.content`: "The whole text of the file."
- `edit.edits`: "Exact find/replace pairs, as for the page; read the file with app_read(path=…) first."
- `promote.file`: "A session file of this conversation, by id or name. Its bytes are copied; the session file is unchanged."

Rules:

- `page`/`edits` are optional when `assets` changes something; a draft still needs `page` for its first version.
- `no_change` is returned only when page, manifest, details and assets are all unchanged.

### Results

Unchanged shape on success: `{"status":"saved","version":N,"verification":…,"migrations_applied":[…]}`, plus `"assets": {"added":[…],"changed":[…],"removed":[…]}`.

New problem codes (inside `{"status":"invalid","problems":[…]}`, each with `"asset": <index>` and `"path"`):

| Code | When |
|---|---|
| `asset_path_invalid` | the path breaks a rule of research R5; `message` says which |
| `asset_html` | the path is HTML; "the page is the app's only document" |
| `asset_path_repeated` | two operations name the same path |
| `asset_not_found` | `edit` or `remove` of a path the latest version does not have |
| `asset_not_text` | `write`/`edit` on a binary type, or `edit` of an asset whose bytes are not UTF-8 |
| `asset_file_not_found` | `promote` names no session file of this conversation; `message` lists how to see them (`list_session_files`) |
| `edit_not_found` / `edit_ambiguous` / `edit_empty` | as for the page, with `"asset"` and `"path"` added |

## `app_read`: `path`, `part: "assets"`, asset diffs

```jsonc
{ "path": "src/main.js" }                     // one asset of the latest version
{ "path": "models/ship.glb", "version": 3 }    // of version 3
{ "part": "assets" }                           // the list
{ "diff_from": 3 }                             // page + manifest diff, and which assets changed
{ "diff_from": 3, "path": "src/main.js" }      // that asset's unified diff
```

Model-facing docs:

- `path`: "One file of the app besides the page, by path: its text, or its type and size when it is not text."

Results:

```jsonc
// text asset
{ "status": "ok", "version": 5, "running": 5, "path": "src/main.js", "media_type": "text/javascript", "size": 812, "content": "…" }
// binary asset
{ "status": "ok", "version": 5, "running": 5, "path": "models/ship.glb", "media_type": "model/gltf-binary", "size": 2418820 }
// list
{ "status": "ok", "version": 5, "running": 5, "assets": [ { "path": "lib/three.module.js", "media_type": "text/javascript", "size": 1290000 }, … ] }
// diff
{ "status": "ok", …, "diff": "…", "assets_changed": { "added": ["src/charts.js"], "removed": [], "changed": ["styles/app.css"] } }
// missing
{ "status": "not_found", "version": 5, "path": "src/nope.js" }
```

- `part: "manifest"` and `part: "all"` omit `manifest.assets`; `all` adds `"assets_count"`.
- `path` and `function` together: `{"status":"invalid"}`.

## `## App state` (volatile context)

One added line when the latest version has assets:

```text
assets: 14 files, 3.2 MiB (app_read part="assets" lists them)
```

## Guide

`describe_tool_function("app_edit")` returns `GUIDE.md`, which gains `## Assets` (research R14). The `## Limits` section states assets have no size or count limit.
