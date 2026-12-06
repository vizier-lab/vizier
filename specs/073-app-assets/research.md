# Research: App Assets and Staged Edits

Decisions taken while planning, from reading `crates/vizier-core/src/apps/`, `crates/vizier-core/src/ui_pages/`, `crates/vizier-http/src/ui_frame.rs`, `crates/vizier-http/src/api/v1/{range.rs,agents/ui_pages.rs}`, `app/src-tauri/src/{shell.rs,ipc.rs}`, `app/src-tauri/tauri.conf.json` and `webui/app/{api/transport,kit/runtime.ts,screens/chat/client/SandboxedPage.tsx}`.

## R1. Where a version records its assets

- **Decision**: a new manifest field `assets: BTreeMap<String, AssetRef>` (`AssetRef { sha256, media_type, size }`), `#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]`. The manifest is already stored whole as JSON in `app_version.manifest`, so no table or column changes.
- **The page as `index.html`**: tools and the frame present the page as the file `index.html`, but it keeps its own storage (`app_version.page_sha256`, `apps/{id}/pages/{sha256}.html`), so versions made before this feature need nothing. `Manifest.assets` never holds `index.html`; the file view is `index.html` (the page) plus `assets`.
- **Rationale**: a version is already "page blob + manifest JSON"; putting assets in the manifest makes a rollback restore them for free (FR-002) and keeps export, later, one document. An old manifest reads as "no assets" (SC-005), and nothing needs a migration or a #82 entry.
- **Alternatives**: an `app_version_asset` table (a join per read, a migration, and a second thing rollback must keep in step); a separate JSON column (an `add_column_if_missing`, which is compatibility code for no gain).

## R2. Where the bytes live

- **Decision**: `apps/{app_id}/assets/{sha256}` in the blob store, beside the existing `apps/{app_id}/pages/{sha256}.html`. Content is shared across the app's versions and paths by hash (FR-003), never across apps.
- **Rationale**: the page already works this way; removing an app already runs `delete_prefix(apps/{id})`, which then removes its assets too (FR-005). Versions are never pruned, so a blob is never unreferenced while its app exists, and no collection is needed. Blobs are written when a change is **staged** (written or promoted content), so a discarded staged change or a refused save leaves unreferenced blobs until the app is removed; they are harmless and usually reused by the next attempt.
- **Alternatives**: one global content store across apps (removal would need reference counting); storing per version (no sharing, SC-002 fails).

## R3. The driver's write surface: small staging tools and one save

- **Decision**: `app_edit` is retired (added to `RETIRED_TOOL_NAMES`) and replaced by tools that each stage one kind of change, plus `app_save` and `app_discard`:

  | Tool | Stages |
  |---|---|
  | `app_write(path, content)` | create or replace a text file, `index.html` included |
  | `app_patch(path, edits)` | find/replace edits on one text file (`ui_pages::edits::apply_edits`) |
  | `app_promote(path, file)` | copy a session file of this conversation to a file |
  | `app_remove(path)` | remove a file; `index.html` cannot be removed |
  | `app_manifest(patch)` | the existing keyed `ManifestPatch` **minus** `migrations`: functions, page_callable, schedules, page tools, requires |
  | `app_migrate(sql)` | append one migration |
  | `app_details(name?, icon?, description?)` | the app's name, icon and description |
  | `app_save()` | turn the staged change into one version |
  | `app_discard()` | drop the staged change |

  Each staging tool validates its own change against the staged state at once (path rules, edit matches, the session file exists, `validate` problems that concern only that item) and returns `{"status":"staged","staged":<summary>}` or a refusal. `app_save` runs the checks that span items (`validate` over the whole manifest), applies migrations in the save's transaction, saves the version, verifies it in the open tab, and clears the staged change. A refused or failed save leaves everything staged.
- **Rationale**: the person chose staging (atomic versions, small tools) over a version per call. Small inputs are called more reliably and their refusals name one thing. `app_migrate` stands apart because a migration changes the app's data and a rollback does not undo it. Details stay staged too, so a rename lands with the version that carries it, as today.
- **Alternatives**: one `app_edit` with an `assets` list (rejected: the largest input grows further); a version per call (rejected by the person: noisy history, intermediate versions checked one by one).

## R4. The driver's read surface

- **Decision**: `app_read` reads the **staged** state when a change is staged (what `app_patch` acts on) and the latest version otherwise; `version: N` reads a saved version. It gains `path` (one file: `content` when text, else `path`, `media_type`, `size`; `index.html` is the page) and `part: "files"` (the list). `part: "staged"` returns the staged summary (files added/changed/removed, manifest parts touched, migrations to run, details, the base version). The `manifest` part leaves the file map out. `diff_from` compares against the staged state or `version`, and adds `files_changed`; with `path`, the diff is that file's unified diff.
- **Rationale**: the driver must quote exactly what it will patch, which is the staged text; it must also see what a save will do before it saves.

## R5. Paths

- **Decision**: `apps::assets::clean_path` accepts `/`-separated segments; refuses an empty path, a leading or trailing `/`, `\`, empty, `.` or `..` segments, a drive prefix (`C:`), control characters and `< > : " | ? *`; at most 1,024 characters (a sanity bound on a name, not a quota). Comparison is case-sensitive. `index.html` is the page; any other path ending in `.html` or `.htm`, or whose media type is `text/html`, is refused (FR-017).
- **Rationale**: the path becomes a URL path under the frame and a key in a map; refusing rather than rewriting means what the driver wrote is what the page imports. Refusing other HTML keeps the one page the only document (multi-page is out of scope) and closes "an asset that is a second, unsandboxed-looking document".

## R6. Types and text

- **Decision**: the media type comes from the path's extension through `mime_guess` (already a dependency, used by `apps/files.rs`), `application/octet-stream` otherwise (FR-018); JavaScript (`.js`, `.mjs`) is served as `text/javascript`, `.wasm` as `application/wasm`, text types with `; charset=utf-8`. An asset is **text** when its type is `text/*`, JSON, JavaScript, XML or SVG and its bytes are UTF-8; only text assets can be written, edited or read as content.
- **Rationale**: browsers refuse module scripts and streaming WebAssembly with the wrong type, and `nosniff` makes the type authoritative. Trusting the extension, not a session file's recorded type, keeps one rule for written and promoted assets.

## R7. Promoting a large file

- **Decision**: promotion happens when it is **staged** (so a later deleted session file does not break the save): it resolves the session file like `keep`, hashes it by streaming it once (`BlobRef::open`), then streams it again into `apps/{id}/assets/{sha256}` with `put_stream`, skipping the write when that key exists. Nothing passes through the model.
- **Rationale**: no size limit (FR-006) means files may be hundreds of MiB; two local streaming reads cost less than holding the file in memory. The key must be the hash, so the hash comes first.
- **Alternatives**: `file_manager().get` into memory, as `keep` does (fine for uploads, not for a 300 MiB model); writing under a temporary key and renaming (the blob trait has no rename).

## R8. Serving assets: one route, a trait default

- **Decision**: `FrameSource` gains `async fn open_asset(&self, ticket, path) -> Result<Option<FrameAsset>>` with a default of `None`; `Apps` implements it, `UiPages` keeps the default (FR-032). `vizier-http` adds `GET /ui-frames/{ticket}/{*path}`, public like `/ui-frames/{ticket}` (the ticket is the proof), answered through the existing `range::blob_response` (Range, 206/416, streaming). App frame tickets point at `/ui-frames/{ticket}/`, with the trailing slash, so `./main.js` resolves to `/ui-frames/{ticket}/main.js`; the bare form keeps working for reply pages.
- **Rationale**: the frame route already asks each source for its own tickets with no branch on kind (Principle II); the asset route does the same. Range and streaming are already solved for session files and artifacts.
- **Response headers**: `Content-Type` (R6), `X-Content-Type-Options: nosniff`, `Access-Control-Allow-Origin: *` (a sandboxed frame's origin is opaque, so module scripts, `fetch`, workers and fonts from its own URL are cross-origin requests), `Cross-Origin-Resource-Policy: cross-origin`, `Cache-Control: private, max-age=31536000, immutable` (a version's asset never changes under one ticket), `Referrer-Policy: no-referrer`.

## R9. How long an asset address works

- **Decision**: the document route keeps checking the ticket's expiry (ten minutes, `TICKET_TTL_MS`); the asset route checks the ticket's signature, app and version but **not** its expiry. The ticket key is per process, so asset addresses work for the life of the engine (FR-027, SC-007).
- **Rationale**: a lazily loaded level or module must load hours after the frame opened. An old asset address can only read that version's assets, which are code and media, never the app's data, state or functions; the document (which carries the page's state in its boot) still needs a fresh ticket.
- **After an engine restart** the key changes and old asset addresses stop working. The app screen already loads the frame from a fresh ticket when it mounts; it must also do so when the runtime restarts or the transport reconnects (check in implementation, add if missing).
- **Alternatives**: a second, long-lived asset token embedded with `<base href>` (needs `base-uri` opened and a second token type for the same proof); a long TTL on every ticket (weakens the document route for no gain).

## R10. The desktop scheme `vizier-app`

- **Decision**: `app/src-tauri/src/shell.rs` registers `vizier-app` beside `vizier-asset`. Its handler serves only `GET /{ticket}/` and `GET /{ticket}/{path}`, dispatching them in-process to `/api/v1/ui-frames/{ticket}/…` with the `Range` header and an `X-Vizier-Frame-Base` header naming the frame's public prefix (`<scheme origin>/{ticket}/`), and refuses every other path. `tauri.conf.json` adds `vizier-app: http://vizier-app.localhost` to `frame-src`. The transport gains `appFrameUrl(path)`: Tauri builds `convertFileSrc('', 'vizier-app')` + the path after `/ui-frames`; HTTP returns `API_BASE + path` as `frameUrl` does. The app screen uses it; reply pages keep `frameUrl` on `vizier-asset`.
- **Rationale**: the frame's origin then serves nothing but app frames (FR-028): no `/api/v1` route is reachable there at all, whatever the frame's policy says. Tauri hides the platform form (`http://vizier-app.localhost/…` on Windows, `vizier-app://localhost/…` on macOS and Linux), as it does for `vizier-asset`. The ticket sits in the path because Windows custom schemes have a fixed host.
- **Alternatives**: keep app frames on `vizier-asset` (that origin forwards every `GET /api/v1/*`; only the policy would stand between a library and the API).

## R11. The app frame's policy

- **Decision**: app frames get their own policy, built per response with the frame's public prefix `P`: the `X-Vizier-Frame-Base` header when the desktop scheme sent one, otherwise `{scheme}://{Host}/api/v1/ui-frames/{ticket}/` from the request (web access is reached directly, not through a proxy). A client that sends its own header only changes the policy of the response it receives:
  `default-src 'none'; script-src 'unsafe-inline' 'wasm-unsafe-eval' blob: P; style-src 'unsafe-inline' P; img-src data: blob: https: P; media-src data: blob: https: P; font-src data: P; connect-src P; worker-src blob: P; frame-src 'none'; form-action 'none'; base-uri 'none'; sandbox allow-scripts`.
  Reply pages keep `FRAME_CSP` unchanged.
- **Rationale**: a path-scoped source lets the page reach its own version's assets and nothing else, over web access too, where the frame shares its origin with the WebUI and the API (FR-030). `'wasm-unsafe-eval'` is what WebAssembly needs; nothing allows `eval` itself. Opaque origin, no cookies, no storage, no forms and no nested frames stay as they are.
- **Spike result (2026-12-05, Chromium: headless Edge, the engine of WebView2)**: with the policy above on a document served from `/x/t1/` (its own `sandbox allow-scripts`, so an opaque origin), a module and its relative import, `fetch`, `WebAssembly.instantiateStreaming`, and a `@font-face` font all loaded from the prefix; a script at `/x/other/a.js` and a `fetch` of `/api/x` were blocked and reported as `securitypolicyviolation`. **The path-scoped source works; no `'self'` fallback is needed in Chromium.** WKWebView (macOS) and WebKitGTK (Linux) were not available and must be checked on those machines before release (quickstart §0); the `'self'` fallback on the `vizier-app` scheme stays the plan if either fails.
- **Workers**: `new Worker('./w.js')` is refused by the browser itself in an opaque origin ("cannot be accessed from origin 'null'"), whatever the policy. The kit therefore wraps `Worker` in app frames: a URL under the frame's prefix becomes a blob worker whose body is `importScripts("<absolute url>")`; verified working in the same run. Module workers (`{type: 'module'}`) from a blob failed before running any code and stay unsupported: the guide says to build workers as classic scripts or use `vizier.worker`. The built-in browser pane cannot run this check: it blocks every request from an opaque origin (`ERR_BLOCKED_BY_CLIENT`).

## R12. Reporting asset failures to the driver

- **Decision**: the kit runtime (`webui/app/kit/runtime.ts`) adds a capture-phase `error` listener that reports a failed load of a `<script>`, `<link>`, `<img>`, `<audio>`, `<video>` or `<source>` as a problem `{kind: 'load', message: 'Could not load <path>', source: 'page'}`. Failed dynamic imports and fetches already surface as rejections or errors; policy blocks as `securitypolicyviolation`.
- **Rationale**: resource load errors do not bubble to `window`, so the current listener misses a mistyped `<script src>`; verification in the open tab must name it (User Story 2, scenario 5; the "missing file" edge case).

## R13. What the driver sees each turn

- **Decision**: `## App state` gains `files: N, X MiB` and, when a change is staged, `staged on vN: <summary>` (counts of files added/changed/removed, manifest parts, migrations, details) with the reminder that nothing is saved until `app_save`. The stable app prompt section (`agents/agent/system_prompt/app.rs`) names the new tools instead of `app_edit`; the draft line says to stage `index.html` and save.
- **Rationale**: the list can be hundreds of paths; `app_read(part="files")` returns it on demand. The staged reminder is how work left from an earlier turn or conversation is found (spec edge case).

## R14. Guide

- **Decision**: `crates/vizier-core/assets/app-kit/GUIDE.md` is rewritten around the new tools: `## Changing it` becomes staging and saving (stage in order, read before patching, `app_read(part="staged")` before `app_save`, what a stale save means); a new `## Files` section on the page as `index.html` and other files: when to split (anything past one screen of script or style), the file tools with a worked example, relative imports and an import map for bare names, vendoring a library by saving it with `http_client` (`save_as_session_file`) and promoting it, a no-build React pattern (`htm`), building with the shell and promoting each output file, and reading one asset before editing it. The `Limits` section says assets have none. `scripts/ui-kit-reference.test.mjs` keeps checking the guide's ability list.

## R15. Things this feature does not need

- **No feature flag**: assets exist only where apps do (`subapp` plus `RuntimeOptions.apps`); the `Manifest` type is compiled in every build, so its new field changes no shape across flags.
- **No fencing**: apps are desktop only, single node (spec 072).
- **No new dependency**: `mime_guess`, `sha2`, the blob store's streaming and `range::blob_response` already exist.
- **No UI design**: no screen, component or visual change (constitution: design first applies to UI changes). The app screen's frame URL changes, not its look.
- **No new time type**: the staged row's `updated_at` is epoch milliseconds like every other app column.

## R16. Where the staged change lives

- **Decision**: a new SQLite table `app_staged`, created with the other app tables (`CREATE TABLE IF NOT EXISTS` in `storage/sqlite/app.rs`; apps refuse PostgreSQL, so no PostgreSQL migration):

  `app_id TEXT PRIMARY KEY REFERENCES app(id)`, `base_version INTEGER NOT NULL`, `page_sha256 TEXT` (null until a draft's page is staged), `manifest TEXT NOT NULL` (the manifest as it would be saved: file map, functions, schedules, page tools, requires, migrations with the staged ones appended), `details TEXT NOT NULL` (the name, icon and description the driver staged, each optional), `updated_at INTEGER NOT NULL`.

  The first staging call of a change copies the latest version into the row; each later call replaces the row. `AppStorage` gains `get_staged`, `put_staged`, `clear_staged`; `Apps::remove` and removing the app row clear it. Staging calls for one app run one at a time (a per-app async mutex, like `file_writes`), so two parallel tool calls in a turn cannot lose each other's change.
- **Rationale**: the spec keeps staged work across turns, restarts and driver switches (FR-010, SC-009): an in-memory map would lose it at restart. One row per app is the whole state; nothing expires and nothing cleans up on its own (the person's "keep the first version simple"). Not a migration of existing data, so no #82 entry.
- **Alternatives**: in-memory staging (lost at restart, rejected by FR-010); staging per conversation (two conversations of one driver would build divergent changes on the same base).

## R17. Saving a staged change

- **Decision**: `Apps::save` keeps its shape: `app_save` builds the `Change` from the staged row (page from `page_sha256`, the manifest, the details) with `expected_latest = base_version`, so a moved latest version is `Saved::Stale` as today (FR-012). Migrations are the staged manifest's, applied in the save's open transaction. On `Saved::Added` the staged row is cleared in the same storage call that adds the version (`add_app_version` gains "and clear the staged row"), so a crash cannot leave a saved change still staged. Verification and the result are as `app_edit`'s today, plus `files: {added, changed, removed}`.
- **Rationale**: the save path, its transaction and its outcomes are already tested; staging only changes where the `Change` comes from.

## R18. Who may stage

- **Decision**: the staging tools, `app_save` and `app_discard` are offered only in the app's chat to its driver, never to functions, schedules or the page. The existing `app_edit_in_function` check in `manifest.rs` becomes one check over every changing tool name (`APP_CHANGE_TOOLS`); `apps/source.rs` keeps them out of a function's reach as it does `app_edit` now. A locked app offers none of the changing tools except `app_discard` (FR-019), as it offers no `app_edit` today.
- **Rationale**: same boundary as spec 072, applied to more names.

## R19. Retiring `app_edit`

- **Decision**: `app_edit` goes into `RETIRED_TOOL_NAMES`. Its guide hook (`describe_tool_function("app_edit")` → `GUIDE.md`) moves to `app_save`, and the system prompt tells the driver to read it before the first change. Each new tool is added to the `every_tool_is_in_its_category` table under `ToolCategory::Apps`; none is in `DREAM_TOOL_NAMES`.
- **Rationale**: the tool-adding rules in `CLAUDE.md`; old transcripts that call `app_edit` get the standard retired-tool answer.
