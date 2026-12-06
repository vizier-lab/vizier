# Data Model: App Assets and Staged Edits

One new SQLite table (`app_staged`). Version data stays in the manifest JSON already stored per version (`app_version.manifest`) and the blob store.

## Files of a version

The driver and the frame see a version as files: `index.html` (the page, stored as today in `app_version.page_sha256` → `apps/{id}/pages/{sha256}.html`) plus the entries of `Manifest.assets`.

### AssetRef (in `Manifest.assets: BTreeMap<String, AssetRef>`)

| Field | Type | Rule |
|---|---|---|
| `sha256` | hex string, 64 chars | Hash of the bytes; names the blob `apps/{app_id}/assets/{sha256}` |
| `media_type` | string | From the path's extension (`mime_guess`), `application/octet-stream` otherwise; JS is `text/javascript`, `.wasm` is `application/wasm` |
| `size` | u64 | Bytes |

**Map key (path)**: validated by `clean_path` (research R5): `/`-separated segments, no empty / `.` / `..` segments, no leading or trailing `/`, no `\`, drive prefix, control characters or `< > : " | ? *`, at most 1,024 characters, never `index.html` (that is the page) and never another `.html`/`.htm` or `text/html` path. Case-sensitive.

**Serialization**: `#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]`: a manifest without the field is a version whose only file is `index.html`.

**Text**: a file is text when its media type is `text/*`, `application/json`, `text/javascript`, `application/xml`/`text/xml` or `image/svg+xml` **and** its bytes are UTF-8. Only text files can be written, patched or returned as content.

### File content (blob)

- Key: `apps/{app_id}/assets/{sha256}` (other files) or `apps/{app_id}/pages/{sha256}.html` (the page).
- Written when a change is staged; a write whose key exists is skipped.
- Shared by every version, path and staged change of the app with the same bytes.
- Removed with the app (`delete_prefix(apps/{app_id})`). Never removed otherwise.

## Staged change (`app_staged`, new)

| Column | Type | Meaning |
|---|---|---|
| `app_id` | TEXT PK, FK `app(id)` | One staged change per app |
| `base_version` | INTEGER NOT NULL | The latest version when staging began (0 for a draft) |
| `page_sha256` | TEXT NULL | The staged page; null only for a draft with no page staged yet |
| `manifest` | TEXT NOT NULL | The manifest as it would be saved (JSON): file map, functions, page_callable, schedules, page tools, requires, migrations with the staged ones appended |
| `details` | TEXT NOT NULL | JSON `{name?, icon?, description?}` staged by `app_details` |
| `updated_at` | INTEGER NOT NULL | Epoch ms of the last staging call |

**State transitions**

```text
(none) ──first staging call──► staged(base = latest, copy of latest)
staged ──staging call──────────► staged(row replaced)          refused call: row unchanged
staged ──app_save: Added───────► (none)   version N+1 added and row deleted in one transaction
staged ──app_save: Stale/Invalid/MigrationFailed/Locked──► staged (unchanged)
staged ──app_discard───────────► (none)
staged ──app removed───────────► (none)
staged ──driver switched / restart──► staged (unchanged)
```

**Rules**

- Staging calls for one app run one at a time (per-app async mutex).
- The running app never reads this table; frames serve saved versions only.
- A draft's save needs `page_sha256`.

## Manifest (spec 072, extended)

```text
Manifest
├── manifest_version, name, icon, description, entry
├── migrations, functions, page_callable, schedules, tools, requires …   (unchanged)
└── assets: { path → AssetRef }                                           (new, default empty)
```

`ManifestPatch` keeps its shape; `app_manifest` accepts it without `migrations` (refused there with "use app_migrate"). `validate` checks every asset key with `clean_path`.

## Change (service input)

Unchanged shape. `app_save` builds it from the staged row: `expected_latest = base_version`, `page` = the staged page text, `manifest` = the staged manifest, `details` = the staged details. `Apps::save` adds the version and deletes the staged row in the same storage transaction.

## FrameAsset (serving)

What `FrameSource::open_asset(ticket, path)` returns for the route.

| Field | Type | Meaning |
|---|---|---|
| `blob` | `BlobRef` | The content, opened by `range::blob_response` (streams, ranges) |
| `media_type` | string | The `Content-Type` to send (R6, with `; charset=utf-8` for text) |

`None` when the ticket is not this source's or forged, the version is gone, or the path is not in that **saved** version's files. Expiry is not checked here (research R9).

## Lifecycle

```text
session file ─app_promote─┐
driver text ─app_write/patch─┼─► blob ─► app_staged.manifest.assets[path] (or page_sha256)
app_manifest / app_migrate / app_details ─► app_staged.manifest / details
                              │
app_save ─────────────────────┴─► app_version N+1 (page + manifest), app_staged deleted

run version K  ─► frame /ui-frames/{ticket(K)}/ ─► files of K only
remove app     ─► delete_prefix(apps/{id}), app_staged row gone
```
