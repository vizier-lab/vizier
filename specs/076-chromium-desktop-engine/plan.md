# Implementation Plan: Chromium Desktop Engine

**Branch**: `076-chromium-desktop-engine` | **Date**: 2026-12-09 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/076-chromium-desktop-engine/spec.md`

## Summary

The desktop app moves from Tauri 2 (wry: WKWebView, WebKitGTK, WebView2) to Tauri 3 with its Chromium runtime (`tauri-runtime-cef`), so the interface and the agent's browser run on one bundled Chromium everywhere. That half is mostly dependency, entry-point and packaging work.

The other half is the larger one: the agent's browser (spec 075) is rebuilt on the DevTools Protocol, which the runtime exposes in-process per webview with no port.

| Removed | Replaced by |
|---|---|
| `assets/browser/driver.js` and `page.rs`'s `eval_with_callback` | `browser/cdp.rs`, a CDP session per window (R3) |
| The page outline built by the script | The accessibility tree, including frames and shadow roots (R4) |
| Synthetic page events | Trusted `Input.*` events (R5) |
| Script-guessed settling | Lifecycle, network and layout events (R6) |
| The 150 ms screenshot loop in `live.rs` | `Page.startScreencast`, pushed on paint with back-pressure (R7) |
| `picture/{windows,macos,linux}.rs` | `Page.captureScreenshot` (R8) |
| `sound.rs`'s three platform branches | CEF's own mute (R8) |
| The macOS data-store branch | Per-agent profiles under CEF's cache root (R10) |

The nine tools the model sees keep their names, inputs and results.

## Technical Context

**Language/Version**: Rust 1.95+ (the runtime's `rust-version`) for the app; TypeScript + React for `webui/` and `design/`.

**Primary Dependencies**:
- Tauri `=3.0.0-alpha.6` and `tauri-runtime-cef` `=3.0.0-alpha.7` (CEF 154.5.0), feature `unstable`.
- The seven `tauri-plugin-*` at their v3 alphas.
- `@tauri-apps/api` `3.0.0-alpha.3` and `@tauri-apps/plugin-notification` v3 alpha.
- **Removed**: wry, `webview2-com`, `webkit2gtk`, `gio`, `cairo-rs`, `objc2*` and the `windows` crate's browser features.
- **No new dependency** for CDP: messages are `serde_json` over the runtime's API.

**Storage**:
- **No change to the database.**
- **Agent profiles** move to `<OS app cache>/rs.vizier.app/cef/agents/<workspace key>/<agent id>/` (R10).
- **One-time notices** go in `<workspace>/.runtime/notices.json` (R11).
- **Old profiles**: `<workspace>/.runtime/browser/` is deleted once (R11).

**Testing**:
- `cd app && cargo test`, `cd app && cargo clippy --all-targets`, `just web-check`, `just app-test`.
- **End-to-end**: the dummyplug steps in `quickstart.md`, in the desktop app on macOS, Linux and Windows.
- **Engine checks**: four new site fixtures (R16) and the T1–T4 trials (R15).

**Target Platform**:
- The desktop app on macOS 11+ (arm64 and x86_64, as separate `.dmg`s), Linux x86_64 and arm64 (AppImage, GTK 4) and Windows 10/11 x64 (NSIS).
- The minimum OS versions follow CEF 154 and are confirmed in T3.

**Project Type**: Desktop app (Tauri) over the existing engine; no engine or server change.

**Performance Goals**:
- **Live card**: at least 24 frames a second while the page changes, each change visible within 200 ms, and no frames while it is still (SC-004).
- **Start-up**: a cold start no slower than the 2026-12 WebKit build on the same machine (SC-005).

**Constraints**:
- CDP is never reachable from outside the process (`RemoteDebugging::Disabled`).
- Password fields are refused in Rust, before any input is sent.
- Agent pages keep no capability, and app commands still refuse `browser-*` webviews (075).
- Frames are never stored.

**Scale/Scope**:
- 075's limits are unchanged: 4 browsers, 8 tabs, 10 idle minutes, 9 tools.
- About 2,000 lines of `app/src-tauri/src/browser/` are reworked; `driver.js` (436 lines) and `picture/` (223 lines) are deleted.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Gate | Status | How |
|---|---|---|
| I. Lean by default | Pass | The change removes more than it adds: the driver script, the picture trait with its three implementations, three mute branches and five platform crates. CDP needs no new crate. |
| II. Trait-based extensibility | Pass | No new dispatch. The `PagePicture` trait goes because there is now exactly one implementation (Principle I: no trait for a single case). |
| III. Self-contained default | Pass | Chromium ships inside the app. Nothing is downloaded at run time; the 1 GB CEF download is a build-time cache. |
| IV. Portability | Pass | Browser code has no `cfg(target_os)` left, apart from `sandbox::state()`, which reads platform facts in one function. Packaging differences stay in `tauri.conf.json` and `release.yml`. |
| V. Unified errors and observability | Pass | `cdp.rs` errors use the app's existing error type; logging is `tracing` only. The runtime's `log` output is bridged as the app does today. |
| Feature flags | Pass | Nothing optional: the app has one engine. The server's flags are untouched. |
| Design before UI code | **Action** | Two small new UI pieces: the one-time "sign in again" notice and the "browser runs without a sandbox" notice. Both are banners from existing components, mocked up before they are built. A startup error reuses the existing `failed` state screen. If trial T1 fails, take over in the card is a new design and **a spec change**; it is not built without a mockup and the person's approval. |
| End-to-end via dummyplug | Pass | `quickstart.md` drives the nine tools through dummyplug against the fixture site, on each platform. |
| Lint hygiene | Planned | Zero clippy warnings in `app/`, including the advisory groups; `just web-check` clean; no new token-lint findings. |
| Compatibility code tracked in #82 | **Action** | The one-time cleanup of WebKit profiles and data stores (R11) is a temporary migration: add a checklist entry to #82. |
| Matching submodule branches | **Action** | Run `just checkout 076-chromium-desktop-engine`, because the hook made the branch in the workspace only. |

**Post-design re-check (after Phase 1)**: unchanged. One risk is carried forward: trial T1 decides whether take over can stay the browser's own window. Everything else is settled by reading the runtime's source.

## Project Structure

### Documentation (this feature)

```text
specs/076-chromium-desktop-engine/
├── spec.md
├── plan.md              # This file
├── research.md          # Phase 0 (R1–R16, trials T1–T4)
├── data-model.md        # Phase 1
├── quickstart.md        # Phase 1: dummyplug and engine checks
├── contracts/
│   ├── cdp-session.md   # The CDP session in the app: calls, events, limits
│   ├── tool-mapping.md  # Each browser tool → CDP, and what stays identical for the model
│   └── live-frames.md   # The frame channel between app and card
└── checklists/requirements.md
```

### Source Code

```text
app/
├── package.json                      # @tauri-apps/cli v3 alpha
└── src-tauri/
    ├── Cargo.toml                    # tauri 3 + tauri-runtime-cef; wry and platform crates out
    ├── tauri.conf.json               # v3 schema; CSP tidy (R12); per-arch macOS bundles
    ├── capabilities/                 # v3 permission names
    ├── src/
    │   ├── main.rs                   # #[cef_entry_point]
    │   ├── shell.rs                  # .runtime(Cef::default()...): root cache, sandbox, switches
    │   ├── sandbox.rs                # NEW: sandbox state for the one-time notice
    │   ├── notices.rs                # NEW: .runtime/notices.json, plus the one-time profile cleanup
    │   └── browser/
    │       ├── cdp.rs                # NEW: session, id allocation, results, events, frame sessions
    │       ├── outline.rs            # NEW: AX tree → outline + refs; password rule
    │       ├── input.rs              # NEW: click / type / scroll / select via Input.*
    │       ├── settle.rs             # NEW: lifecycle + network + layout settling
    │       ├── page.rs               # becomes thin: open/go/state over cdp
    │       ├── live.rs               # screencast instead of the picture loop
    │       ├── sound.rs              # one call, no cfg
    │       ├── manager.rs            # profiles under the CEF root; Cdp per window; no data_store
    │       ├── picture/              # DELETED
    │       └── (addon, commands, downloads, guard, handoff, tools, mod: small edits)
    ├── assets/browser/driver.js      # DELETED
    └── tests/browser-site/           # + trusted.html, frame.html, shadow.html, late.html
webui/
├── package.json                      # @tauri-apps/* v3 alpha
└── app/
    ├── api/transport/tauri.ts        # v3 API imports (only file importing @tauri-apps)
    ├── lib/browser/live.ts           # draws pushed JPEG frames; acks are app-side
    ├── stores/appearance.ts          # view transitions back on in the desktop window
    └── (notices: the two one-time banners)
design/src/                           # a story for each notice banner variant, if a new variant is needed
.github/workflows/{ci.yml,release.yml}  # CEF cache, GTK 4, per-arch dmg, latest.json entries
Justfile, README                      # prerequisites (CMake + Ninja on macOS, GTK 4 on Linux)
docs/architecture/desktop.md          # the agent's browser section rewritten for CDP
```

**Structure Decision**: Everything stays inside the desktop app's own workspace (`app/`) plus its WebUI transport and the release workflow. No crate of the root workspace changes, so `cargo test --workspace` and the server's builds are unaffected.

## Phases

1. **Trials (T1–T4)**: a throwaway branch of the app on Tauri 3 + CEF, run on all three platforms. T1 decides R7 and R8; if it fails, stop and take the spec change to the person.
2. **Engine switch**: Tauri 3, the plugins, the entry point, `Cef` settings, the WebUI's `@tauri-apps` imports, CSP, packaging and CI. The 075 browser is temporarily off behind the addon while it is reworked.
3. **CDP browser**: `cdp.rs`, then outline, input, settle, screenshot, mute and downloads, then the screencast card, then profiles.
4. **Update path**: the one-time cleanup, the notices (after mockups), the sandbox state.
5. **Clean-up and parity**: the WebKit workarounds (R13), the visual parity run (SC-001), docs and the #82 entry.

## Complexity Tracking

No constitution violations.
