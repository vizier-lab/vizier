# Research: App Assets

Decisions taken while planning, from reading `crates/vizier-core/src/apps/`, `crates/vizier-core/src/ui_pages/`, `crates/vizier-http/src/ui_frame.rs`, `crates/vizier-http/src/api/v1/{range.rs,agents/ui_pages.rs}`, `app/src-tauri/src/{shell.rs,ipc.rs}`, `app/src-tauri/tauri.conf.json` and `webui/app/{api/transport,kit/runtime.ts,screens/chat/client/SandboxedPage.tsx}`.

## R1. Where a version records its assets

- **Decision**: a new manifest field `assets: BTreeMap<String, AssetRef>` (`AssetRef { sha256, media_type, size }`), `#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]`. The manifest is already stored whole as JSON in `app_version.manifest`, so no table or column changes.
- **Rationale**: a version is already "page blob + manifest JSON"; putting assets in the manifest makes a rollback restore them for free (FR-002) and keeps export, later, one document. An old manifest reads as "no assets" (SC-004), and nothing needs a migration or a #82 entry.
- **Alternatives**: an `app_version_asset` table (a join per read, a migration, and a second thing rollback must keep in step); a separate JSON column (an `add_column_if_missing`, which is compatibility code for no gain).

## R2. Where the bytes live

- **Decision**: `apps/{app_id}/assets/{sha256}` in the blob store, beside the existing `apps/{app_id}/pages/{sha256}.html`. Content is shared across the app's versions and paths by hash (FR-003), never across apps.
- **Rationale**: the page already works this way; removing an app already runs `delete_prefix(apps/{id})`, which then removes its assets too (FR-005). Versions are never pruned, so a blob is never unreferenced while its app exists, and no collection is needed. A blob written for an edit that is then refused (stale base, failed migration) stays until the app is removed; it is harmless and usually reused by the retry.
- **Alternatives**: one global content store across apps (removal would need reference counting); storing per version (no sharing, SC-002 fails).

## R3. The driver's write surface

- **Decision**: `AppEditInput` gains `assets: Option<Vec<AssetOp>>`, a tagged list applied in order to the latest version's asset map:
  - `{"op":"write","path","content"}`: a text asset, created or replaced;
  - `{"op":"edit","path","edits":[{find,replace}]}`: the page's find/replace edits (`ui_pages::edits::apply_edits`) on a text asset;
  - `{"op":"promote","path","file"}`: a session file of this conversation (id or name, as `app_files keep` resolves it);
  - `{"op":"remove","path"}`.
  The page becomes optional whenever `assets` changes something; `no_change` counts assets.
- **Rationale**: one call is one version (FR-007), so a page change and the modules it imports land together or not at all; `edits` reuse the problems the driver already knows (`edit_not_found`, `edit_ambiguous`). Problems from the page, the manifest and every asset operation are gathered together, as today, so one fix answers them all.
- **Alternatives**: asset operations inside `ManifestPatch` (the patch is pure keyed metadata, applied by `Manifest::patched` with no access to blobs or the session); a separate `app_assets` write tool (two tools, and a change across page and assets could half-land).

## R4. The driver's read surface

- **Decision**: `AppReadInput` gains `path: Option<String>` (one asset: `content` when it is text, otherwise `path`, `media_type`, `size`) and `ReadPart::Assets` (the list: path, media type, size). The `manifest` part leaves `assets` out. `diff_from` adds `assets_changed: {added, removed, changed}`; with `path`, the diff is that asset's unified diff.
- **Rationale**: FR-010 and SC-002: the driver reads exactly one file. The asset list can be long (a build output), so the manifest read and the `## App state` section carry only counts.

## R5. Paths

- **Decision**: `apps::assets::clean_path` accepts `/`-separated segments; refuses an empty path, a leading or trailing `/`, `\`, empty, `.` or `..` segments, a drive prefix (`C:`), control characters and `< > : " | ? *`; at most 1,024 characters (a sanity bound on a name, not a quota). Comparison is case-sensitive. A path ending in `.html` or `.htm`, or whose media type is `text/html`, is refused (FR-011).
- **Rationale**: the path becomes a URL path under the frame and a key in a map; refusing rather than rewriting means what the driver wrote is what the page imports. Refusing HTML keeps the one page the only document (multi-page is out of scope) and closes "an asset that is a second, unsandboxed-looking document".

## R6. Types and text

- **Decision**: the media type comes from the path's extension through `mime_guess` (already a dependency, used by `apps/files.rs`), `application/octet-stream` otherwise (FR-012); JavaScript (`.js`, `.mjs`) is served as `text/javascript`, `.wasm` as `application/wasm`, text types with `; charset=utf-8`. An asset is **text** when its type is `text/*`, JSON, JavaScript, XML or SVG and its bytes are UTF-8; only text assets can be written, edited or read as content.
- **Rationale**: browsers refuse module scripts and streaming WebAssembly with the wrong type, and `nosniff` makes the type authoritative. Trusting the extension, not a session file's recorded type, keeps one rule for written and promoted assets.

## R7. Promoting a large file

- **Decision**: promotion resolves the session file like `keep`, hashes it by streaming it once (`BlobRef::open`), then streams it again into `apps/{id}/assets/{sha256}` with `put_stream`, skipping the write when that key exists. Nothing passes through the model.
- **Rationale**: no size limit (FR-006) means files may be hundreds of MiB; two local streaming reads cost less than holding the file in memory. The key must be the hash, so the hash comes first.
- **Alternatives**: `file_manager().get` into memory, as `keep` does (fine for uploads, not for a 300 MiB model); writing under a temporary key and renaming (the blob trait has no rename).

## R8. Serving assets: one route, a trait default

- **Decision**: `FrameSource` gains `async fn open_asset(&self, ticket, path) -> Result<Option<FrameAsset>>` with a default of `None`; `Apps` implements it, `UiPages` keeps the default (FR-024). `vizier-http` adds `GET /ui-frames/{ticket}/{*path}`, public like `/ui-frames/{ticket}` (the ticket is the proof), answered through the existing `range::blob_response` (Range, 206/416, streaming). App frame tickets point at `/ui-frames/{ticket}/`, with the trailing slash, so `./main.js` resolves to `/ui-frames/{ticket}/main.js`; the bare form keeps working for reply pages.
- **Rationale**: the frame route already asks each source for its own tickets with no branch on kind (Principle II); the asset route does the same. Range and streaming are already solved for session files and artifacts.
- **Response headers**: `Content-Type` (R6), `X-Content-Type-Options: nosniff`, `Access-Control-Allow-Origin: *` (a sandboxed frame's origin is opaque, so module scripts, `fetch`, workers and fonts from its own URL are cross-origin requests), `Cross-Origin-Resource-Policy: cross-origin`, `Cache-Control: private, max-age=31536000, immutable` (a version's asset never changes under one ticket), `Referrer-Policy: no-referrer`.

## R9. How long an asset address works

- **Decision**: the document route keeps checking the ticket's expiry (ten minutes, `TICKET_TTL_MS`); the asset route checks the ticket's signature, app and version but **not** its expiry. The ticket key is per process, so asset addresses work for the life of the engine (FR-019, SC-006).
- **Rationale**: a lazily loaded level or module must load hours after the frame opened. An old asset address can only read that version's assets, which are code and media, never the app's data, state or functions; the document (which carries the page's state in its boot) still needs a fresh ticket.
- **After an engine restart** the key changes and old asset addresses stop working. The app screen already loads the frame from a fresh ticket when it mounts; it must also do so when the runtime restarts or the transport reconnects (check in implementation, add if missing).
- **Alternatives**: a second, long-lived asset token embedded with `<base href>` (needs `base-uri` opened and a second token type for the same proof); a long TTL on every ticket (weakens the document route for no gain).

## R10. The desktop scheme `vizier-app`

- **Decision**: `app/src-tauri/src/shell.rs` registers `vizier-app` beside `vizier-asset`. Its handler serves only `GET /{ticket}/` and `GET /{ticket}/{path}`, dispatching them in-process to `/api/v1/ui-frames/{ticket}/…` with the `Range` header and an `X-Vizier-Frame-Base` header naming the frame's public prefix (`<scheme origin>/{ticket}/`), and refuses every other path. `tauri.conf.json` adds `vizier-app: http://vizier-app.localhost` to `frame-src`. The transport gains `appFrameUrl(path)`: Tauri builds `convertFileSrc('', 'vizier-app')` + the path after `/ui-frames`; HTTP returns `API_BASE + path` as `frameUrl` does. The app screen uses it; reply pages keep `frameUrl` on `vizier-asset`.
- **Rationale**: the frame's origin then serves nothing but app frames (FR-020): no `/api/v1` route is reachable there at all, whatever the frame's policy says. Tauri hides the platform form (`http://vizier-app.localhost/…` on Windows, `vizier-app://localhost/…` on macOS and Linux), as it does for `vizier-asset`. The ticket sits in the path because Windows custom schemes have a fixed host.
- **Alternatives**: keep app frames on `vizier-asset` (that origin forwards every `GET /api/v1/*`; only the policy would stand between a library and the API).

## R11. The app frame's policy

- **Decision**: app frames get their own policy, built per response with the frame's public prefix `P`: the `X-Vizier-Frame-Base` header when the desktop scheme sent one, otherwise `{scheme}://{Host}/api/v1/ui-frames/{ticket}/` from the request (web access is reached directly, not through a proxy). A client that sends its own header only changes the policy of the response it receives:
  `default-src 'none'; script-src 'unsafe-inline' 'wasm-unsafe-eval' blob: P; style-src 'unsafe-inline' P; img-src data: blob: https: P; media-src data: blob: https: P; font-src data: P; connect-src P; worker-src blob: P; frame-src 'none'; form-action 'none'; base-uri 'none'; sandbox allow-scripts`.
  Reply pages keep `FRAME_CSP` unchanged.
- **Rationale**: a path-scoped source lets the page reach its own version's assets and nothing else, over web access too, where the frame shares its origin with the WebUI and the API (FR-022). `'wasm-unsafe-eval'` is what WebAssembly needs; nothing allows `eval` itself. Opaque origin, no cookies, no storage, no forms and no nested frames stay as they are.
- **Spike before building on it**: confirm in WebView2 (Windows), WKWebView (macOS), WebKitGTK (Linux) and Chrome that (a) a path-scoped source matches subresources of a sandboxed opaque-origin document served from that path, (b) module imports, `fetch`, workers, fonts and `instantiateStreaming` succeed with R8's headers, (c) a request outside the prefix is blocked and reported as `securitypolicyviolation`. **Fallback** if (a) fails in a webview: on the `vizier-app` scheme use `'self'` (safe there by R10); over web access keep the path source, which Chrome supports.

## R12. Reporting asset failures to the driver

- **Decision**: the kit runtime (`webui/app/kit/runtime.ts`) adds a capture-phase `error` listener that reports a failed load of a `<script>`, `<link>`, `<img>`, `<audio>`, `<video>` or `<source>` as a problem `{kind: 'load', message: 'Could not load <path>', source: 'page'}`. Failed dynamic imports and fetches already surface as rejections or errors; policy blocks as `securitypolicyviolation`.
- **Rationale**: resource load errors do not bubble to `window`, so the current listener misses a mistyped `<script src>`; verification in the open tab must name it (User Story 1, scenario 6; the "missing asset" edge case).

## R13. What the driver sees each turn

- **Decision**: `## App state` gains one line, `assets: N files, X MiB`, and nothing per file. The stable app prompt section and `GUIDE.md` gain the asset operations.
- **Rationale**: the list can be hundreds of paths; `app_read(part="assets")` returns it on demand.

## R14. Guide

- **Decision**: a new `## Assets` section in `crates/vizier-core/assets/app-kit/GUIDE.md`: when to split (anything past one screen of script or style), the four operations with a worked example, relative imports and an import map for bare names, vendoring a library by saving it with `http_client` (`save_as_session_file`) and promoting it, a no-build React pattern (`htm`), building with the shell and promoting each output file, and reading one asset before editing it. The `Limits` section says assets have none. `scripts/ui-kit-reference.test.mjs` keeps checking the guide's ability list.

## R15. Things this feature does not need

- **No feature flag**: assets exist only where apps do (`subapp` plus `RuntimeOptions.apps`); the `Manifest` type is compiled in every build, so its new field changes no shape across flags.
- **No fencing**: apps are desktop only, single node (spec 072).
- **No new dependency**: `mime_guess`, `sha2`, the blob store's streaming and `range::blob_response` already exist.
- **No UI design**: no screen, component or visual change (constitution: design first applies to UI changes). The app screen's frame URL changes, not its look.
- **No time handling**: no new timestamps.
