# Tasks: Safe and Fast Asset Handling

**Input**: Design documents from `/specs/097-asset-handling/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: Included. The spec asks for a failing test before the safety and cluster fixes, and the other stories carry the checks their success criteria need.

**Format**: `- [ ] [ID] [P?] [Story?] Description with file path`. [P] means different files and no unfinished dependency.

---

## Phase 1: Setup

- [X] T001 Run `just install` if `design/node_modules` or `webui/node_modules` is missing, then record a clean baseline: `cargo test --workspace`, `cargo clippy --workspace --all-targets` (root `Cargo.toml`), `just web-check` and the `app/` tests. Note failures that exist before any change

---

## Phase 2: Foundational

None. The stories share no unbuilt groundwork; User Story 4 builds on User Story 3's module.

---

## Phase 3: User Story 1 - Opening a file is never dangerous (Priority: P1) 🎯 MVP

**Goal**: No stored file can run as Vizier, whatever its name or content.

**Independent Test**: Upload an HTML and an SVG file that read `localStorage`, open their addresses while signed in, and confirm neither runs (quickstart 1).

- [X] T002 [US1] Write failing tests in `crates/vizier-http/tests/file_safety.rs`: HTML, SVG, XHTML, JS and an unknown type through `/files/{id}` and artifact `/content`, on 200 and 206, must carry `nosniff`, `Referrer-Policy`, the sandbox policy and `attachment`; raster images, audio, video, PDF and `text/plain` must be `inline`; PDF must have no `sandbox`; an HTML file named `x.png` must be served as an image with `nosniff`
- [X] T003 [US1] Add the header policy as a pure function over type and file name in `crates/vizier-core/src/service/files.rs`, with an allowlist for `inline` and unit tests, per `contracts/files-api.md`
- [X] T004 [US1] Apply it to both downloads in `crates/vizier-http/src/api/v1/files.rs` and `crates/vizier-http/src/api/v1/agents/artifacts.rs`, moving `percent_encode` beside `blob_response` in `crates/vizier-http/src/api/v1/range.rs`; leave the app-frame route in `ui_pages.rs` on its own policy
- [X] T005 [P] [US1] Forward `x-content-type-options` in `ASSET_HEADERS` in `app/src-tauri/src/ipc.rs` and extend its test
- [ ] T006 (browser done; desktop window not checked) [US1] Check in a browser and in the desktop app that the T002 files don't run and that images, PDF, audio, video, CSV and markdown still preview and download (quickstart 1); check what `openFile` callers in `webui/app/` do with types that now download
- [X] T007 [P] [US1] Document how files are served in `docs/architecture/agents.md` and `docs/src/api-integration/rest-api.md`

**Checkpoint**: Mergeable alone. Ship before the spec is pushed to a public remote.

---

## Phase 4: User Story 2 - Files work the same on a cluster (Priority: P1)

**Goal**: One stored copy per upload, on one node or many, and no leftovers.

**Independent Test**: `cargo test -p vizier-fleet --test files`, then attach a photo in chat and find one new upload (quickstart 2).

- [X] T008 [P] [US2] Write a failing test in `crates/vizier-fleet/tests/files.rs` with `testing::Harness`: three nodes on one bus and one blob store, 100 uploads and 100 reads spread over them; all succeed, `uploads/` holds 100 objects, `staging/` is empty. Record whether it fails as research R2 expects; if it doesn't, stop and correct the research
- [X] T009 [P] [US2] Write a failing test in `crates/vizier-core/src/file_manager/mod.rs` and `crates/vizier-core/src/agents/agent/mod.rs`: an uploaded attachment sent in a message keeps one `file_id` in the message and the session file, and one object
- [X] T010 [US2] Add `FileManager::adopt` in `crates/vizier-core/src/file_manager/mod.rs`: an existing upload is returned as it is, a missing one is an error, anything else is resolved and stored
- [X] T011 [US2] Use `adopt` for request attachments in `crates/vizier-http/src/topic.rs` and `crates/vizier-core/src/service/agents.rs`, and in `store_session_file` in `crates/vizier-core/src/agents/agent/mod.rs`
- [X] T012 [US2] In `crates/vizier-core/src/session_files/mod.rs`, remove an upload's bytes only when `is_upload_referenced` is false, with a test that clearing files keeps one a message still shows and that deleting the conversation then removes it
- [X] T013 [US2] Replace every `send_file_upload` and `send_file_resolve` with `FileManager` calls in `crates/vizier-core/src/agents/agent/mod.rs`, `agents/detached/mod.rs`, `live_voice/session.rs`, `channels/{discord,telegram,whatsapp}/mod.rs` and `crates/vizier-http/src/topic.rs`
- [X] T014 [US2] Remove the file commands, wire types, `Staging`, `with_blobs` and their tests from `crates/vizier-core/src/transport/`, the loop from `file_manager/mod.rs`, and the subscription from `crates/vizier-core/src/dependencies.rs`
- [X] T015 [US2] Remove `files.cmd` from `crates/vizier-schema/src/subject.rs`, `lib.rs` and `contracts/{mod,worker,gateway_http,gateway_grpc}.rs`, and update the contract tests in `crates/vizier-fleet/tests/contracts.rs`
- [X] T016 [US2] Sweep `staging/` once at startup in `crates/vizier-core/src/dependencies.rs`, logging a failure and never blocking; ask the user before adding its entry to issue #82
- [X] T017 [P] [US2] Update `docs/architecture/runtime.md`, `docs/architecture/agents.md` and `docs/src/fleet/bus-contract.md`

**Checkpoint**: T008 and T009 pass; `cargo test -p vizier --no-default-features --features role-worker` and each other role alone still build.

---

## Phase 5: User Story 3 - Images appear quickly and are not downloaded twice (Priority: P2)

**Goal**: Cards and the preview window load small copies, once.

**Independent Test**: A gallery of 30 photos of 5 MB transfers under 15 MB, and nothing on return (quickstart 3).

### Engine

- [X] T018 [US3] Make `image` 0.25 (`jpeg`, `png`, `gif`, `webp`, no default features) a direct dependency of `crates/vizier-core/Cargo.toml` through the root `Cargo.toml`; confirm neither lockfile changes version
- [X] T019 [US3] Create `crates/vizier-core/src/previews/mod.rs`: `PreviewSize`, `PreviewSource`, type from bytes, dimensions read before decoding, 128 megapixel cap, orientation, reduction, JPEG or PNG output, and the `Made`/`Original`/`None` outcomes of `data-model.md`
- [X] T020 [US3] Unit-test T019 with small generated images: rotated photo, transparency, animated GIF at both sizes, a wrong extension, a truncated file, a header claiming 60000 × 60000, an image already within the size
- [X] T021 [US3] Add the blob-store cache, the 512 MB weighted budget, `spawn_blocking` and one job per missing preview to `crates/vizier-core/src/previews/mod.rs`; test 20 concurrent requests for one preview and that the budget is never exceeded
- [X] T022 [US3] Remove previews with their source in `crates/vizier-core/src/file_manager/mod.rs` and `crates/vizier-core/src/artifacts/{mod,paths}.rs` (version, artifact, agent), with tests
- [X] T023 [US3] Accept `size` and `v`, answer `415 no_preview`, and set `Cache-Control`, `ETag`, `Vary` and `304` in `crates/vizier-core/src/service/{files,artifacts}.rs` and `crates/vizier-http/src/api/v1/{files,range}.rs`, `agents/artifacts.rs`
- [X] T024 [US3] Test every row of the header table in `contracts/files-api.md`, access checks on previews, and replaced artifacts, in `crates/vizier-http/tests/file_previews.rs`
- [X] T025 [US3] Regenerate the proto and serve the new fields in `crates/vizier-grpc/src/services/{files,agent_artifacts}.rs`; regenerate `webui/app/api/schema.d.ts`

### WebUI and app

- [X] T026 [US3] Add preview addresses to `webui/app/lib/fileUrls.ts` and the version to `artifactContentUrl` in `webui/app/api/endpoints/artifacts.ts`, with tests
- [X] T027 [US3] Load `card` previews in `webui/app/screens/shared/FileStrip.tsx`, dropping the 8 MB cut-off, and on `no_preview` fall back to today's behaviour; same for `ArtifactsGallery.tsx` through `useFileCard`
- [X] T028 [US3] Load `screen` in `webui/app/screens/shared/FilePreviewModal.tsx`, `screens/chat/ReplyMedia.tsx` and `screens/chat/Deliveries.tsx`; the preview window fetches the original on zoom and download. If zoom needs a new control, mock it up first
- [ ] T029 (headers and cache done; not measured in the window) [US3] Forward `etag` and `vary` in `app/src-tauri/src/ipc.rs`, then measure whether CEF reuses immutable replies on `vizier-asset`. If it doesn't, add a bounded in-memory cache of them to `app/src-tauri/src/backend/remote.rs`, emptied on account change
- [X] T030 [US3] Measure SC-003, SC-004, SC-005 and SC-008 (quickstart 3) and write the results in `specs/097-asset-handling/quickstart.md`
- [X] T031 [P] [US3] Document previews and caching in `docs/architecture/{storage,webui}.md`, `docs/src/configuration/artifacts.md` and `docs/src/api-integration/rest-api.md`

**Checkpoint**: Cards of old and new images show pictures; a replaced artifact shows its new content.

---

## Phase 6: User Story 4 - Large images work with agents and cost less (Priority: P3)

**Goal**: Models get at most 2560 px and 3.75 MB per image.

**Independent Test**: `cargo test -p vizier-core model_image` and quickstart 4.

**Depends on**: T018 to T022.

- [X] T032 [US4] Write failing tests named `model_image_*` in `crates/vizier-core/src/schema/request.rs`: a large image is reduced and its type follows the new bytes, a small one is unaltered, a later turn reuses the cached copy, an undecodable one is sent as it is
- [X] T033 [US4] Add a model-image step to `crates/vizier-core/src/previews/mod.rs`: the `screen` copy when over 2560 px or 3.75 MB, at lower quality if still too large
- [X] T034 [US4] Offer it through `AttachmentResolver` (implemented in `crates/vizier-core/src/artifacts/mod.rs`) and use it in `to_part` in `crates/vizier-core/src/schema/request.rs`: cached for uploads and artifacts, in memory for loose bytes
- [X] T035 [US4] Use it for the vision model in `crates/vizier-core/src/agents/tools/read_image/mod.rs`, and test that file and artifact tools still return originals
- [X] T036 [P] [US4] Document it in `docs/architecture/providers.md`

**Checkpoint**: A 20 MB photo is answered by a live Claude model (marked live in the quickstart; needs the user's key).

---

## Phase 7: User Story 5 - Uploads show progress and respect limits (Priority: P3)

**Goal**: Streamed uploads, one configurable limit, progress as in `design/mockups/upload-progress.html`.

**Independent Test**: Quickstart 5.

### Limit and streaming

- [X] T037 [US5] Add `uploads.max_mb` (default 25, `0` for none) to `crates/vizier-core/src/config/mod.rs` with its override, `--max-upload-mb` in `crates/vizier/src/cli/run.rs`, and `VIZIER_MAX_UPLOAD_MB` in `docker-entrypoint.sh`, with tests
- [X] T038 [US5] Start the local engine without a limit in `desktop_config` in `app/src-tauri/src/engine.rs`, or with `max_upload_mb` from `app/src-tauri/src/settings.rs`, with tests
- [X] T039 [US5] Extend `blob::conformance` in `crates/vizier-core/src/storage/blob/mod.rs`: a stream that ends in an error leaves nothing behind, locally or on S3; fix `local.rs` or `s3.rs` if it does
- [X] T040 [US5] Add `FileManager::upload_stream` in `crates/vizier-core/src/file_manager/mod.rs` and a counting, limit-enforcing `upload_stream` in `crates/vizier-core/src/service/files.rs`; apply the limit to the base64 path too
- [X] T041 [US5] Accept multipart beside JSON in `upload_file` in `crates/vizier-http/src/api/v1/files.rs`, checking `Content-Length` first and answering `413 file_too_large`; document both bodies in OpenAPI
- [X] T042 [US5] Test over and under the limit, chunked bodies without a length, a dropped connection, the old body, and ten concurrent uploads, in `crates/vizier-http/tests/file_uploads.rs`
- [X] T043 [US5] Add `max_upload_bytes` to `Capabilities` in `crates/vizier-http/src/api/v1/utils.rs`, raise the API minor version in `crates/vizier-http/src/lib.rs`, regenerate the proto and `schema.d.ts`, and enforce the limit in `crates/vizier-grpc/src/services/files.rs`
- [X] T044 [US5] Check the size a platform reports before downloading in `crates/vizier-core/src/channels/{discord,telegram,whatsapp}/mod.rs`; a file over the limit becomes a short note in the message

### Design and WebUI

- [X] T045 [P] [US5] Build `UploadTile` in `design/src/components/UploadTile/` from the approved mockup, with a story for every state in both themes, and export it from `design/src/index.ts`
- [X] T046 [US5] Add the file row (one line, faded edge, failed file scrolled into view) and the status line with Cancel to `design/src/components/Composer/Composer.tsx`, with stories for sending, held, twelve files and phone width
- [X] T047 [US5] Send multipart with progress through `transport.upload` in `webui/app/lib/upload.ts` and read the limit from capabilities, replacing `MAX_UPLOAD_BYTES`; update `upload.test.ts`
- [X] T048 [US5] Rework sending in `webui/app/screens/chat/Composer.tsx` to the states in `data-model.md`: hold the message on a failure, retry only failed files, cancel one or all, never upload a stored file again
- [X] T049 [US5] Cover those states in `webui/app/screens/chat/Composer.test.tsx`: one fails, retry, remove the failed one, cancel all, refused file, double send, conversation switched mid-upload
- [X] T050 [US5] Remove `Attachment` from `design/` if nothing uses it after T048

### Desktop

- [X] T051 [US5] Add `Backend::upload` with a streaming body to `app/src-tauri/src/backend/{mod,embedded,remote}.rs`
- [X] T052 [US5] Add `upload_begin`, `upload_part`, `upload_finish` and `upload_cancel` to `app/src-tauri/src/shell.rs` and register them, per `contracts/desktop-upload.md`, with tests for early refusal, cancel, idle timeout and account switch
- [X] T053 [US5] Send 4 MB parts with progress in `webui/app/api/transport/tauri.ts`; test it in `transport.test.ts`, agent import included
- [X] T054 [US5] Answer open-ended media ranges in 8 MB pieces in `app/src-tauri/src/ipc.rs` and stream saved files to disk in `app/src-tauri/src/desktop.rs`, with tests
- [X] T055 [P] [US5] Document the limit and the upload body in `docs/src/configuration/{main-config,cli}.md`, `docs/src/api-integration/{rest-api,examples,client-tools}.md` and `docs/architecture/{config,desktop}.md`

**Checkpoint**: A 500 MB file uploads on the desktop's local engine with moving progress.

---

## Phase 8: Polish & Cross-Cutting Concerns

- [X] T056 [P] Update `docs/feature-map.md`, `DESIGN.md` (files in the message box) and the previews and uploads entries in `docs/architecture/README.md` if it lists areas
- [X] T057 Ask the user, then add to issue #82: the base64 upload body and the `staging/` sweep
- [X] T058 Lint hygiene: zero clippy warnings in both Cargo workspaces, `just web-check`, no new token-lint findings, no spec or task ids in comments
- [X] T059 Pass `proto_in_sync` and `every_operation_served` in `crates/vizier-grpc/tests/`, and `cargo test -p vizier-core --no-default-features` with each touched flag alone
- [ ] T060 (dropped: left to CI) Run `cross build` for a musl target from `Cross.toml`, since a direct dependency changed
- [ ] T061 (server and browser done; desktop window not checked) Walk all of `specs/097-asset-handling/quickstart.md` with a dummyplug agent on a running binary and in the desktop app, and record the results there

---

## Dependencies & Execution Order

```text
T001 ─▶ US1 (T002–T007)
     ├▶ US2 (T008–T017)
     ├▶ US3 (T018–T031) ─▶ US4 (T032–T036)
     └▶ US5 (T037–T055)
all wanted stories ─▶ Polish (T056–T061)
```

- US1, US2, US3 and US5 can be tested alone. They touch some of the same files (`service/files.rs`, `files.rs`, `ipc.rs`, `file_manager/mod.rs`), so merging in priority order avoids conflicts.
- US5's T040 is simpler after US2 removes the bus path.
- In US2, T013 comes before T014, and T014 before T015.
- In US5, T037 to T043 come before T047; T045 and T046 before T048; T051 before T052 before T053.

## Parallel Examples

- **US1**: T005 and T007 beside T003 and T004.
- **US2**: T008 and T009 together; T017 once T015 is settled.
- **US3**: T026 to T028 (WebUI) beside T029 (app), after T023.
- **US4**: T036 beside T035.
- **US5**: T045 and T046 (design) beside T037 to T044 (engine); T051 and T052 (app) beside T047 to T049 (WebUI).

## Implementation Strategy

1. **MVP**: T001 to T007. Ship it as its own `fix` PR.
2. US2: failing tests, then the fix. Another `fix` PR.
3. US3, then US4, which mostly reuses it.
4. US5: engine first, then design, WebUI and desktop.
5. Polish, with the full quickstart.

Commit after each task or small group, in conventional-commit form.
