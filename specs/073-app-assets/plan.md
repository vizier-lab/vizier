# Implementation Plan: App Assets and Staged Edits

**Branch**: `073-app-assets` | **Date**: 2026-12-05 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/073-app-assets/spec.md`

## Summary

Give each app version **assets**: files besides its page that the page loads by relative address, so an app can be a small web project using any library or media. A version's assets are a map in its manifest (`path → sha256, media type, size`), with bytes stored once per app under `apps/{id}/assets/{sha256}`. `app_edit` is retired and split into small tools that **stage** one kind of change each (`app_write`, `app_patch`, `app_promote`, `app_remove`, `app_manifest`, `app_migrate`, `app_details`) into one persisted staged change per app (`app_staged` table); `app_save` turns it into one version through the existing save path, and `app_discard` drops it. The page is the file `index.html` (stored as today). `app_read` reads the staged state, one file by path, the file list and the staged summary. Files are served from `GET /ui-frames/{ticket}/{*path}` through a new `FrameSource::open_asset` default method, with range support, open CORS for the sandbox's opaque origin, and a per-frame policy scoped to the frame's own prefix. On desktop the app frame moves to a new `vizier-app://` scheme that serves nothing but app frames. Reply pages are unchanged.

## Technical Context

**Language/Version**: Rust 2024 (workspace toolchain), TypeScript (WebUI kit and transport)

**Primary Dependencies**: existing only: `mime_guess`, `sha2`, `axum`, `tauri` 2 (custom URI scheme), the blob store's streaming API

**Storage**: SQLite (`app_version.manifest` JSON for the file map; one new table `app_staged`); the blob store under `apps/{app_id}/assets/`

**Testing**: `cargo test -p vizier-core --features subapp` (unit: paths, types, asset ops); `cargo test -p vizier-core --features subapp --test dummyplug_e2e apps` (driver tools); `cargo test -p vizier-http --test apps` and `--test ui_frames` (routes, headers, policy); `just web-check` (kit and transport); end-to-end: dummyplug steps in [quickstart.md](quickstart.md), including desktop steps in `just app-dev`

**Target Platform**: the desktop app (Windows WebView2, macOS WKWebView, Linux WebKitGTK) and its web access in a browser; apps do not exist on the server

**Project Type**: engine library + HTTP crate + desktop shell + WebUI

**Performance Goals**: an asset is streamed from the blob store, never buffered whole; promoting a file never sends its bytes through the model; an edit that changes one asset writes one blob

**Constraints**: no limits (spec FR-006); sandbox unchanged apart from loading the frame's own prefix (FR-030); no network fetch or build on Vizier's side (FR-022)

**Scale/Scope**: an app version may hold hundreds of assets (a build output) of any size

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Gate | Status | Note |
|---|---|---|
| I. Lean by default | ✅ | No new crate or flag; one table (`app_staged`, one row per app: the whole staging state), one module (`apps/assets.rs`) plus the staging tools, one trait method with a default, one route, one scheme handler |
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
| Compatibility code (#82) | ✅ n/a | The new manifest field defaults to empty; `app_staged` is a new table (`IF NOT EXISTS`), not a migration of old data; `app_edit` is retired through `RETIRED_TOOL_NAMES`, the standard path |
| Adding tools (CLAUDE.md) | ✅ planned | Each new tool in `ToolCategory::Apps`, in the `every_tool_is_in_its_category` table, registered in `AppSource`; none in `DREAM_TOOL_NAMES`; `///` docs on inputs are model-facing |

**Post-design re-check**: unchanged; the design added no dependency, branch-on-kind or shape change.

## Project Structure

### Documentation (this feature)

```text
specs/073-app-assets/
├── plan.md              # This file
├── research.md          # Decisions R1–R19
├── data-model.md        # AssetRef, app_staged, manifest change
├── quickstart.md        # dummyplug and desktop checks
├── contracts/
│   ├── app-tools.md     # staging tools, app_save, app_discard, app_read
│   └── frame-assets.md  # asset route, desktop scheme, headers, policy, transport
└── tasks.md             # /speckit-tasks (not created here)
```

### Source Code (repository root)

```text
crates/vizier-core/
├── src/apps/
│   ├── assets.rs            # NEW: AssetRef, clean_path, media_type, is_text, file view
│   │                        #      (index.html + assets), promote (stream hash + copy)
│   ├── staged.rs            # NEW: Staged (load or start from latest, apply one change,
│   │                        #      summary), per-app mutex, Change from staged
│   ├── manifest.rs          # Manifest.assets; APP_CHANGE_TOOLS replaces the app_edit check
│   ├── service.rs           # asset_key, save clears staged, Apps::asset(ticket, path)
│   ├── tools.rs             # app_edit removed; app_read path/files/staged
│   ├── stage_tools.rs       # NEW: app_write, app_patch, app_promote, app_remove,
│   │                        #      app_manifest, app_migrate, app_details, app_save, app_discard
│   ├── source.rs            # offer the new tools; guide hook on app_save; locked offers
│   ├── frame.rs             # FrameSource::open_asset for Apps; ticket path with trailing /
│   ├── turn.rs / context.rs # `## App state` asset count and size
│   └── mod.rs
├── src/storage/app.rs, storage/sqlite/app.rs  # app_staged table; get/put/clear_staged;
│                                              # add_app_version also clears staged
├── src/agents/tools/mod.rs       # RETIRED_TOOL_NAMES += app_edit; category table
├── src/agents/agent/system_prompt/app.rs  # name the new tools, staged line
├── src/ui_pages/frame_source.rs  # open_asset default method, FrameAsset
├── src/service/apps.rs           # frame_ticket path `/ui-frames/{ticket}/`
├── src/service/ui_pages.rs       # frame_asset(s, ticket, path) over frame_sources
├── assets/app-kit/GUIDE.md       # rewritten: staging and saving, `## Files`
└── tests/dummyplug_e2e.rs        # apps_* updated to the new tools; apps_staged*, apps_files*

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
2. **Core model**: `assets.rs` (paths, types, file view), `Manifest.assets`, blob key; `app_staged` storage and `staged.rs`; save clears staged; unit tests.
3. **Driver tools**: the staging tools, `app_save`, `app_discard`, `app_read` extensions, `app_edit` retired, system prompt and `## App state`; existing `apps_*` e2e tests moved to the new tools; new e2e for staging and files (User Stories 1–4).
4. **Serving**: `FrameSource::open_asset`, `/ui-frames/{ticket}/{*path}`, headers, app policy, ticket path with `/`; HTTP tests (User Stories 5 and 6).
5. **Desktop**: `vizier-app` scheme, `tauri.conf.json`, `appFrameUrl`, reload on restart (FR-027, FR-028).
6. **Kit and guide**: resource load errors reported; `GUIDE.md` rewritten around the new tools.
7. **Docs and checks**: architecture and user docs, clippy in both workspaces, `just web-check`, quickstart run.

## Complexity Tracking

No constitution violations to justify.
