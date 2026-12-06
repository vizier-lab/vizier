---

description: "Task list for 073 App Assets and Staged Edits"
---

# Tasks: App Assets and Staged Edits

**Input**: Design documents from `specs/073-app-assets/`

**Prerequisites**: plan.md, spec.md, research.md (R1–R19), data-model.md, contracts/app-tools.md, contracts/frame-assets.md, quickstart.md

**Tests**: Included. The constitution requires dummyplug end-to-end checks for agent-observable changes, and quickstart.md marks the automated steps (T). Unit tests sit beside the code they cover (`*_tests.rs` or `#[cfg(test)]`), as `apps/` does today.

**Organization**: Tasks are grouped by user story so each story can be built and checked on its own.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: the user story from spec.md (US1–US6)

## Path conventions

- Engine: `crates/vizier-core/src/…`, its tests in `crates/vizier-core/tests/…`
- HTTP: `crates/vizier-http/src/…`, `crates/vizier-http/tests/…`
- Desktop shell: `app/src-tauri/…` (its own Cargo workspace)
- WebUI: `webui/app/…`

---

## Phase 1: Setup

**Purpose**: branches, the policy spike, fixtures

- [X] T001 Create the `073-app-assets` branch in the submodules with `just checkout 073-app-assets` (workspace branch exists; constitution: matching submodule branches)
- [X] T002 Spike research R11: a throwaway sandboxed page served from a path prefix with the app policy of contracts/frame-assets.md; check in WebView2, WKWebView, WebKitGTK and Chrome that a module, a font, `fetch`, a worker and `WebAssembly.instantiateStreaming` load from the prefix and that `/x/other/a.js` and `/api/v1/utils/capabilities` are blocked; record the result (path source everywhere, or the `'self'` fallback on the scheme) in specs/073-app-assets/research.md R11 and delete the spike code
- [X] T003 [P] Add test fixtures `lib.js`, `dot.png` (1×1), `data.bin` (16 bytes), `tone.wav` (1 s), `add.wasm` (exports `add`) under crates/vizier-core/tests/fixtures/app-assets/

---

## Phase 2: Foundational (blocking prerequisites)

**Purpose**: the file model, the staged change store, and the save path every story uses

**⚠️ No user story work starts before this phase is done**

- [X] T004 [P] Create crates/vizier-core/src/apps/assets.rs: `AssetRef { sha256, media_type, size }`, `PAGE_PATH = "index.html"`, `clean_path` (research R5 rules, typed refusals), `media_type(path)` via `mime_guess` with `text/javascript` for `.js`/`.mjs`, `application/wasm`, octet-stream default and `; charset=utf-8` for text, `is_text(media_type, bytes)`, `asset_key(app_id, sha256)` → `apps/{id}/assets/{sha256}`; register the module in crates/vizier-core/src/apps/mod.rs
- [X] T005 [P] Unit tests for `clean_path`, `media_type` and `is_text` (every refusal of R5, `index.html`, other `.html`/`.htm`, unknown extension, `.wasm`, `.mjs`, SVG as text, non-UTF-8 text type) in crates/vizier-core/src/apps/assets.rs
- [X] T006 Add `assets: BTreeMap<String, AssetRef>` (`#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]`) to `Manifest`, include it in `Manifest::draft`, and make `validate` check every key with `clean_path` and refuse `index.html` as a key, in crates/vizier-core/src/apps/manifest.rs; tests in crates/vizier-core/src/apps/manifest_tests.rs (an old manifest JSON without `assets` parses; a bad key is a problem)
- [X] T007 Add the `app_staged` table (data-model.md columns, `CREATE TABLE IF NOT EXISTS`) beside the other app tables in crates/vizier-core/src/storage/sqlite/app.rs
- [X] T008 Add `StagedRecord` and `get_staged`, `put_staged`, `clear_staged` to `AppStorage` in crates/vizier-core/src/storage/app.rs and implement them in crates/vizier-core/src/storage/sqlite/app.rs; make `add_app_version` delete the app's `app_staged` row in the same transaction when it adds a version, and make app removal delete it (depends on T007)
- [X] T009 Create crates/vizier-core/src/apps/staged.rs: `Staged` (base_version, page text or sha, manifest, details) with `load_or_start(apps, app)` (copy of the latest version, or the draft), `persist`, `discard`, `summary()` (files added/changed/removed against the base, manifest parts touched, migrations to run, details), a per-app async mutex held across load-apply-persist, and `into_change(origin)` building `service::Change` with `expected_latest = base_version`; register in crates/vizier-core/src/apps/mod.rs (depends on T004, T006, T008)
- [X] T010 Add a file view to crates/vizier-core/src/apps/assets.rs: list a version's or the staged change's files (`index.html` from the page plus `manifest.assets`), read one file's bytes by path (page blob or asset blob), and write text content to its content-addressed blob skipping an existing key (depends on T004, T009)
- [X] T011 Unit tests for `Staged`: start from latest, start from a draft, summary after writes/removes/manifest changes, persist and reload, `into_change` carries the staged migrations and details, two concurrent applies both land (mutex) in crates/vizier-core/src/apps/staged.rs (depends on T009, T010). *Done as pure tests of the summary in staged.rs plus a storage test of the staged row; persist/reload, `into_change` and the mutex are covered end to end by T013, since `Apps` needs a whole runtime. `asset_key` and the file view live in staged.rs (they need the blob store, which assets.rs, compiled in every build, does not).*

**Checkpoint**: the file model and the staged store exist; nothing is offered to the driver yet

---

## Phase 3: User Story 1 - Stage in small steps, save once (Priority: P1) 🎯 MVP

**Goal**: `app_edit` is replaced by staging tools plus `app_save` / `app_discard`; a multi-part change lands as one version

**Independent test**: quickstart §1 rows up to the second `app_save`, plus the invalid, stale, restart, driver-switch and lock rows

### Tests for User Story 1

- [X] T012 [P] [US1] Move the existing app e2e tests (`apps_create`, `apps_change`, `apps_conversations_and_wake`, `apps_lock`, `apps_functions_and_schedules`) from `app_edit` to `app_write` / `app_patch` / `app_manifest` / `app_migrate` / `app_details` + `app_save` in crates/vizier-core/tests/dummyplug_e2e.rs, keeping what each asserts
- [X] T013 [P] [US1] Add `apps_staged` e2e in crates/vizier-core/tests/dummyplug_e2e.rs: staging leaves `latest_version` unchanged and the migration unrun; staged reads vs `version=` reads; `part="staged"`; one save → one version, one verification, migration applied; `nothing_staged`; cross-item `invalid` keeps staging; `migration_failed` keeps staging and the database; `stale_base`; shared across two conversations; survives a runtime restart; survives a driver switch and saves under the new driver; locked refuses staging and saving but allows read and discard; a draft save without `index.html` is `page_required`; `app_edit` answers as retired

### Implementation for User Story 1

- [X] T014 [US1] Create crates/vizier-core/src/apps/stage_tools.rs with `app_write`, `app_patch`, `app_remove` (text files and `index.html`; `app_patch` reuses `ui_pages::edits::apply_edits` and the page's edit problems with `path` added; refusals `file_path_invalid`, `file_html`, `file_not_text`, `file_not_found`, `page_required`) per contracts/app-tools.md, each running under `Staged`'s mutex and answering `{"status":"staged","base_version","staged":summary}` (depends on T009, T010)
- [X] T015 [US1] Add `app_manifest` (the `ManifestPatch` without `migrations`, refused with "use app_migrate"; per-item problems only), `app_migrate` (one SQL statement appended; the migration statement checks already in manifest.rs) and `app_details` to crates/vizier-core/src/apps/stage_tools.rs (depends on T014)
- [X] T016 [US1] Add `app_save` (run `validate` over the staged manifest, `page_required` for a draft without a page, `Apps::save(staged.into_change(..))`, map every `Saved` outcome to the result table of contracts/app-tools.md, verify in the open tab and store the verification as `app_edit` did, add `files: {added, changed, removed}`) and `app_discard` to crates/vizier-core/src/apps/stage_tools.rs (depends on T015). *A version only clears the staged change when it saves it (`NewAppVersion.from_staged`), so a version made elsewhere leaves it and the save is refused as `stale_base`.*
- [X] T017 [US1] Remove `AppEdit` and `AppEditInput` from crates/vizier-core/src/apps/tools.rs; move the `GUIDE` constant next to `app_save`
- [X] T018 [US1] Make `app_read` read the staged change by default (falling back to the latest version), add `"staged": true|false` to results and `part: "staged"` (the summary and base) in crates/vizier-core/src/apps/tools.rs (depends on T009, T017)
- [X] T019 [US1] Offer the new tools in crates/vizier-core/src/apps/source.rs: register all nine, move the guide hook from `app_edit` to `app_save`, keep them out of functions' reach as `app_edit` was, and on a locked app offer none of the changing tools except `app_discard` (depends on T016)
- [X] T020 [US1] Replace `app_edit` in `APP_TOOLS` with the new names and turn the `app_edit_in_function` check into one check over `APP_CHANGE_TOOLS` (problem code `app_change_in_function`) in crates/vizier-core/src/apps/manifest.rs; update crates/vizier-core/src/apps/manifest_tests.rs
- [X] T021 [US1] Add `app_edit` to `RETIRED_TOOL_NAMES` with the note from contracts/app-tools.md and add every new tool under `ToolCategory::Apps` to the `every_tool_is_in_its_category` table in crates/vizier-core/src/agents/tools/mod.rs; keep them out of `DREAM_TOOL_NAMES`; check the python docs special case in crates/vizier-core/src/agents/tools/python/docs_tools.rs points at `app_save`. *The app tools come from the `app` turn source, not `BaseTools`, so they are not in the category table (they never were); `app_promote` is offered with US3.*
- [X] T022 [US1] Rewrite the tool guidance in crates/vizier-core/src/agents/agent/system_prompt/app.rs: name the staging tools and `app_save`, read `describe_tool_function("app_save")` before the first change, the draft line ("stage index.html with app_write, then app_save"), the locked line, and the earlier-version line
- [X] T023 [US1] Add the staged line to `## App state` (`staged on vN: …. Nothing is saved until app_save.`) in crates/vizier-core/src/apps/context.rs / crates/vizier-core/src/apps/turn.rs
- [X] T024 [US1] Rewrite `## Changing it` in crates/vizier-core/assets/app-kit/GUIDE.md around staging and saving (stage in order, read before patching, check `part="staged"`, what `stale_base`/`invalid`/`migration_failed` mean and that staging is kept), and update the worked example to the new tools; keep `scripts/ui-kit-reference.test.mjs` passing

**Checkpoint**: an app is changed entirely through the new tools; versions land atomically; existing app behaviour is unchanged

---

## Phase 4: User Story 2 - Build an app from several files (Priority: P1)

**Goal**: the page imports its other files by relative address, in the desktop window and over HTTP; the driver reads and patches one file at a time

**Independent test**: quickstart §1 rows for `src/main.js` / `lib/answer.js`, the shared `sha256`, missing-file verification and `## App state` files line; the frame loads the files (§5 first row)

### Tests for User Story 2

- [X] T025 [P] [US2] Add `apps_files` e2e in crates/vizier-core/tests/dummyplug_e2e.rs: write two modules and patch `index.html`, save; `app_read(path=…)` returns one file; `part="files"` lists `index.html` plus both; a one-line patch saves a version sharing the other blobs (3 blobs, not 4); `diff_from` with and without `path`; a page importing a missing file saves with a `Could not load` verification problem. *Verification needs an open tab running the kit, which the e2e harness has none of: the `Could not load` row is in the manual checks (quickstart).*
- [X] T026 [P] [US2] Add asset route tests in crates/vizier-http/tests/ui_frames.rs: app frame ticket path ends in `/`; `GET /ui-frames/{ticket}/{path}` streams the file with the headers of contracts/frame-assets.md; `Range` → 206, bad range → 416; unknown path, reply-page ticket and forged ticket → 404; an asset `GET` after the ticket's TTL → 200 while the document → 404; staged-only files → 404. *Written in crates/vizier-http/tests/apps.rs beside the app world; the TTL rows are the unit tests of `verify_ignoring_expiry` (a test cannot mint an expired ticket), and a reply-page ticket reaches the trait's default `open_asset`.*

### Implementation for User Story 2

- [X] T027 [US2] Add `app_read` `path` (text → `content`; binary → type and size; `index.html` = the page), `part: "files"`, `files_count` in `all`, the file map left out of `manifest`, and `files_changed` plus per-file unified diff for `diff_from` in crates/vizier-core/src/apps/tools.rs (depends on T010, T018)
- [X] T028 [US2] Add `files: N, X MiB` to `## App state` in crates/vizier-core/src/apps/context.rs / crates/vizier-core/src/apps/turn.rs
- [X] T029 [US2] Add `FrameAsset { blob: BlobRef, media_type }` and `async fn open_asset(&self, ticket, path) -> Result<Option<FrameAsset>>` with a default of `Ok(None)` to `FrameSource`, and a `Frame.assets: bool` (false for reply pages) in crates/vizier-core/src/ui_pages/frame_source.rs
- [X] T030 [US2] Implement `open_asset` for `Apps` in crates/vizier-core/src/apps/frame.rs: verify the ticket's signature, app and version **without** checking expiry (add a `verify_ignoring_expiry` to crates/vizier-core/src/ui_pages/ticket.rs), resolve the path in that saved version's files, return the blob ref and media type; set `assets: true` on app frames (depends on T010, T029)
- [X] T031 [US2] Add `frame_asset(s, ticket, path)` over `frame_sources` in crates/vizier-core/src/service/ui_pages.rs, and make `frame_ticket` return `/ui-frames/{ticket}/` in crates/vizier-core/src/service/apps.rs (depends on T029)
- [X] T032 [US2] Add `app_frame_csp(prefix: &str) -> String` (contracts/frame-assets.md, plus the R11 fallback chosen in T002) in crates/vizier-http/src/ui_frame.rs with tests that it contains the prefix, `'wasm-unsafe-eval'`, `sandbox allow-scripts` and no `allow-same-origin`
- [X] T033 [US2] Mount `GET /ui-frames/{ticket}/` and `GET /ui-frames/{ticket}/{*path}` (public) in crates/vizier-http/src/api/v1/mod.rs; in crates/vizier-http/src/api/v1/agents/ui_pages.rs serve the document with `app_frame_csp(P)` when `frame.assets` (P from `X-Vizier-Frame-Base`, else `{scheme}://{Host}/api/v1/ui-frames/{ticket}/`) and `FRAME_CSP` otherwise, and add `ui_frame_asset` answering through `range::blob_response` with the R8 headers and 405 for other methods; add both to the OpenAPI paths (depends on T030, T031, T032)
- [X] T034 [P] [US2] Register the `vizier-app` scheme in app/src-tauri/src/shell.rs and add `app_frame(engine, path, range, origin)` in app/src-tauri/src/ipc.rs that accepts only `GET /{ticket}/` and `GET /{ticket}/{path}`, dispatches to `/api/v1/ui-frames/{ticket}/…` with `Range` and `X-Vizier-Frame-Base: <origin>/{ticket}/`, returns 404/405 otherwise, and forwards `content-type`, `content-length`, `content-range`, `accept-ranges`, `content-security-policy`, `cache-control`, `referrer-policy`, `x-content-type-options`, `access-control-allow-origin`, `cross-origin-resource-policy` (extend `ASSET_HEADERS` or a list of its own)
- [X] T035 [P] [US2] Add `vizier-app: http://vizier-app.localhost` to `frame-src` in app/src-tauri/tauri.conf.json
- [X] T036 [P] [US2] Add `appFrameUrl(path)` to the transport in webui/app/api/transport/common.ts, webui/app/api/transport/http.ts (same as `frameUrl`), webui/app/api/transport/tauri.ts (`convertFileSrc('', 'vizier-app')` + the path after `/ui-frames`) and webui/app/api/transport/index.ts; keep `boundary.test.ts` passing
- [X] T037 [US2] Use `transport.appFrameUrl` when the frame belongs to an app (`host` set) in webui/app/screens/chat/client/SandboxedPage.tsx, and re-mint the ticket and reload the app frame when the runtime restarts or the transport reconnects (webui/app/screens/apps/AppPage.tsx or the existing runtime/connection store) (depends on T036). *The app frame is mounted again when the live stream reopens (`streamOpens` in the notifications store): a restart and a dropped connection look alike from the WebUI.*
- [X] T038 [P] [US2] Report failed resource loads (`<script>`, `<link>`, `<img>`, `<audio>`, `<video>`, `<source>`) from a capture-phase `error` listener as `{kind: 'load', message: 'Could not load <url>'}` in webui/app/kit/runtime.ts, with a vitest beside the runtime's existing tests; in app frames, wrap `Worker` so a URL under the frame's prefix starts a blob worker running `importScripts(<absolute url>)` (research R11: an opaque origin cannot start a worker from a URL), leaving other URLs and `{type: 'module'}` to the native constructor. *The pure parts are in webui/app/kit/loads.ts with loads.test.ts (the runtime installs itself on import).*
- [X] T039 [US2] Add the `## Files` section to crates/vizier-core/assets/app-kit/GUIDE.md: the page is `index.html`, when to split, relative imports, an import map for bare names, read one file before patching it

**Checkpoint**: multi-file apps run in the desktop window and over HTTP; the driver works one file at a time

---

## Phase 5: User Story 3 - Use any library or media (Priority: P1)

**Goal**: promoted session files (libraries, builds, binary media) become app files that load, fetch, decode, stream and seek

**Independent test**: quickstart §2

### Tests for User Story 3

- [X] T040 [P] [US3] Add `apps_promote` e2e in crates/vizier-core/tests/dummyplug_e2e.rs with the fixtures of T003: promote four binaries and save; types are `image/png`, `application/octet-stream`, `audio/wav`, `application/wasm`; `session_file_not_found`; deleting the session file after staging still saves; deleting it after saving still serves the bytes; `app_patch` on a PNG is `file_not_text`; a shell-built file loaded with `load_path_as_session_file` promotes (*the test writes the built file to disk itself and loads it from the script*); after switching to a driver without Shell/HTTP the requirement check stays `ok`

### Implementation for User Story 3

- [X] T041 [US3] Implement promotion in crates/vizier-core/src/apps/assets.rs: resolve the session file of the turn's session by id or name (as `app_files keep` does through `files::uploads`), hash it by streaming (`BlobRef::open`), then `put_stream` it to `asset_key` unless that key exists; `index.html` takes an HTML session file into the page blob (depends on T010). *`Apps::copy_asset` in staged.rs, beside the other blob writes; the lookup is in `app_promote`.*
- [X] T042 [US3] Add `app_promote` to crates/vizier-core/src/apps/stage_tools.rs and offer it in crates/vizier-core/src/apps/source.rs (refusals `file_path_invalid`, `file_html`, `session_file_not_found`) (depends on T014, T041)
- [X] T043 [US3] Add to crates/vizier-core/assets/app-kit/GUIDE.md: vendoring a library by saving it with `http_client` `save_as_session_file` and promoting it, a no-build React pattern with `htm`, building with the shell and promoting each output file, binary media and WebAssembly; state under `## Limits` that files have no size or count limit

**Checkpoint**: an app can be any small web project; quickstart §2 UI row (three.js, fetch, CSS `url()`, audio seek, WASM, worker, offline) passes

---

## Phase 6: User Story 4 - Versions and rollback carry the files (Priority: P2)

**Goal**: running any version serves exactly its files; content is shared; removal cleans up

**Independent test**: quickstart §3

- [X] T044 [P] [US4] Add `apps_rollback_files` e2e in crates/vizier-core/tests/dummyplug_e2e.rs and crates/vizier-http/tests/apps.rs: run v2 and fetch a file changed in v3 (v2 content) and one added later (404); back to latest; an app whose manifest has no `assets` lists only `index.html` and loads; stage a change then remove the app → no blobs under `apps/{id}/` and no `app_staged` row *(in crates/vizier-http/tests/apps.rs `versions_carry_their_files_and_removal_takes_them`; a manifest without files is covered by `apps_files` and the v1 ticket)*
- [X] T045 [US4] Confirm `Apps::remove` clears the staged row and leaves nothing under `apps/{id}/` (blobs already go through `delete_prefix`) in crates/vizier-core/src/apps/service.rs; fix if T044 shows otherwise *(no change needed)*

**Checkpoint**: rollback and removal behave as in spec 072, files included

---

## Phase 7: User Story 5 - Files stay inside the sandbox (Priority: P2)

**Goal**: a page reaches its own version's files and nothing else, in both hosts

**Independent test**: quickstart §4 and §5

- [X] T046 [P] [US5] Add policy and isolation tests in crates/vizier-http/tests/ui_frames.rs: app document policy carries this ticket's prefix (or the fallback), reply-page document keeps `FRAME_CSP` byte for byte, `X-Vizier-Frame-Base` sets the prefix, app A's ticket cannot read app B's path, asset headers (`Access-Control-Allow-Origin: *`, `nosniff`, CORP, `Content-Type`) *(isolation and headers in tests/apps.rs; the reply-page policy pinned in tests/ui_frames.rs and the `ui_frame` unit tests, since `FRAME_CSP` is private)*
- [ ] T047 [US5] Run the quickstart §4 UI rows and §5 in `just app-dev` (frame URL on `vizier-app`, API unreachable on the scheme origin, reply pages still on `vizier-asset`, restart reload, long-open lazy import with the ticket clock advanced in a debug build) and fix what fails in the files of T030–T037

**Checkpoint**: sandbox checks pass in the desktop window

---

## Phase 8: User Story 6 - Same apps over web access (Priority: P3)

**Goal**: apps with files run over the desktop app's web access as in the window

**Independent test**: quickstart §6

- [ ] T048 [US6] Turn on web access in `just app-dev`, open an app with module, stylesheet, model and font files in the built-in browser, run the §4 UI rows there, and fix the HTTP prefix derivation in crates/vizier-http/src/api/v1/agents/ui_pages.rs if the policy blocks the frame's own files

**Checkpoint**: all stories work in both hosts

---

## Phase 9: Polish & cross-cutting concerns

- [X] T049 [P] Update docs/architecture/apps.md: files and the page as `index.html`, `Manifest.assets`, `app_staged` and the staging tools, `/ui-frames/{ticket}/{*path}`, the `vizier-app` scheme, the app frame policy, asset addresses outliving the ticket TTL; update the tool list in the Turns bullet
- [X] T050 [P] Update docs/src/configuration/apps.md (user docs): apps can be built from many files and use any library or media; the driver stages and saves
- [X] T051 Lint hygiene (constitution): `cargo clippy --workspace --all-targets` (Linux/WSL) and `cd app && cargo clippy --all-targets` at zero warnings; `just web-check` with no new token-lint findings; no spec/task ids or commented-out code in comments; `///` on new tool inputs reviewed as model-facing copy *(root clippy cannot build on Windows — the binary needs `daemonize` — so `-p vizier-core -p vizier-http -p vizier-schema` and core with `subapp` alone were run, both clean; `app/` clean; the full root run is left to Linux CI)*
- [X] T052 Run `cargo test -p vizier-core --features subapp`, `cargo test -p vizier-core --features subapp --test dummyplug_e2e apps`, `cargo test -p vizier-http --test apps --test ui_frames`, `node --test scripts/ui-kit-reference.test.mjs`, and `cargo test -p vizier-core --no-default-features --features subapp` (the flag alone, as CI does)
- [ ] T053 Run quickstart.md end to end (all (T) and (UI) rows) and record anything skipped and why in the PR description

---

## Dependencies & execution order

### Phases

- **Setup (1)**: T001, T003 any time; T002 must finish before T032.
- **Foundational (2)**: blocks every story. T004 ∥ T006 ∥ T007 → T008 → T009 → T010 → T011; T005 after T004.
- **US1 (3)**: after Phase 2. The MVP: the new tools on today's single-page apps.
- **US2 (4)**: after US1's T018 (app_read rework) for T027; serving (T029–T038) needs only Phase 2 and can start alongside US1.
- **US3 (5)**: after US1 (T014) and Phase 2 (T010); independent of US2's serving for the tool tests, needs US2 serving for the UI row.
- **US4 (6)**: after US2 (serving) for the HTTP checks.
- **US5 (7)**: after US2.
- **US6 (8)**: after US2.
- **Polish (9)**: after the stories to ship.

### Within stories

- Tests are written alongside or before the implementation they check and must fail first where practical.
- stage_tools.rs tasks (T014 → T015 → T016 → T042) are sequential (one file).
- tools.rs tasks (T017 → T018 → T027) are sequential.
- GUIDE.md tasks (T024 → T039 → T043) are sequential.

### Parallel opportunities

- Phase 2: T004, T006, T007 together.
- US1: T012 and T013 while T014–T016 are written.
- US2: T034, T035, T036, T038 (desktop shell, config, transport, kit) in parallel with T029–T033 (engine and HTTP).
- US3: T040 alongside T041.
- Polish: T049, T050 together.

## Parallel example: User Story 2

```text
Engine + HTTP:   T029 → T030 → T031 → T032 → T033
Desktop shell:   T034, T035
WebUI:           T036 → T037, T038
Tests:           T025, T026
```

## Implementation strategy

### MVP (User Story 1)

1. Phases 1–2 (spike can run in parallel and only gates T032).
2. Phase 3: every app change goes through staging and `app_save`; today's single-page apps keep working.
3. Stop and check quickstart §1's staging rows.

### Incremental delivery

1. US1 → the new tools (single page).
2. US2 → several files, served in both hosts. This is the first point where assets are visible to the person.
3. US3 → promotion: libraries and media.
4. US4–US6 → rollback, sandbox and web access checks, mostly verification.
5. Polish → docs, lint, the full quickstart.

### Notes

- Apps exist only with `subapp` and the desktop host: every new engine path sits behind what already gates apps (`apps::enabled(deps)`).
- Never run `cargo fmt` on the workspace; format only what you wrote.
- Commit after each task or logical group, in conventional-commit form.
