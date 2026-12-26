# Implementation Plan: Safe and Fast Asset Handling

**Branch**: `097-asset-handling` | **Date**: 2026-12-26 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/097-asset-handling/spec.md`

## Summary

Serve stored files so they can never run as Vizier; have the node that receives a file store it, once, and remove the `files.cmd` round trip; make image previews on first request and cache them in the blob store; send models the same reduced copy; stream uploads with a configurable limit and show their progress. No new fleet role, no new REST operation, and no new crate in the shipped build. Decisions and evidence are in [research.md](research.md).

## Technical Context

**Language/Version**: Rust (root workspace and `app/`), TypeScript with React 19 (`design/`, `webui/`)

**Primary Dependencies**: axum (multipart already enabled), `image` 0.25 (already in both lockfiles; becomes a direct dependency of `vizier-core` with `jpeg`, `png`, `gif`, `webp` only), reqwest `stream` in `app/` (already enabled)

**Storage**: existing `BlobStore` (local or S3); new `previews/` prefix. No database schema change

**Testing**: `cargo test`, the fleet `testing::Harness` for multi-node, `blob::conformance`, vitest and Storybook; end-to-end: dummyplug steps in [quickstart.md](quickstart.md)

**Target Platform**: Linux, macOS and Windows servers (static musl included), desktop app on CEF, browsers

**Project Type**: engine library, web service, web UI and desktop app

**Performance Goals**: a gallery of 30 photos of 5 MB transfers under 10% of their size; a return visit transfers no image content; progress updates at least once a second

**Constraints**: image work shares one 512 MB budget per node and runs off the async threads; a streamed upload holds only its current chunks

**Scale/Scope**: `vizier-core`, `vizier-http`, `vizier-grpc`, `vizier-schema`, `vizier`, `design/`, `webui/`, `app/src-tauri`

## Constitution Check

| Gate | Status |
|---|---|
| I. Lean | Pass. Reuses `put_stream`, `transport.upload`, multipart and `image`; removes the bus file protocol. One reduced size serves both the preview window and models |
| II. Traits, no branching | Pass. Storage stays behind `BlobStore`. Preview sources are a small data type, not a branching dispatcher |
| III. Self-contained | Pass. Pure Rust decoding, no service |
| IV. Portability | Pass. No system library. `cross build` for a musl target is run because a direct dependency changes |
| V. Errors and logging | Pass. `VizierError`/`ServiceError`, `tracing` |
| Design before UI code | Pass. Mockup approved: `design/mockups/upload-progress.html`. Previews reuse existing cards |
| API change carries its proto | Required: new query fields and `max_upload_bytes`. No new operation |
| Dummyplug end to end | Required: quickstart |
| Compatibility tracked in #82 | Required: base64 upload body, sweep of `staging/` |
| Roles stay independent | Pass. Shared code is in `vizier-core`; role contracts lose `files.cmd` |

Re-checked after Phase 1: no violations, so no Complexity Tracking.

## Design

### Who does what

| Work | Node |
|---|---|
| Receive and store an upload | the one that received it: `gateway-http`, `gateway-grpc`, `channels`, or `worker` for an agent's own output |
| Serve files, make previews | `gateway-http` (and `gateway-grpc`) |
| Reduce images for a model | `worker`, using the same cached copy |

### Delivery slices

Each slice is mergeable alone, in this order.

1. **Safe serving (US1)**. One function decides the headers of every stored file; files and artifacts both use it. Failing test first. May go out as its own PR.
2. **One copy, no round trip (US2)**. Failing three-node harness test first. Callers use `FileManager` directly; `files.cmd`, its wire types, staging and contract entries go. `FileManager::adopt` keeps an attachment that is already an upload instead of copying it. Clearing files checks `is_upload_referenced`, so a file a message still shows stays.
3. **Previews and caching (US3)**. `previews` module, `size` query, cache headers and `ETag`, then the WebUI cards and preview window.
4. **Model images (US4)**. `to_part` and `read_image_file` take the reduced copy. Depends on slice 3's module.
5. **Uploads (US5)**. Streaming multipart, limit and its exposure; then the design tile, composer and desktop part-by-part upload.

### Risks

- **Desktop HTTP cache**: Chromium may not cache a custom scheme. Measured in slice 3; if it does not, the remote backend keeps a small in-memory cache of immutable replies. The local engine needs none.
- **Large media on the desktop**: `Backend::get` reads a whole reply into memory. Without an upload limit an open-ended range could load gigabytes, so such ranges are answered in 8 MB pieces and saving a file streams to disk.
- **Refusing mid-upload**: a browser can see a refusal during sending as a lost connection. `Content-Length` is checked first, and the page checks the size before sending.
- **PDF and sandboxing**: Chromium does not show a PDF under a `sandbox` policy, so PDFs are served without it but with every other header.

## Project Structure

### Documentation (this feature)

```text
specs/097-asset-handling/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── files-api.md
│   └── desktop-upload.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/vizier-core/src/
├── previews/mod.rs            # NEW: decode, orient, reduce, cache, memory budget
├── file_manager/mod.rs        # upload_stream, adopt; bus loop removed; delete previews
├── artifacts/                 # delete previews with a version, artifact or agent
├── session_files/mod.rs       # reference check includes messages
├── transport/                 # file commands, wire types and staging removed
├── config/mod.rs              # uploads.max_mb and its override
├── service/files.rs           # upload_stream, limit, headers policy, preview lookup
├── service/artifacts.rs       # versioned content, preview lookup
├── service/agents.rs          # adopt attachments
├── schema/request.rs          # to_part asks for the model image
├── agents/                    # callers use FileManager; read_image
└── channels/                  # callers use FileManager; limit before download
crates/vizier-http/src/api/v1/ # files.rs, range.rs, agents/artifacts.rs, utils.rs; topic.rs
crates/vizier-grpc/            # regenerated proto, files and artifacts services
crates/vizier-schema/src/      # subject.rs, contracts/: files.cmd removed
crates/vizier-fleet/tests/     # NEW files.rs: three nodes
crates/vizier/src/cli/run.rs   # --max-upload-mb
design/src/components/         # NEW UploadTile (story); Composer takes the upload status
webui/app/
├── lib/upload.ts              # multipart, progress, limit from the engine
├── lib/fileUrls.ts            # preview addresses
├── screens/chat/Composer.tsx  # held message, retry, cancel all
├── screens/shared/            # FileStrip, FilePreviewModal
└── api/transport/tauri.ts     # upload in parts
app/src-tauri/src/             # upload commands, Backend::upload, bounded ranges, settings
docs/                          # architecture (runtime, agents, storage, config), user docs, feature map
```

**Structure Decision**: everything shared lives in `vizier-core`; HTTP and gRPC only parse and stream. The desktop app keeps its own transport behind the existing `Transport.upload` seam.
