# Data Model: App Assets

No table or column changes. Everything below lives in the manifest JSON already stored per version (`app_version.manifest`) and in the blob store.

## AssetRef (in `Manifest.assets`)

One asset of a version, keyed by its path in `Manifest.assets: BTreeMap<String, AssetRef>`.

| Field | Type | Rule |
|---|---|---|
| `sha256` | hex string, 64 chars | Hash of the bytes; names the blob `apps/{app_id}/assets/{sha256}` |
| `media_type` | string | From the path's extension (`mime_guess`), `application/octet-stream` otherwise; JS is `text/javascript`, `.wasm` is `application/wasm` |
| `size` | u64 | Bytes |

**Map key (path)**: validated by `clean_path` (research R5): `/`-separated segments, no empty / `.` / `..` segments, no leading or trailing `/`, no `\`, drive prefix, control characters or `< > : " | ? *`, at most 1,024 characters, not `.html`/`.htm` and not `text/html`. Case-sensitive; unique by construction of the map.

**Serialization**: `#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]`: a manifest without the field is a version with no assets; a version with none writes nothing new.

**Text**: an asset is text when its media type is `text/*`, `application/json`, `text/javascript`, `application/xml`/`text/xml` or `image/svg+xml` **and** its bytes are UTF-8. Only text assets can be written, edited or returned as content.

## Asset content (blob)

- Key: `apps/{app_id}/assets/{sha256}`, beside `apps/{app_id}/pages/{sha256}.html`.
- Written once per distinct content per app; a write whose key exists is skipped.
- Shared by every version and path of the app with the same bytes.
- Removed with the app (`delete_prefix(apps/{app_id})`, already in `Apps::remove`). Never removed otherwise: versions are not pruned.

## AssetOp (in `AppEditInput.assets`)

Applied in order to a working copy of the latest version's `assets` map.

| `op` | Fields | Effect | Refused when |
|---|---|---|---|
| `write` | `path`, `content` (string) | Creates or replaces a text asset with `content` | bad path; the path's type is not text; HTML |
| `edit` | `path`, `edits` (`[{find, replace}]`, 1..`MAX_EDITS`) | Applies the page's find/replace edits to the asset's text | no such asset; not text; an edit matches nothing or more than once |
| `promote` | `path`, `file` (session file id or name in this conversation) | Copies the session file's bytes to the asset | bad path; HTML; no such session file |
| `remove` | `path` | Drops the path from the map | no such asset |

**Edit-wide rules**

- Two operations naming the same path in one edit: refused (`asset_path_repeated`).
- Any refusal: no blob of that edit is referenced and no version is saved; all problems are returned together with the page's and the manifest's.
- Blobs are written after every operation validated and before the version row is saved; a save that then fails (stale base, migration) leaves unreferenced blobs, removed with the app.
- A locked app refuses the whole edit (`status: locked`), as today.

## Manifest (spec 072, extended)

```text
Manifest
├── manifest_version, name, icon, description, entry
├── migrations, functions, page_callable, schedules, tools, requires …   (unchanged)
└── assets: { path → AssetRef }                                           (new, default empty)
```

`ManifestPatch` does not change: assets are changed by `AssetOp`, which needs the blob store and the session, not by keyed manifest operations. `validate` checks every key with `clean_path` (defence against a hand-made manifest).

## Change (service input, extended)

`Change` gains nothing new for the version row: the resolved `assets` map travels inside `Change.manifest`. The blobs are written by the tool before `Apps::save`, so `save` stays one transaction over rows and migrations as today.

## FrameAsset (serving)

What `FrameSource::open_asset(ticket, path)` returns for the route.

| Field | Type | Meaning |
|---|---|---|
| `blob` | `BlobRef` | The content, opened by `range::blob_response` (streams, ranges) |
| `media_type` | string | The `Content-Type` to send (R6, with `; charset=utf-8` for text) |

`None` when the ticket is not this source's or forged, the version is gone, or the path is not in that version's map. Expiry is **not** checked here (research R9).

## Lifecycle

```text
session file ──promote──┐
driver text ──write/edit─┼─► blob apps/{id}/assets/{sha} ─► manifest.assets[path] of version N+1
                         │
version N's map ─────────┘   (copied, then ops applied in order; unchanged paths keep their sha)

run version K  ─► frame /ui-frames/{ticket(K)}/ ─► assets of K only
remove app     ─► delete_prefix(apps/{id})  (pages, assets, files)
```
