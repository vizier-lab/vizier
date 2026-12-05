# Contract: driver tools

The app's chat (category `apps`) loses `app_edit` (retired) and gains small staging tools, `app_save` and `app_discard`. `app_read` is extended. Every refusal is a `status` result, never an error, as in spec 072. Only the driver in the app's chat has these tools; functions, schedules and the page never do. A locked app offers none of the changing tools except `app_discard`.

## Staging tools

Each validates its own change against the **staged state** (the latest version when nothing is staged yet, which then becomes the staged change's base) and answers:

```jsonc
{ "status": "staged", "base_version": 4, "staged": { "files": {"added": ["src/charts.js"], "changed": ["index.html"], "removed": []}, "manifest": ["functions"], "migrations": 1, "details": [] } }
```

or a refusal `{"status": "invalid" | "locked", "problems": [...]}` that leaves the staged change as it was.

### `app_write`

```jsonc
{ "path": "src/charts.js", "content": "export function draw() { … }" }
```

- `path`: "The file's path in the app, relative, e.g. `src/main.js`; `index.html` is the page. The page loads other files by this path."
- `content`: "The whole text of the file."

Refused: `file_path_invalid`, `file_html` (HTML other than `index.html`), `file_not_text` (the path's type is binary).

### `app_patch`

```jsonc
{ "path": "styles/app.css", "edits": [{ "find": "#333", "replace": "#0a6" }] }
```

- `edits`: "Exact find/replace pairs applied in order; each `find` must occur exactly once where it is applied. Read the file with app_read(path=…) first."

Refused: `file_not_found`, `file_not_text`, `edit_not_found`, `edit_ambiguous`, `edit_empty`, `edit_count` (each with `"path"`).

### `app_promote`

```jsonc
{ "path": "lib/three.module.js", "file": "three.module.js" }
```

- `file`: "A session file of this conversation, by id or name (list_session_files lists them). Its bytes are copied now; the session file is unchanged."

Refused: `file_path_invalid`, `file_html`, `session_file_not_found`. `index.html` may be promoted from an HTML session file (a built page).

### `app_remove`

```jsonc
{ "path": "old/legacy.js" }
```

Refused: `file_not_found`, `page_required` (`index.html`).

### `app_manifest`

```jsonc
{ "functions": { "set": [ … ], "remove": ["old_fn"] }, "page_callable": { "add": ["monthly_totals"] }, "schedules": { … }, "tools": { … }, "requires": { … } }
```

The existing `ManifestPatch` shape without `migrations`. Problems that concern one item (a function's script, a schedule's cron) are returned here; problems across items wait for `app_save`.

### `app_migrate`

```jsonc
{ "sql": "CREATE TABLE spend (month TEXT PRIMARY KEY, total REAL NOT NULL)" }
```

- `sql`: "One migration, appended after the app's existing ones and run once when you save. Applied migrations never change."

Refused: the statement checks the manifest runs for migrations today.

### `app_details`

```jsonc
{ "name": "Budget", "icon": "wallet", "description": "Monthly spending" }
```

Each field optional; at least one.

## `app_save`

```jsonc
{}
```

- Description: "Save everything staged as one new version of the app, run staged migrations, and check it in the open app. Read app_read(part=\"staged\") first if unsure what will be saved."
- `describe_tool_function("app_save")` returns `GUIDE.md` (the guide moved here from `app_edit`).

Results:

| Status | Meaning | Staged change |
|---|---|---|
| `saved` | `{"version":N,"verification":…,"migrations_applied":[…],"files":{added,changed,removed}}` (+ `hint` when verification found problems) | cleared |
| `nothing_staged` | nothing to save | — |
| `invalid` | cross-item problems from `validate`, or a draft with no `index.html` (`page_required`) | kept |
| `stale_base` | `{"base_version":4,"latest":5}`: the latest moved; `app_discard` and stage again | kept |
| `migration_failed` | the reason; database unchanged | kept |
| `locked` | the app is locked | kept |

## `app_discard`

```jsonc
{}
```

`{"status":"discarded","staged":<summary of what was dropped>}` or `{"status":"nothing_staged"}`.

## `app_read` (extended)

```jsonc
{ "path": "src/main.js" }                     // one file of the staged state (or the latest version)
{ "path": "models/ship.glb", "version": 3 }    // of saved version 3
{ "part": "files" }                            // the list
{ "part": "staged" }                           // what app_save would do
{ "diff_from": 3 }                             // staged (or latest) vs 3: page + manifest diff, files_changed
{ "diff_from": 3, "path": "src/main.js" }      // that file's unified diff
```

- `path`: "One file of the app, by path (`index.html` is the page): its text, or its type and size when it is not text."
- `version`: "A saved version to read; by default the staged change, or the latest version when nothing is staged."

Results add `"staged": true|false` (whether the read came from the staged change), and:

```jsonc
{ "status": "ok", "version": 5, "staged": true, "path": "src/main.js", "media_type": "text/javascript", "size": 812, "content": "…" }
{ "status": "ok", "version": 5, "staged": false, "path": "models/ship.glb", "media_type": "model/gltf-binary", "size": 2418820 }
{ "status": "ok", …, "files": [ { "path": "index.html", "media_type": "text/html", "size": 3100 }, … ] }
{ "status": "ok", …, "base_version": 4, "staged": { … summary … } }
{ "status": "not_found", "path": "src/nope.js" }
```

`part: "page"` stays (same as `path: "index.html"`). `part: "manifest"` and `"all"` omit the file map; `"all"` adds `"files_count"`.

## `## App state` (volatile context)

```text
files: 14, 3.2 MiB (app_read part="files" lists them)
staged on v4: 2 files added, 1 changed; functions; 1 migration. Nothing is saved until app_save.
```

The second line appears only while a change is staged.

## Retired

`app_edit` → `RETIRED_TOOL_NAMES`, with the note "split into app_write, app_patch, app_promote, app_remove, app_manifest, app_migrate, app_details and app_save".
