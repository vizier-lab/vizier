# Implementation Plan: App Assets

**Branch**: `073-app-assets` | **Date**: 2026-12-05 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/073-app-assets/spec.md`

## Summary

Give each app version **assets**: files besides its page that the page loads by relative address, so an app can be a small web project using any library or media. A version's assets are a map in its manifest (`path → sha256, media type, size`), with bytes stored once per app under `apps/{id}/assets/{sha256}`. The driver changes them through `app_edit` (write, find/replace edit, promote a session file, remove), all in one atomic version, and reads one at a time through `app_read`. They are served from `GET /ui-frames/{ticket}/{*path}` through a new `FrameSource::open_asset` default method, with range support, open CORS for the sandbox's opaque origin, and a per-frame policy scoped to the frame's own prefix. On desktop the app frame moves to a new `vizier-app://` scheme that serves nothing but app frames. Reply pages are unchanged.

## Technical Context

**Language/Version**: Rust 2024 (workspace toolchain), TypeScript (WebUI kit and transport)

**Primary Dependencies**: existing only: `mime_guess`, `sha2`, `axum`, `tauri` 2 (custom URI scheme), the blob store's streaming API

**Storage**: SQLite (`app_version.manifest` JSON, no schema change); the blob store under `apps/{app_id}/assets/`

**Testing**: `cargo test -p vizier-core --features subapp` (unit: paths, types, asset ops); `cargo test -p vizier-core --features subapp --test dummyplug_e2e apps` (driver tools); `cargo test -p vizier-http --test apps` and `--test ui_frames` (routes, headers, policy); `just web-check` (kit and transport); end-to-end: dummyplug steps in [quickstart.md](quickstart.md), including desktop steps in `just app-dev`

**Target Platform**: the desktop app (Windows WebView2, macOS WKWebView, Linux WebKitGTK) and its web access in a browser; apps do not exist on the server

**Project Type**: engine library + HTTP crate + desktop shell + WebUI

**Performance Goals**: an asset is streamed from the blob store, never buffered whole; promoting a file never sends its bytes through the model; an edit that changes one asset writes one blob

**Constraints**: no limits (spec FR-006); sandbox unchanged apart from loading the frame's own prefix (FR-022); no network fetch or build on Vizier's side (FR-015)

**Scale/Scope**: an app version may hold hundreds of assets (a build output) of any size

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Gate | Status | Note |
|---|---|---|
| I. Lean by default | ✅ | No new crate, table, column or flag; one new module (`apps/assets.rs`), one trait method with a default, one route, one scheme handler |
| II. Trait-based extensibility | ✅ | Assets are served through `FrameSource::open_asset` (default `None`), so the route never branches on page kind; asset operations are one enum applied in one place |
| III. Self-contained | ✅ | Bytes live in the existing blob store; nothing is fetched at run time; apps work offline (SC-001) |
| IV. Portability | ✅ | Platform URL forms of the scheme are Tauri's `convertFileSrc`; paths are validated platform-neutrally |
| V. Errors & observability | ✅ | Tool refusals are `status` results as today; service code returns `anyhow`/`crate::Result` as `apps/` does; `tracing` only |
| Lint hygiene | ✅ planned | Zero clippy warnings in both workspaces; `just web-check` |
| Comments carry the why | ✅ planned | `///` on `AssetOp` and the new `AppReadInput` fields are model-facing copy |
| e2e through dummyplug | ✅ | [quickstart.md](quickstart.md) scripts every story; (T) steps automated |
| Design before UI code | ✅ n/a | No screen, component or visual change; stated in the spec |
| Feature flags / CI paths | ✅ n/a | Inside `subapp`; no new flag or role |
| Manual verification (runtime-affecting) | ✅ planned | Desktop scheme and policy checked in `just app-dev` on each OS available, and over web access (quickstart §6) |
| Compatibility code (#82) | ✅ n/a | The new manifest field defaults to empty; no migration, shim or alias |

**Post-design re-check**: unchanged; the design added no dependency, branch-on-kind or shape change.

## Project Structure

### Documentation (this feature)

```text
specs/073-app-assets/
├── plan.md              # This file
├── research.md          # Decisions R1–R15
├── data-model.md        # Asset, AssetRef, AssetOp, manifest change
├── quickstart.md        # dummyplug and desktop checks
├── contracts/
│   ├── app-tools.md     # app_edit `assets`, app_read `path` / `assets`
│   └── frame-assets.md  # asset route, desktop scheme, headers, policy, transport
└── tasks.md             # /speckit-tasks (not created here)
```

### Source Code (repository root)

```text
crates/vizier-core/
├── src/apps/
│   ├── assets.rs            # NEW: AssetRef, AssetOp, clean_path, media_type, is_text,
│   │                        #      apply ops to a map, promote (stream hash + copy), read
│   ├── manifest.rs          # Manifest.assets (serde default, hidden from the manifest read)
│   ├── service.rs           # Change.assets_written, asset_key, Apps::asset(ticket, path)
│   ├── tools.rs             # AppEditInput.assets, AppReadInput.path + ReadPart::Assets
│   ├── frame.rs             # FrameSource::open_asset for Apps; ticket path with trailing /
│   ├── turn.rs / context.rs # `## App state` asset count and size
│   └── mod.rs
├── src/ui_pages/frame_source.rs  # open_asset default method, FrameAsset
├── src/service/apps.rs           # frame_ticket path `/ui-frames/{ticket}/`
├── src/service/ui_pages.rs       # frame_asset(s, ticket, path) over frame_sources
├── assets/app-kit/GUIDE.md       # `## Assets` section
└── tests/dummyplug_e2e.rs        # apps_assets*

crates/vizier-http/
├── src/ui_frame.rs               # app_frame_csp(prefix)
├── src/api/v1/mod.rs             # route /ui-frames/{ticket}/{*path} (public)
├── src/api/v1/agents/ui_pages.rs # ui_frame_asset handler; app frames get the app policy
└── tests/{apps.rs,ui_frames.rs}

app/src-tauri/
├── src/shell.rs                  # register `vizier-app`
├── src/ipc.rs                    # app_frame(engine, path, range): /{ticket}/… only
└── tauri.conf.json               # frame-src vizier-app

webui/app/
├── api/transport/{common,http,tauri,index}.ts  # appFrameUrl(path)
├── kit/runtime.ts                # capture-phase resource load errors
└── screens/apps/…                # app frame uses appFrameUrl; reload on runtime restart

docs/architecture/apps.md         # assets, the scheme, the policy
docs/src/configuration/apps.md    # user docs: what assets let an app do
```

**Structure Decision**: engine logic in `vizier-core/src/apps/assets.rs` (new code goes in core); the route in `vizier-http`; the scheme in the desktop shell; the transport seam stays the only place that builds frame URLs (`boundary.test.ts`).

## Delivery order

1. **Spike** (research R11): path-scoped policy in a sandboxed frame on WebView2, WKWebView, WebKitGTK and Chrome. Decides between the path source everywhere and the `'self'` fallback on the scheme.
2. **Core model**: `assets.rs` (paths, types, ops), `Manifest.assets`, blob key, `Change` carrying assets; unit tests.
3. **Driver tools**: `app_edit` `assets`, `app_read` `path`/`assets`/diff; `## App state`; dummyplug e2e (User Stories 1–3).
4. **Serving**: `FrameSource::open_asset`, `/ui-frames/{ticket}/{*path}`, headers, app policy, ticket path with `/`; HTTP tests (User Story 4, web access).
5. **Desktop**: `vizier-app` scheme, `tauri.conf.json`, `appFrameUrl`, reload on restart (User Story 5 counterpart in the window).
6. **Kit**: resource load errors reported; `GUIDE.md` `## Assets`.
7. **Docs and checks**: architecture and user docs, clippy in both workspaces, `just web-check`, quickstart run.

## Complexity Tracking

No constitution violations to justify.
