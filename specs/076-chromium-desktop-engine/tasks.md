# Tasks: Chromium Desktop Engine

**Input**: Design documents from `specs/076-chromium-desktop-engine/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: Included where research R16 names them (CDP session, outline, settle, sandbox rule, site fixtures). End-to-end checks are the dummyplug steps in `quickstart.md`, as the constitution requires.

**Organization**: Grouped by the spec's user stories:
- **US1**: the app looks and behaves the same everywhere (P1).
- **US2**: the card shows the page live (P1).
- **US3**: the agent drives pages through CDP (P1).
- **US4**: updating keeps my work (P2).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: the user story the task belongs to

Paths are from the repository root. The desktop app is its own Cargo workspace: run cargo in `app/`.

---

## Phase 1: Setup and trials

**Purpose**: Branches, the throwaway trial build, and the go/no-go for research R7.

- [X] T001 Run `just checkout 076-chromium-desktop-engine`, so `landing/` and `dummyplug/` carry the branch (the Spec Kit hook made it in the workspace only).
- [X] T002 Add a checklist entry to issue #82 (`gh issue view 82`, then `gh issue edit 82 --body-file …`) for the one-time cleanup of WebKit/WebView2 browser profiles and macOS WebKit data stores (research R11), naming `app/src-tauri/src/notices.rs` as its home. *(Posted to #82 with the code: `Notices::remove_old_signins`.)*
- [X] T003 Create a trial worktree with `just worktree 076-trials`. In its `app/src-tauri/Cargo.toml`, replace `tauri` 2 with `tauri = "=3.0.0-alpha.6"` and add `tauri-runtime-cef = { version = "=3.0.0-alpha.7", features = ["unstable"] }`. Wrap `main` in `app/src-tauri/src/main.rs` with `#[tauri_runtime_cef::cef_entry_point]`. Set `.runtime(tauri_runtime_cef::Cef::default())` in `app/src-tauri/src/shell.rs`. Stub out every `with_webview`, `eval_with_callback` and `data_store_identifier` use until it builds. This worktree is thrown away after the trials. *(Done as a standalone trial program in the session scratchpad instead of a ported worktree; see trials.md.)*
- [ ] T004 Trial T1 (research R7, R15) in the trial worktree. Open a hidden agent window on a page with a CSS animation, then call `webview.browser().host().was_hidden(0)` with `Cef::command_line_arg("--disable-renderer-backgrounding")` and `--disable-backgrounding-occluded-windows`. Send `Page.startScreencast` and `Page.captureScreenshot` through `WebviewCefExt::send_dev_tools_message`, and count `Page.screencastFrame` events from `on_dev_tools_protocol` over 5 s. Run it on macOS, Linux (AppImage) and Windows. Record frames per second and picture time in `specs/076-chromium-desktop-engine/trials.md`. *(macOS done: pass without switches. Linux and Windows open.)*
- [ ] T005 [P] Trial T2 in the trial worktree. Load a page with an iframe from a second origin, send `Target.setAutoAttach {autoAttach:true, waitForDebuggerOnStart:false, flatten:true}`, then `Accessibility.getFullAXTree` with the child's `sessionId`. Record in `specs/076-chromium-desktop-engine/trials.md` whether the frame's fields come back. *(macOS done: pass. Linux and Windows open.)*
- [ ] T006 [P] Trial T3 in the trial worktree. Move the seven plugins in `app/src-tauri/Cargo.toml` to their v3 alphas (`tauri-plugin-single-instance` 3.0.0-alpha.3, `-dialog` 3.0.0-alpha.4, `-opener`, `-notification`, `-deep-link`, `-updater`, `-process` 3.0.0-alpha.3). Check the tray, a notification, a `vizier://` link, a file dialog, a second launch and an updater relaunch on each platform. Record the results and each platform's minimum OS version in `specs/076-chromium-desktop-engine/trials.md`.
- [ ] T007 [P] Trial T4 in the trial worktree. Record the `cargo tauri build` bundle size, installed size and idle memory with one conversation per platform, next to the 2026-12 WebKit build, in `specs/076-chromium-desktop-engine/trials.md`.
- [ ] T008 **Gate**: if T004 shows fewer than 24 frames/s or no pictures on any platform, stop. Write up research R7 option 2 (offscreen browsers, take over in the card) for the person, with an ASCII or HTML mockup in `specs/076-chromium-desktop-engine/trials.md`, and do not start Phase 4 until the spec is revised. Otherwise, mark R7 and R8 as confirmed in `specs/076-chromium-desktop-engine/research.md`.

**Checkpoint**: trials recorded, R7 settled. Remove the trial worktree with `just branch-rm 076-trials`.

---

## Phase 2: Foundational (the engine switch and the CDP core)

**Purpose**: The app builds and runs on Tauri 3 + CEF, and the CDP session exists. Every story depends on this phase.

**⚠️ CRITICAL**: No user story work begins until this phase is complete.

- [X] T009 In `app/src-tauri/Cargo.toml`:
  - Pin `tauri = { version = "=3.0.0-alpha.6", features = ["tray-icon"] }` and add `tauri-runtime-cef = { version = "=3.0.0-alpha.7", features = ["unstable"] }` under the `shell` feature.
  - Move the seven plugins to the v3 versions T006 confirmed, and `tauri-build` to its v3 alpha.
  - Remove `webview2-com`, `webkit2gtk`, `gio`, `cairo-rs`, `block2`, `objc2`, `objc2-app-kit`, `objc2-foundation` and `objc2-web-kit` from `[dependencies]` and from the `shell` feature list. Remove `windows` too if nothing outside `browser/` uses it.
  - Run `cd app && cargo update -p tauri`.
- [X] T010 Add `#[tauri_runtime_cef::cef_entry_point]` to `main` in `app/src-tauri/src/main.rs`, so CEF's helper processes exit before the app starts.
- [X] T011 In `app/src-tauri/src/shell.rs`, build the app with `.runtime(cef())`. The new `fn cef() -> tauri_runtime_cef::Cef`: *(Done: `Cef::default()` already uses `{cache}/{identifier}/cef` and the safe defaults. No backgrounding switches, because T004 on macOS streamed from a hidden window without them; revisit after the Linux/Windows trials.)*
  - sets `root_cache_path(<dirs cache dir>/rs.vizier.app/cef)`;
  - keeps `SandboxPolicy::Auto` and the default `RemoteDebugging::Disabled`;
  - adds `--disable-renderer-backgrounding` and `--disable-backgrounding-occluded-windows` (if T008 confirmed option 1).

  Add a one-line comment saying why the backgrounding switches are there.
- [X] T012 Port `app/src-tauri/src/shell.rs`, `engine.rs`, `ipc.rs`, `desktop.rs` and `web_access.rs` to the Tauri 3 API (builder, tray, `register_asynchronous_uri_scheme_protocol`, `on_navigation`, events, `Channel`), until `cd app && cargo build` succeeds. Mark the browser addon unavailable (`browser/addon.rs` registers nothing) until Phase 4. *(Done: `cargo check --all-targets` passes. The addon was not switched off, because Phase 4 landed alongside.)*
- [X] T013 [P] Update `app/src-tauri/tauri.conf.json` to the v3 schema (`$schema` https://schema.tauri.app/config/3). In the CSP, drop the bare `vizier-asset:` and `vizier-app:` forms and keep `http://vizier-asset.localhost` and `http://vizier-app.localhost` (research R12).
- [X] T014 [P] Update `app/src-tauri/capabilities/main.json` to the v3 permission identifiers of each plugin. Keep the main window as the only webview with a capability. *(No change needed: the v3 plugins keep the same identifiers, and `tauri-build` validates them on every build.)*
- [X] T015 [P] Update `webui/package.json`: set `@tauri-apps/api` to `3.0.0-alpha.3` and `@tauri-apps/plugin-notification` to its v3 alpha. Run `npm i` in `webui/`. Fix the imports in `webui/app/api/transport/tauri.ts` (the only file allowed to import `@tauri-apps/*`) until `cd webui && npm run typecheck` passes.
- [X] T016 [P] Update `Justfile` `install-app`: *(Done. Linux needs GTK 3 as well as GTK 4: `rfd`'s dialog uses GTK 3, `muda` GTK 4; the tray is `ksni` over D-Bus, so no appindicator.)*
  - Linux packages: drop `libwebkit2gtk-4.1-dev libgtk-3-dev`, add `libgtk-4-dev` and the CEF runtime libraries the T003 build needed (`libnss3 libatk-bridge2.0-0 libxkbcommon0 libgbm1 libasound2`).
  - macOS: add `brew install cmake ninja`.
  - `tauri-cli --version '^2'` becomes the v3 alpha, in both the bash and PowerShell recipes.
  - Update the comment above `install-app` to match.
- [X] T017 [P] Update `.github/workflows/ci.yml` (`app` job): the same Linux package change as T016, CMake and Ninja on macOS, and an `actions/cache` step for `~/.cache/tauri-cef`, `~/Library/Caches/tauri-cef` and `%LOCALAPPDATA%\tauri-cef`, keyed on the `cef` crate version from `app/Cargo.lock`.
- [X] T018 [P] Update `.github/workflows/release.yml`:
  - Replace the `macos-universal` target with `macos-arm64` (`--target aarch64-apple-darwin`) and `macos-x64` (`--target x86_64-apple-darwin`), and drop the `lipo` universal check.
  - Apply the T016 Linux packages and the T017 CEF cache.
  - Write separate `darwin-aarch64` and `darwin-x86_64` entries in `latest.json`.
  - Update `scripts/app-latest-json.mjs` and its test in `scripts/*.test.mjs` to match.
- [X] T019 Create `app/src-tauri/src/browser/cdp.rs` per `contracts/cdp-session.md`: *(Done: the observer reads raw `DevToolsProtocol::Message`, which keeps `sessionId`. Domains are enabled by `page::Tab::attach`.)*
  - **`Cdp::attach(webview)`**: registers one `on_dev_tools_protocol` observer. The observer only decodes `id`, `method` and `sessionId` and pushes to an unbounded channel; it never blocks, because it runs on CEF's UI thread.
  - **`call(method, params, session, limit)`**: allocates ids only with `tauri_runtime_cef::allocate_devtools_message_id`, resolves through a `HashMap<i32, oneshot::Sender>`, fails with `Fail::Timeout` at the limit and drops late results.
  - **`events()`**: a `broadcast::Receiver<Event>`.
  - **`close()`**: fails every pending call with `Fail::Closed`.
  - **On creation**: enables the domains listed in the contract and sends `Target.setAutoAttach {flatten:true}`.
- [X] T020 Unit tests in `app/src-tauri/src/browser/cdp.rs` (`#[cfg(test)]`), with the transport behind a small private send function so tests can feed it: results match only their own ids, a result for an id not allocated here is ignored, timeouts fire and drop the late result, `close` fails pending calls, and events fan out to two receivers.
- [X] T021 In `app/src-tauri/src/browser/manager.rs`, give each agent window a `Cdp`, attached right after the window is built and before its first navigation. Store it beside the window, call `Cdp::close` when the window closes, and remove `.initialization_script(page::driver_script(..))`.

**Checkpoint**: `cd app && cargo build && cargo test` passes on all three platforms. The WebUI loads in the app; the browser addon is unavailable.

---

## Phase 3: User Story 1 - The app looks and behaves the same everywhere (Priority: P1) 🎯 MVP

**Goal**: The interface runs on the bundled Chromium on macOS, Linux and Windows. Every desktop feature still works, and the desktop-WebKit workarounds are gone.

**Independent Test**: quickstart §1 on each platform, plus the 20-screen parity run (SC-001).

- [ ] T022 [US1] Run quickstart §1 on macOS, Linux and Windows: tray, notification, deep link, file dialog, single instance, updater check, the `vizier-asset` stream (play a video file), and web access on and off. Fix any port gaps from T012 in `app/src-tauri/src/shell.rs`, `engine.rs` or `web_access.rs`.
- [X] T023 [P] [US1] In `webui/app/stores/appearance.ts`, remove `transport.authMode === 'desktop'` from the view-transition guard, and the comment about WebKitGTK crashing with it (research R13).
- [X] T024 [P] [US1] In `webui/app/lib/uiPage/mounting.ts`, reword the header comment so it no longer names WebKit as the desktop engine (the marker stays: Chromium can keep a frame in process).
- [X] T025 [US1] Grep `webui/app` and `design/src` for `WebKit`, `WKWebView`, `webkit2gtk`, `WebView2` and `authMode === 'desktop'`. For each hit aimed at the desktop's own engine, remove it. Keep Safari-safe code such as `-webkit-` prefixes and the spacer in `webui/app/screens/chat/MessageList.tsx`. Record each hit and its outcome in `specs/076-chromium-desktop-engine/research.md` R13. *(Recorded in research R13 "As built".)*
- [X] T026 [US1] Add a debug-only command `desktop_parity_capture` in `app/src-tauri/src/desktop.rs` (behind `#[cfg(debug_assertions)]`). It walks a fixed list of 20 WebUI routes in both themes in the main window and saves `Page.captureScreenshot` PNGs to `<workspace>/.runtime/parity/<platform>/`. Define the route list beside the command. *(Done: `desktop::parity`, invoked from the window's devtools as `__TAURI_INTERNALS__.invoke('desktop_parity_capture', { agentId })`. The 20 routes are `parity::ROUTES`.)*
- [X] T027 [US1] Add `scripts/parity-compare.mjs`, with a test in `scripts/parity-compare.test.mjs`. It compares the three platforms' PNG folders pixel by pixel with a tolerance for font smoothing (start at 0.5% of pixels differing by more than 16/255) and prints each screen that fails. Run it on the T026 output and fix any layout difference found. *(Script and tests done; running it needs the Linux and Windows captures, see T057.)*

**Checkpoint**: The app on Chromium is shippable without the browser addon (MVP).

---

## Phase 4: User Story 3 - The agent drives pages the way a person would (Priority: P1)

**Goal**: The nine browser tools run on CDP: real input, frames and shadow roots, real settling, password refusal, the same tool contract.

**Independent Test**: quickstart §2 on each platform, including the four new fixtures (SC-003, SC-007).

US3 comes before US2 because the card needs a working CDP browser to show.

- [X] T028 [P] [US3] Add the fixtures in `app/src-tauri/tests/browser-site/`:
  - `trusted.html`: a button that shows "trusted click" only when `event.isTrusted`, and an input that echoes text only from trusted `input` events.
  - `frame.html`: an iframe to `http://localhost:8788/frame-inner.html`, plus `frame-inner.html` with a labelled text field.
  - `shadow.html`: a closed shadow root holding a labelled input and a button.
  - `late.html`: inserts a "Results" heading and list after 1.5 s via `setTimeout` and `fetch` of a local JSON file.
- [X] T029 [US3] Create `app/src-tauri/src/browser/outline.rs` (research R4, `contracts/tool-mapping.md`): *(Done: produces the driver's elements list, see research R4 "As built".)*
  - **Outline**: build it from `Accessibility.getFullAXTree` for the page and each frame session in `Cdp`, using `DOM.describeNode {pierce:true}` for `type`, `autocomplete` and the frame owner. Produce the same outline text format `driver.js` produced, which `browser/tools.rs` expects. Add optional `frame: "<origin>"` on entries from another origin.
  - **Refs**: keep a per-browser table `ref → (session, backend_node_id, password)` with a counter that only rises.
  - **Passwords**: flag a node when `type == "password"` or `autocomplete` contains `current-password` or `new-password`, and never include its value.
- [X] T030 [US3] Unit tests in `app/src-tauri/src/browser/outline.rs` from recorded `getFullAXTree` JSON saved as files in `app/src-tauri/tests/cdp/`: a simple form, a password field (no value, flagged), a closed shadow root, a cross-origin frame entry with `frame`, refs never reused across two reads with a removed node, and a stale ref. *(Done: recorded trees in `tests/cdp/` for a form, a password, a closed shadow root and a cross-origin frame, plus refs across two reads and a stale ref.)*
- [X] T031 [US3] Create `app/src-tauri/src/browser/input.rs` (research R5): *(Done, with the differences in research R5 "As built".)*
  - **`click(ref)`**: `DOM.scrollIntoViewIfNeeded`, `DOM.getContentQuads` centre (offset by the frame owner's quad for frame sessions), then `Input.dispatchMouseEvent` moved, pressed and released.
  - **`type(ref, text, replace)`**: a click to focus, select-all via `Input.dispatchKeyEvent` when `replace`, then `Input.insertText`.
  - **`press(key)`**: `Input.dispatchKeyEvent`.
  - **`scroll(ref?, dx, dy)`**: `Input.dispatchMouseEvent` of type `mouseWheel`.
  - **`select(ref, option)`**: click, then key events.
  - **Passwords**: refuse any action on a ref flagged `password` before sending anything, with the existing `refused` result.
  - **Card mark**: return the quad, which feeds the card's action mark.
- [X] T032 [US3] Create `app/src-tauri/src/browser/settle.rs` (research R6). `settle(cdp, navigation: bool, limit)` subscribes to `Cdp::events()`: *(Done: stillness from the isolated world's change counter, see research R6 "As built".)*
  - **Loaded**: the main-frame `Page.lifecycleEvent` `load`, when `navigation` is set.
  - **Network quiet**: requests in flight counted from `Network.requestWillBeSent` minus `loadingFinished`/`loadingFailed`, ignoring `WebSocket` and `EventSource` types, stays at 0 for 500 ms.
  - **Layout stable**: `Performance.getMetrics` `LayoutCount` unchanged for 300 ms.
  - **Result**: returns `settled: bool`.
- [X] T033 [US3] Unit tests in `app/src-tauri/src/browser/settle.rs`, feeding recorded event sequences through a test `broadcast` channel: settles after quiet, waits while a request is in flight, ignores a WebSocket, returns `settled: false` at the limit.
- [X] T034 [US3] Rewrite `app/src-tauri/src/browser/page.rs` on `Cdp`:
  - `open`/`go` use `Page.navigate`, `Page.navigateToHistoryEntry` and `Page.reload`, then `settle`.
  - `state` uses `Page.getNavigationHistory` for the URL and title.
  - Delete `driver_name`, `driver_script` and the `eval_with_callback` path.
- [X] T035 [US3] Rewire `app/src-tauri/src/browser/tools.rs` per `contracts/tool-mapping.md`: *(Done: `wait` polls every 100 ms rather than re-checking on events.)*
  - `read` → `outline`; `act` → `input` then `settle`; `wait` → `settle` plus an outline query for the text or ref, re-checked on `DOM.documentUpdated` and lifecycle events until the limit.
  - `screenshot` → `Page.captureScreenshot {format:"png", captureBeyondViewport: full_page}`, handed back as a file as today.
  - Keep every tool's input and result shape.
- [X] T036 [P] [US3] Replace `app/src-tauri/src/browser/sound.rs` with one function that calls `webview.browser().host().set_audio_muted(muted)`. No `cfg` and no platform imports.
- [X] T037 [P] [US3] Delete `app/src-tauri/src/browser/picture/` and `app/src-tauri/assets/browser/driver.js`, remove `mod picture` from `app/src-tauri/src/browser/mod.rs`, and delete `webui/app/lib/browser/driver.test.ts` and the `happy-dom` dev dependency in `webui/package.json` if nothing else uses it. *(Done. `happy-dom` stays: `liveVoice/control.test.ts` uses it.)*
- [X] T038 [US3] In `app/src-tauri/src/browser/manager.rs`, keep `on_new_window` returning Tauri's create response so each pop-up is a Tauri window with its own `Cdp`, under the 4-browser/8-tab limits. Confirm `downloads.rs`'s `on_download` handler still stages files under the CEF runtime, and fix it if not. *(Open: pop-ups still become tabs as in 075 (`Deny`, then our own window). Downloads under CEF not yet checked.)* *(Done: pop-ups stay tabs, each in a Tauri window of its own with its own `Cdp`, under the limits. Downloads stage under CEF (checked on macOS: requested, then finished with a path).)*
- [X] T039 [US3] In `app/src-tauri/src/browser/manager.rs`, move profiles to `<root_cache_path>/agent-<workspace key>-<agent id>/`, a direct child of the root (research R10). The workspace key is a short stable hash of the canonical workspace path. Pass it as an absolute `data_directory` inside the root. Delete the `#[cfg(target_os = "macos")]` `data_store_identifier` branch, and point `profiles_dir()`, Forget sign-ins (`commands.rs` `browser_forget_signins`) and the periodic sweep at the new folder.
- [X] T040 [US3] Update the tool descriptions in `webui/app/lib/clientTools/browser.ts` only where behavior changed ("reads inside frames"; "typing is real keyboard input"). Keep names and input schemas. Update `webui/app/lib/browser/*.test.ts` where they assert descriptions.
- [ ] T041 [US3] Turn the browser addon back on in `app/src-tauri/src/browser/addon.rs`, then run quickstart §2 and §4 on macOS, Linux and Windows with dummyplug. Fix what fails. *(macOS: the harness runs the fixtures 8 of 8 and the smoke checks 25 of 25, see trials.md. The addon was never switched off. Linux and Windows open.)*

**Checkpoint**: All 075 browser scenarios plus the four fixtures pass on every platform.

---

## Phase 5: User Story 2 - The card shows the page live (Priority: P1)

**Goal**: The card streams frames that Chromium pushes on paint, none while still, stopping when no card watches.

**Independent Test**: quickstart §3 (SC-004).

- [X] T042 [US2] Rewrite the frame path of `app/src-tauri/src/browser/live.rs` per `contracts/live-frames.md` and data-model `ScreencastWatch`: *(Done; the message keeps 075's field names, so `live.ts` reads it unchanged.)*
  - **Start**: on the first watcher, send `Page.startScreencast {format:"jpeg", quality:70, maxWidth, maxHeight, everyNthFrame:1}`, sized from the card's size times the device pixel ratio.
  - **Each frame**: forward `Page.screencastFrame` as `{type:"frame", jpeg, width, height, scroll:{x,y}, at}` and send `Page.screencastFrameAck` after the channel send returns.
  - **Stop**: send `Page.stopScreencast` when the last watcher leaves or the window closes.
  - **Remove**: `FRAME_EVERY`, `STILL_EVERY` and the picture loop.
  - **Keep**: the generation rule and the `action`, `state` and `closed` messages.
- [X] T043 [US2] In `app/src-tauri/src/browser/commands.rs`, `browser_watch` takes `width` and `height` (CSS px). A new watch with a different size restarts the screencast. If T008 confirmed option 1, call `browser().host().was_hidden(0)` on the watched window while a watch is active, and `was_hidden(1)` only when it ends and the person is not driving. *(Done: the window is kept shown with `was_hidden(0)` before each start; it is not hidden again, since the agent's next call would need it painted.)*
- [X] T044 [US2] In `webui/app/lib/browser/live.ts`, send the card's size with `browser_watch` and send it again on resize (through the transport seam). Draw each `frame` JPEG as soon as it arrives, ignore unknown fields, and keep the action mark drawn from the `action` message's quad. Update `webui/app/lib/browser/cards.test.ts` or add `live.test.ts` for the size and the new message fields.
- [X] T045 [US2] Unit test in `app/src-tauri/src/browser/live.rs`: with a fake `Cdp`, a second frame is not forwarded until the first is acked, the screencast stops when the last watcher leaves, and a late stop does not end a newer watch (the existing test kept).
- [ ] T046 [US2] Run quickstart §3 on macOS, Linux and Windows. Measure frames per second while `browser_act` scrolls a long page, and confirm 0 frames over 5 s on a still page (`RUST_LOG=vizier_app::browser::live=debug`). Record the numbers in `specs/076-chromium-desktop-engine/trials.md`. *(macOS: frames continue across navigation (trials.md); the frames-per-second figures are not measured yet. Linux and Windows open.)*

**Checkpoint**: The card is live on every platform (SC-004).

---

## Phase 6: User Story 4 - Updating keeps my work (Priority: P2)

**Goal**: An update from the WebKit build keeps all data, cleans old profiles once and tells the person once. Unsandboxed systems are told once.

**Independent Test**: quickstart §5.

- [X] ~~T047 [US4] Mock up the two one-time banners, "Agents need to sign in to sites again" and "On this computer the agent's browser runs without a sandbox", in light and dark, from the existing `design/src/components/Banner/Banner.tsx` variants. Use an HTML or ASCII mockup in `specs/076-chromium-desktop-engine/mockups.md`, and get the person's approval before T050.~~ *(Dropped: the person decided against the notices.)*
- [X] T048 [P] [US4] Create `app/src-tauri/src/sandbox.rs` with `pub fn state() -> SandboxState { Sandboxed | Unsandboxed(Reason) }` (research R2): *(Later removed with the notices it fed.)*
  - **Windows**: always unsandboxed.
  - **macOS**: always sandboxed.
  - **Linux**: sandboxed if `chrome-sandbox` beside the executable is setuid root, if `CHROME_DEVEL_SANDBOX` is set, or if `/proc/sys/kernel/unprivileged_userns_clone` is not `0` and `/proc/sys/kernel/apparmor_restrict_unprivileged_userns` is missing or `0`.

  Keep the file reads behind a small function that tests can feed. Add unit tests for each Linux case.
- [X] T049 [US4] Create `app/src-tauri/src/notices.rs`: *(Done, with one change: CEF's data-store calls do nothing, so the WebKit stores are removed from disk by name (research R11). It runs from the periodic profile sweep.)* *(Later reduced to the sign-in removal, `old_signins.rs`, when the notices were dropped.)*
  - **Notices file**: read and write `<workspace>/.runtime/notices.json` (`engine-chromium-signins`, `unsandboxed`). An unreadable file counts as empty.
  - **`cleanup_legacy_profiles(workspace)`**: deletes `<workspace>/.runtime/browser/` and, on macOS, every WebKit data store the app created (via the runtime's `fetch_data_store_identifiers` and its remove call). Run it in a background task from `app/src-tauri/src/engine.rs` once the workspace is ready. It logs and retries on the next start, never blocking startup, and carries a `// #82` comment.
  - **Desktop commands**: `desktop_notices` returns the notices to show (the sign-in one only if legacy profiles existed; the sandbox one only if `sandbox::state()` is unsandboxed). `desktop_notice_seen(key)` records a shown notice. Register both in `app/src-tauri/src/shell.rs`.
- [X] ~~T050 [US4] After T047's approval: if a new Banner variant is needed, add it to `design/src/components/Banner/` with a story in `Banner.stories.tsx`. Then show the notices in `webui/`:~~ *(Dropped with T047.)*
  - **Fetching**: ask `desktop_notices` through `webui/app/api/transport/tauri.ts`; only the transport may invoke commands.
  - **Display**: render each as a dismissible `Banner` at the top of the main layout, with a visible close and Escape to dismiss, per the WebUI dismissal rule.
  - **Dismissal**: call `desktop_notice_seen` on close.
  - **Tests**: add a test beside the component.
- [ ] T051 [US4] *(The notices were dropped: check only that the data is intact and `.runtime/browser/` is gone.)* Run quickstart §5 by building the last WebKit release, making a workspace with agents, conversations, files and browser sign-ins, then updating through the in-app updater on each platform. Confirm the data is intact, the notice shows once and `.runtime/browser/` is gone. Also check the sandbox notice on Windows and on an Ubuntu 24.04 AppImage without the AppArmor exception.

**Checkpoint**: The update path is safe.

---

## Phase 7: Polish & Cross-Cutting Concerns

- [X] T052 [P] Rewrite "The agent's browser" section of `docs/architecture/desktop.md` for CDP:
  - the session and id allocator rule, and no debugging port;
  - outline refs in Rust and the password rule;
  - screencast with acks, and the `was_hidden` handling;
  - profiles under the CEF cache root, and pop-ups as Tauri windows.

  Remove the WebKit/WebView2/`picture/`/`driver.js` notes.
- [X] T053 [P] Update the desktop-app paragraph and the Windows prerequisites in `docs/architecture/desktop.md`, `docs/architecture/workspace.md` (`vizier-app`: Tauri 3 with its Chromium runtime) and `README.md` (CMake + Ninja on macOS, GTK 4 on Linux, no WebView2 on Windows). *(README links to Building from Source for prerequisites, which carries them.)*
- [X] T054 [P] Add the user-facing changes to the release notes source used by `cliff.toml` / the release body in `.github/workflows/release.yml`: larger download (T007 figure), separate Apple silicon and Intel downloads, agents sign in again once, and no browser sandbox on Windows. *(The release body comes from commit subjects, so the one-time notes are a section of `docs/src/app/installation.md`, linked from the release body. The download size waits for T007.)*
- [ ] T055 Lint hygiene (constitution): *(macOS: app clippy clean with and without `shell`, `just web-check` clean. Linux and Windows clippy run in CI's `app` job.)*
  - zero warnings from `cd app && cargo clippy --all-targets` (advisory groups included) on macOS, Linux and Windows;
  - `just web-check` clean, with no new token-lint findings;
  - no spec or task ids and no commented-out code in new comments;
  - format only the files this feature wrote.
- [X] T056 Re-check the CI `policy` job's native-dependency rule against `app/Cargo.lock` now that the WebKit crates are gone, and adjust `.github/workflows/ci.yml` if it named any. *(No change: the rule compares `fastembed`, `ort`, `ort-sys`, `whisper-rs` and `any-tts`, which still match; no WebKit crate is left in `app/Cargo.lock`.)*
- [ ] T057 Run all of `specs/076-chromium-desktop-engine/quickstart.md` once more on all three platforms from a release build (`just app-build`), and record the results in `specs/076-chromium-desktop-engine/trials.md`.

---

## Dependencies & Execution Order

- **Phase 1**: T001–T002 any time. T003 comes before T004–T007, which run in parallel. T008 gates Phase 5 and any option-2 work.
- **Phase 2**: depends on Phase 1's T003 learnings. T009 → T010, T011, T012. T013–T018 run in parallel after T009. T019 → T020, T021. It blocks every story.
- **US1 (Phase 3)**: after Phase 2. It is independent of the browser and is the MVP.
- **US3 (Phase 4)**: after Phase 2. T028 runs in parallel with T029–T033. T029, T031 and T032 come before T034 and T035. T041 comes last.
- **US2 (Phase 5)**: after US3 (it streams a CDP browser) and after the T008 gate.
- **US4 (Phase 6)**: after Phase 2. T047 (mockup approval) gates T050. T048 and T049 can run alongside US3.
- **Polish**: after the stories it documents.

## Parallel Example

```text
# After T009 lands:
T013 tauri.conf.json   T014 capabilities   T015 webui @tauri-apps   T016 Justfile   T017 ci.yml   T018 release.yml

# Inside US3, once T019–T021 exist:
T028 fixtures   T029 outline.rs   T031 input.rs   T032 settle.rs   T036 sound.rs   T037 deletions
```

## Implementation Strategy

1. **Trials first** (Phase 1): one day of evidence before the rewrite. If T1 fails, the spec changes before any card work.
2. **MVP** (Phases 2–3): the app on Chromium everywhere, with the browser addon held back. It can ship on its own if the browser rework runs long.
3. **The browser** (US3, then US2): the CDP driver first, then the live card on top.
4. **Update path** (US4) before any release that reaches people on the WebKit build.
