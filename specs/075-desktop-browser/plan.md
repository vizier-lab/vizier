# Implementation Plan: Desktop Browser

**Branch**: `075-desktop-browser` | **Date**: 2026-12-07 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/075-desktop-browser/spec.md`; trials in `trials.md`

## Summary

In the desktop app, each agent gets a browser of its own: a hidden webview window, driven by a script injected into its pages and watched live in a card under the activity trail. The browser's tools are **client tools** that the desktop WebUI declares only for agents with the Web browser addon switched on. So the engine offers them only in a live chat from the desktop app's own window, and nowhere else. The WebUI answers each call by asking the app (Tauri IPC through the transport seam).

To hand pictures and downloads back the way a person's upload arrives, the client tool protocol gains an optional `files` list on a result. The engine checks the named uploads, stores them as conversation files through the existing tool-attachment path, and shows images marked `see` to the model through the existing loaded-image path. Everything else is new code in `app/src-tauri/src/browser/`, the desktop WebUI's `browser` registration, and two design components.

## Technical Context

**Language/Version**: Rust (workspace toolchain, cargo 1.99) for the engine, HTTP and the desktop app; TypeScript + React for `webui/` and `design/`; plain JavaScript for the injected page driver.

**Primary Dependencies**:
- Tauri 2.12.5 / wry 0.57.1: `WebviewWindowBuilder`, `eval_with_callback`, `with_webview`, `data_directory`, `on_navigation`, `on_download`, `Channel`.
- `webview2-com` 0.39 on Windows; `webkit2gtk`, `gio` and `cairo-rs` (`png`) on Linux; `objc2-web-kit` on macOS. All are already in `app/Cargo.lock` through wry.
- `happy-dom`: a new WebUI dev dependency, for driver tests only (research R15).

**Storage**:
- No new tables. Conversation files reuse `session_file` and the blob store.
- Hand-off state reuses `client_tool_call.state`. Page records are the calls' saved results.
- Per-agent browser profiles live in `<workspace>/.runtime/browser/<agent_id>/`; downloads are staged in `<workspace>/.runtime/browser-downloads/`.
- One integration kind, `web_browser`, registered by the desktop app (`RuntimeOptions::addons`); no config field, no migration.

**Testing**: `cargo test -p vizier-core`, `cargo test -p vizier-http`, `cd app && cargo test`, `just web-check`, `node scripts/client-tools-e2e.mjs`. End-to-end: the dummyplug steps in `quickstart.md`, in the desktop app for the browser and against a running binary for files in client tool results.

**Target Platform**: The desktop app on Windows 10/11 (WebView2), macOS 11+ (WKWebView) and Linux (WebKitGTK 4.1). The server edition is unchanged, apart from the protocol addition.

**Project Type**: The desktop app (Tauri) plus web UI, over the existing engine.

**Performance Goals**:
- The card reflects a change within 1 s (SC-002); live frames run at 2–6 per second while the page changes.
- A picture takes under 100 ms (trial: 47–78 ms, debug build).
- Take over and hand back each take under 2 s (SC-004).

**Constraints**:
- No new engine rule for where tools are offered: client tools decide.
- Live frames are never stored.
- Agent pages get no Tauri capability, and app commands refuse `browser-*` webviews.
- Platform code sits behind one trait (Principle IV).

**Scale/Scope**:
- At most 4 open browsers, an idle close after 10 minutes, and 9 browser tools.
- At most 10 files per client tool result, each within the upload size limit.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Gate | Status | How |
|---|---|---|
| I. Lean by default | Pass | No engine abstraction for browsers. The engine change is one optional protocol field reusing two existing paths (research R8). One new dev-only dependency, justified in R15. |
| II. Trait-based extensibility | Pass | Platform pictures sit behind `PagePicture`, one implementation per OS (R6). Browser tools are client tool registrations, with no dispatch branching on a tool kind. The engine change applies to every client tool, not to browser names. |
| III. Self-contained default | Pass | Each OS's own webview; nothing downloaded or installed. |
| IV. Portability | Pass | OS specifics are only in `picture/{windows,macos,linux}.rs`. Paths go through the workspace and `.runtime`. |
| V. Unified errors and observability | Pass | App code returns its existing error type; engine and HTTP changes use `crate::Result` / `client_error`. `tracing` only. |
| Feature flags | Pass | There is no optional engine capability to flag. The protocol field is always on and doesn't change any existing shape (it is additive and optional). |
| Design before UI code | Pass (pending build order) | The card was mocked up and approved on 2026-12-07. `BrowserCard` and `BrowserPages` are built in `design/` with stories before `webui/` uses them. |
| End-to-end via dummyplug | Pass | `quickstart.md` scripts dummyplug steps for both the files in client tool results and the browser tools in the desktop app. |
| Lint hygiene | Planned | Zero clippy warnings in the root and `app/` workspaces; `just web-check` clean; no new token-lint findings. |
| Matching submodule branches | Action | Run `just checkout 075-desktop-browser` so `landing` and `dummyplug` carry the branch (the hook made it in the workspace only). |
| No local design paths in project files | **Action** | `spec.md` names `design/mockups/browser-card.html`, which is untracked. Either commit the mockup with the feature, or drop the path from the spec and keep "approved mockup, reviewed 2026-12-07". |

**Post-design re-check (after Phase 1)**: unchanged. The design adds no tables, no engine traits and no flags. One open spec alignment (research R8, FR-035 caller ownership) is carried to the user. It doesn't block the gates.

## Project Structure

### Documentation (this feature)

```text
specs/075-desktop-browser/
├── spec.md
├── trials.md              # Windows trials, 2026-12-07
├── plan.md                # This file
├── research.md            # Phase 0
├── data-model.md          # Phase 1
├── quickstart.md          # Phase 1: dummyplug and desktop checks
├── contracts/
│   ├── browser-tools.md       # the nine client tools the desktop WebUI declares
│   ├── client-tool-files.md   # files on a client_tool_result (protocol addition)
│   └── app-ipc.md             # the desktop app's browser commands and frames
└── tasks.md               # Phase 2 (/speckit-tasks)
```

### Source Code (repository root)

```text
crates/vizier-core/src/
├── schema/agent.rs                    # AgentToolsConfig.browser: ToolConfig<()>
└── agents/client/
    ├── connection.rs                  # ClientAnswer::Ok { result, files }
    └── mod.rs                         # round_trip: files → attachments; ClientSource::call: see → loaded_images

crates/vizier-core/src/agents/agent/mod.rs   # a client file keeps its upload id (no blob copy)

crates/vizier-http/src/api/v1/agents/channel.rs   # client_tool_result: async, `files` validation, invalid_file
crates/vizier-http/src/topic.rs                   # awaits the now-async client_tool_result

app/src-tauri/
├── assets/browser/driver.js           # injected page driver (refs, actions, change reports, waits)
├── src/browser/
│   ├── mod.rs                         # BrowserManager: browsers per conversation, cap, idle, profiles
│   ├── page.rs                        # eval wrapper, call ids, park-and-poll
│   ├── tools.rs                       # one function per browser tool, results per contracts/browser-tools.md
│   ├── live.rs                        # watch channels, frame loop
│   ├── handoff.rs                     # take over, hand back, window show/hide
│   ├── downloads.rs                   # on_download staging
│   ├── guard.rs                       # navigation refusals, `browser-*` invoke guard
│   └── picture/{mod,windows,macos,linux}.rs   # PagePicture trait + per-OS shims
├── src/lib.rs                         # registers browser commands and the invoke guard
├── tests/browser-site/                # static pages for quickstart C–E (form, results, sign-in, download, inject, escape)
└── Cargo.toml                         # per-target deps already in the lock

webui/app/
├── api/transport/{common,tauri,http}.ts   # transport.desktop.browser.* (desktop only; http: absent)
├── lib/clientTools.ts                     # `offered(agentId)`, under-the-trail placement, result files
├── lib/clientTools/browser.ts             # the `browser` registrations (isDesktop)
├── lib/browser/                           # card state from calls, page records, live store
│   └── driver.test.ts                     # driver unit tests (happy-dom)
├── screens/chat/MessageList.tsx           # draws trail-placed client calls under their trail block
└── screens/integrations/, routes/integrations-addons.tsx  # Forget sign-ins (desktop only)

design/src/components/
├── BrowserCard/                       # Working / Needs you / You are driving / Closed, + stories
└── BrowserPages/                      # the closed card's page strip, + stories

docs/
├── architecture/desktop.md, tools.md  # browser section; files on client tool results
├── src/api-integration/client-tools.md   # protocol: `files`, `invalid_file`
└── src/…                              # user page: the desktop browser

scripts/client-tools-e2e.mjs           # files case
```

**Structure decision**:
- The browser itself is app code (`app/src-tauri/src/browser/`) plus a WebUI client-tool registration.
- The engine and HTTP get only the protocol addition and the agent switch.
- UI components go to `design/` first.

## Build order

1. **Protocol: files on client tool results.** Engine, HTTP, protocol docs, e2e case. This is independently useful, and nothing depends on the browser.
2. **The addon.** The `web_browser` kind, and Forget sign-ins in its settings (wired in step 4).
3. **App browser core.** Manager, driver, page eval, tools, guard and pictures for all three OSes. Unit-tested in the app crate and with the driver's tests.
4. **IPC and WebUI registrations.** Transport methods, `browser` client tools, files on results, hand-off state and events.
5. **Design components** (`BrowserCard`, `BrowserPages`) with stories, from the approved mockup, then the WebUI card under the trail with live frames.
6. **Downloads, tabs, limits and idle close.**
7. **Docs, quickstart run, lint.**

## Complexity Tracking

No constitution violations to justify.
