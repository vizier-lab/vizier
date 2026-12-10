# Research: Chromium Desktop Engine

The facts below come from reading `tauri-runtime-cef` 3.0.0-alpha.7 itself (`~/.cargo/registry/src/*/tauri-runtime-cef-3.0.0-alpha.7/src/`), the Tauri page https://v3.tauri.app/develop/cef/, and the current app code. Points that only a running build can settle are listed under **Trials** (R15) and must be closed before the work that depends on them.

## R1. Runtime and versions

**Decision**: Tauri `3.0.0-alpha.6` with `tauri-runtime-cef` `3.0.0-alpha.7` (CEF 154.5.0, Chromium 154), pinned with `=`. The wry runtime is dropped entirely.

- **Plugins**: each of the app's seven moves to its first v3 alpha (`single-instance` alpha.3, `dialog` alpha.4, `opener`, `notification`, `deep-link`, `updater`, `process` alpha.3).
- **WebUI packages**: `@tauri-apps/api` moves to `3.0.0-alpha.3` (`next`), and `@tauri-apps/plugin-notification` to its v3 alpha. Only `webui/app/api/transport/` imports them, so the seam keeps the change in one folder.
- **Features**: `tauri-runtime-cef` gets `unstable`, for the builder extensions (`on_frame_event`, `with_browser_settings`).
- **Entry point**: `main` gets `#[tauri_runtime_cef::cef_entry_point]`, so Chromium's helper processes exit before the app starts.

**Rationale**:
- The CEF runtime exists only in Tauri 3.
- Alphas change: exact pins keep a `cargo update` from moving the engine under us. An engine bump becomes its own reviewed change.
- The runtime builds Tauri with `gtk4`. GTK 3 (wry, WebKitGTK) and GTK 4 cannot share a process, so on Linux both runtimes cannot be linked. One runtime everywhere is also what the spec asks for.

**Alternatives considered**:
- **Stay on Tauri 2 and use WebView2's CDP on Windows only.** Fails the spec's goal of one engine.
- **Electron.** Discards the in-process engine host (`engine.rs`, the IPC and scheme design of spec 038).

## R2. Sandbox (FR-005, FR-015)

**Decision**:
- Keep `SandboxPolicy::Auto`.
- Keep `RemoteDebugging::Disabled`. It is the default, and it also pins Chromium's `devtools.remote_debugging.allowed` off, so no switch can open a port. CDP runs only through `send_dev_tools_message` and `on_dev_tools_protocol`, inside the process.
- A small `sandbox::state()` gives `Sandboxed` or `Unsandboxed(reason)`, using the runtime's own rule:
  - **Windows**: always unsandboxed. The runtime says so: since M138, a broker can only come from Chromium's toolchain.
  - **Linux AppImage**: sandboxed if `chrome-sandbox` is setuid, `CHROME_DEVEL_SANDBOX` is set, or unprivileged user namespaces are usable (`kernel.unprivileged_userns_clone`, and AppArmor's `apparmor_restrict_unprivileged_userns` is 0).
  - **macOS**: always sandboxed.
- The WebUI shows the FR-005 notice once per workspace when the state is unsandboxed. It is stored with the other one-time notices (R11).

**Rationale**: `Required` makes Windows unable to start at all. Checking the state ourselves is the only way to tell the person, because the runtime only logs it.

## R3. One CDP session per browser window

**Decision**: `browser/cdp.rs` holds a `Cdp` per agent webview:

- `call(method, params, session_id) -> Result<Value>`: allocates an id with `allocate_devtools_message_id`, sends, and awaits the matching `MethodResult` through a oneshot map. Every call has a time limit.
- `events() -> broadcast::Receiver<Event>`: one `on_dev_tools_protocol` observer, registered when the window is built, fans events out.
- The observer runs on CEF's UI thread, so it only parses `method` and pushes to a channel. It never blocks or awaits.

It replaces `page.rs`'s `eval_with_callback` and the injected `driver.js`. On creation the session enables `Page`, `Network`, `DOM`, `Accessibility`, `Runtime`, and `Page.setLifecycleEventsEnabled`. It also runs `Target.setAutoAttach {autoAttach: true, flatten: true}`, so out-of-process frames arrive as child sessions (`sessionId`).

**Trial note (T2)**: results to child-session calls arrive as `DevToolsProtocol::Message` (raw JSON with `sessionId`), not `MethodResult`, so the observer matches ids in both. A frame attaches before it loads, so its tree is read after its `load` lifecycle event.

**Rationale**:
- The runtime warns that a hand-made id can consume another caller's result, because the runtime drives its own startup over the same channel. The allocator is mandatory.
- One observer per browser is all the API offers, and popups opened by CEF itself are never reported. R9 keeps popups as Tauri windows for that reason.

## R4. Reading a page (FR-011, FR-016)

**Decision**: `browser_read` builds its outline from `Accessibility.getFullAXTree` for the page and for each attached frame session. `DOM.describeNode` (`pierce: true`) adds tag, `type`, `autocomplete` and bounds where the AX tree is not enough.

- **Refs**: map to `(session, backendNodeId)` in a per-browser table with a counter that only rises. That is 075's "never reused within a browser" rule, now kept in Rust instead of in the page.
- **Closed shadow roots and cross-origin frames**: appear through the AX tree and `pierce`, which a page script could not reach.
- **Password fields**: a node is a password if its `type` is `password` or its `autocomplete` is `current-password` or `new-password`. Its value is never put in the outline, and `act` refuses to type into it (`refused: password`). The check runs in Rust on the node's attributes, before any `Input` call.
- **Output shape**: the output keeps 075's shape (the outline text, refs, url, title), so FR-017 holds.

**Alternatives considered**:
- **`DOMSnapshot.captureSnapshot`**: one call for the whole tree, but no roles or names. The AX tree is what the outline already approximates by hand.
- **Keep `driver.js` and run it with `Runtime.evaluate`**: keeps the shadow-root and cross-origin gaps (FR-011).

**As built**:
- **Page state, text and changes** come from a fixed probe in an isolated world named `vizier`. `Page.addScriptToEvaluateOnNewDocument {worldName}` installs a mutation counter in every document, and `Page.createIsolatedWorld` plus `Runtime.evaluate` read the URL, title, `readyState`, scroll and text. The world shares the page's DOM but not its JavaScript, so nothing the page defines changes what is read. This replaces the injected `driver.js`.
- **The outline is the elements list** the driver returned, `{ref, role, name, value?, checked?, options?, href?, required?, disabled?, frame?}`. It is not a text outline, so `browser_read`'s result is unchanged.
- **Refs**: the table is replaced on each read, so an older ref is `stale_ref`, as the driver did. The counter only rises.


## R5. Acting (FR-010)

**Decision**: Every action is real browser input:
- **Click**: `DOM.scrollIntoViewIfNeeded`, then `DOM.getContentQuads` for the centre, then `Input.dispatchMouseEvent` (moved, pressed, released). The coordinates of a frame's node are offset by its frame owner's quad.
- **Type**: focus with a click, select the existing text when `replace` is set, then `Input.insertText`. `Enter`, `Tab`, `Escape` and arrows go through `Input.dispatchKeyEvent`.
- **Scroll**: `Input.dispatchMouseEvent` of type `mouseWheel` at the target or the viewport centre.
- **Select**: a click on the `<select>`, then key events. Native pop-up menus are not part of the page's screencast, so keys are used instead of clicks.

The card's last-action mark (075) is drawn from the same quad, so it marks exactly where input landed.

**Rationale**: Events from the `Input` domain are trusted (`isTrusted: true`), which is the whole point of FR-010.

**As built**:
- **Typing**: the field is focused and its text selected (or the caret put at the end) by a fixed function called on the node. `Input.insertText` then types. A label or wrapper resolves to the field inside it, and that field is checked for a password again.
- **Select**: sets the option through `HTMLSelectElement`'s own value setter and fires `input` and `change`. Key events on a closed `<select>` behave differently on each platform; the setter is what frameworks observe.
- **Shortcuts**: `Control`/`Meta` with `a`, `c`, `x`, `v` or `z` carry the matching editing command (`selectAll` and so on), because synthesized keys do not reach macOS's shortcut handling.
- **Points**: an `x, y` target is resolved with `DOM.getNodeForLocation`, and the input lands on the point itself.


## R6. Waiting for a page to settle (FR-012)

**Decision**: An action or navigation returns when all three of these hold:
1. **Loaded**: the main frame's `Page.lifecycleEvent` reached `load` (navigation only).
2. **Network quiet**: no more than 0 requests in flight, from `Network.requestWillBeSent` minus finished and failed ones, ignoring long-lived requests such as WebSockets and event streams, for 500 ms.
3. **Layout stable**: no `Page.frameNavigated` or `DOM.documentUpdated`, and the main frame's `LayoutCount` from `Performance.getMetrics` unchanged for 300 ms.

It returns anyway at the call's limit (075's existing per-tool timeout), with `settled: false` in the result, as today.

**Rationale**: These are the signals the script used to guess, now read from the engine.

**As built**:
- **Layout stable**: the isolated world's mutation counter and the document's loader id stay unchanged for 300 ms, instead of `Performance.getMetrics`. The counter also sees `input` and `change`.
- **Request ids**: in-flight requests are keyed by request id alone. A frame's document request starts in the page's session and ends in the frame's own one (seen in the macOS smoke run). Chromium's ids are unique across the page's processes.


## R7. The live card: CDP screencast (FR-013)

**Decision**: While a card watches, the app sends `Page.startScreencast {format: "jpeg", quality: 70, maxWidth/maxHeight: the card size × device pixel ratio, everyNthFrame: 1}`.

- Each `Page.screencastFrame` event goes to the watching Tauri `Channel` as `{data, metadata}`, and is acknowledged with `Page.screencastFrameAck` only after it is sent.
- **Back-pressure**: Chromium sends nothing new until the ack, so a slow card drops frames instead of queueing them (edge case in the spec).
- **No frames while still**: Chromium only emits a frame when the compositor paints, so a still page sends nothing (SC-004).
- **Stop**: `Page.stopScreencast` when the last watcher leaves, the card unmounts or the browser closes.
- **Never stored**: frames are not stored, as in 075.

`live.rs` keeps its watcher map, generation counter and state messages. Only the 150 ms picture loop and `FRAME_EVERY`/`STILL_EVERY` go.

**The open point, a trial**: a window hidden through Tauri calls `host.was_hidden(1)` (`webview.rs` `set_visible`), and a hidden Chromium view does not paint. The agent's windows are hidden unless the person takes over, so the screencast may be silent. Trial T1 (R15) settles it, in this order:
1. **The window stays hidden, but the app tells Chromium it is visible** (`Webview::browser().host().was_hidden(0)`) while a card watches. Add `--disable-renderer-backgrounding` and `--disable-backgrounding-occluded-windows`, since macOS and Windows mark an ordered-out window as occluded. If frames arrive on all three platforms: done, with no spec change.
2. **If not: agent browsers become windowless (offscreen rendering)**, which the runtime supports since alpha.6 (`Offscreen`, Alloy style). They paint whether shown or not, and the same screencast works. Take over can then no longer be the browser's own window. It becomes the card (or an expanded card) forwarding the person's input through `Input.*`. **That changes the spec** (its assumption "Take over stays the browser's own window") and needs a mockup first. It is raised with the person before it is built.

**Rationale**: Option 1 keeps the spec as written and is a few lines. Option 2 is deterministic on every platform but moves take over, which the spec explicitly keeps.

**Trial result (macOS, 2026-12-09, `trials.md`)**: a window hidden through Tauri streams at about 93 frames/s and takes pictures in 36–60 ms with **no** `was_hidden(0)` and **no** switches. A still page sends one frame, then nothing. So on macOS no `was_hidden` handling or switch is added. Linux and Windows are still to be tried, and the switches and `was_hidden(0)` are kept in reserve for them.

## R8. Pictures and mute (FR-014)

**Decision**:
- **Pictures**: `Page.captureScreenshot {format: "png"}` for the agent's `browser_screenshot`, and `{captureBeyondViewport: true}` when it asks for the full page.
- **Removed code**: `picture/` (the `PagePicture` trait and three OS files) and its dependencies (`webview2-com`, `webkit2gtk`, `gio`, `cairo-rs`, `objc2*`, `windows`'s Shell/COM features).
- **Mute**: `Webview::browser().host().set_audio_muted(bool)`. It is CEF's own call, identical on every platform. `sound.rs` loses its three `cfg` blocks.

**Rationale**: Constitution IV preferred a trait for platform code. With one engine there is no platform code left to put behind it, and Principle I removes the trait with it.

Capturing a picture of a hidden window has the same painting question as R7, so trial T1 covers both.

## R9. New tabs and pop-ups (FR-018)

**Decision**: Keep `on_new_window` returning Tauri's `Create` response, as `manager.rs` does today, so each pop-up is a Tauri window with its own `Cdp`, under 075's limits. Pop-ups that CEF creates itself are invisible to CDP (`on_dev_tools_protocol` is scoped per native browser), so none are allowed.

## R10. Profiles per agent (FR-004, 075 FR-019a)

**Decision**:
- **Cache root**: `root_cache_path` is `<OS app cache>/rs.vizier.app/cef`, the runtime's default made explicit. It is process-wide and fixed before any window exists, before a workspace is chosen.
- **Agent profiles**: live directly in it as `agent-<workspace key>-<agent id>/`, passed as an absolute `data_directory`. Chromium makes a profile only as a direct child of the root ("Cannot create profile at path" otherwise, and the window falls back to a throwaway profile). Any path outside the root is hashed (`resolve_request_context_cache_path`), which would make Forget sign-ins delete the wrong folder.
- **Workspace key**: a short stable hash of the canonical workspace path. Workspaces have no id of their own, and the profiles can no longer sit inside the workspace.
- **Forget sign-ins, agent deletion and the sweep**: work on that folder exactly as in 075. The macOS data-store branch (`data_store_identifier`) and its "macOS before 14" caveat go away.

**Rationale**: CEF refuses a request-context cache outside the root. Every platform now gets a separate profile per agent, including macOS 11–13 (spec story 3).

## R11. The update from the WebKit build (FR-007)

**Decision**:
- **Data**: workspace data is untouched, because the engine never stored it.
- **Old profiles**: on first start, the app deletes `<workspace>/.runtime/browser/` (WebKit/WebView2 profiles) and on macOS the per-agent `WKWebsiteDataStore`s (`fetch_data_store_identifiers` + remove, which the runtime still answers). It does this in the background, logging and retrying at the next start if it fails. This is a temporary migration: it never blocks startup, and it gets a checklist entry in #82.
- **One-time notices**: the "sign in again" and sandbox notices are recorded in `<workspace>/.runtime/notices.json` (`{"engine-chromium-signins": true, "unsandboxed": true}`) once shown.
- **As built**: the CEF runtime answers `fetch_data_store_identifiers` with nothing and `remove_data_store` without doing anything, so the macOS stores are removed from disk: `~/Library/WebKit/rs.vizier.app/WebsiteDataStore/<id>/`, where `<id>` is the store id the WebKit build derived from each agent id (its first 16 SHA-256 bytes, as a lowercase UUID). Only the workspace's own agents' stores go. The cleanup runs with the periodic profile sweep, so a workspace opened later is cleaned too (`notices.rs`, `remove_old_signins`).
- **WebUI local storage**: the main window's `localStorage` (the remembered panel sizes, drafts, `vz.mounting`) does not move between engines. It holds per-viewer conveniences only (CLAUDE.md, the WebUI's storage rule), so losing them once is accepted and not migrated.

## R12. Custom schemes, CSP and the main window

**Decision**:
- **Custom schemes**: the runtime serves `vizier-asset` and `vizier-app` as `http://<scheme>.localhost` on every platform, as WebView2 does today. `tauri.conf.json`'s CSP already lists both forms, so it stays, and the bare `vizier-asset:` form can go once macOS and Linux no longer need it.
- **The scheme guard**: still works, because it is keyed on the webview label (`guard.rs`) and not the scheme form.
- **Chrome shortcuts**: kept swallowed, the runtime's default (new window, print, view source). DevTools follows the existing `devtools` attribute.

## R13. WebKit-only workarounds (FR-008)

The WebUI is still served to Safari through web access, so `-webkit-` prefixes and Safari-safe CSS stay. Only workarounds aimed at the **desktop's own WebKit** go:

| Where | Workaround | Action |
|---|---|---|
| `webui/app/stores/appearance.ts:72-76` | No view transition in the desktop window (WebKitGTK crash without a GPU) | Remove the `authMode === 'desktop'` condition |
| `webui/app/lib/uiPage/mounting.ts` | Comment names WebKit | Comment only; the marker still matters for Chromium in-process frames |
| `webui/app/screens/chat/MessageList.tsx:717` | Spacer instead of end padding (WebKit) | **Keep**: Safari through web access has the same bug |

Implementation greps for `WebKit`, `WKWebView`, `webkit2gtk` and `desktop` checks in `webui/` and `design/` once more, and lists each one as removed or kept, with a reason.

**As built** (grep of `webui/app` and `design/src` for `WebKit`, `WKWebView`, `webkit2gtk`, `WebKitGTK`, `WebView2` and `authMode === 'desktop'`):

| Hit | Outcome |
|---|---|
| `stores/appearance.ts`, view transitions off in the desktop window | Removed |
| `lib/uiPage/mounting.ts`, header comment | Reworded: Chromium may keep a frame in process, Safari always does |
| `api/transport/tauri.ts` and `transport.test.ts`, comments naming WebView2 | Reworded for Chromium; the code still asks `convertFileSrc` |
| `screens/chat/MessageList.tsx:717`, spacer instead of end padding | Kept: Safari through web access |
| `design/src/styles.css:232`, scrollbar pseudo-elements | Kept: Blink and Safari both draw from them |
| The other `authMode === 'desktop'` checks (session, settings, sign-out, share, webhooks, file URLs, notifications) | Kept: they are about the desktop edition, not its engine |

## R14. Build, bundle and CI

**Decision**:
- **Build cache**: the first build downloads the CEF distribution (about 1 GB per platform) into the shared cache (`~/.cache/tauri-cef`, `~/Library/Caches/tauri-cef`, `%LOCALAPPDATA%\tauri-cef`). CI caches that directory, keyed on the `cef` crate version.
- **macOS**: builds need CMake and Ninja.
- **Linux**: system packages change from WebKitGTK 4.1 to GTK 4. `just install-app`, the README prerequisites and the `app` job are updated.
- **Bundles**: CEF ships the framework and five helper apps on macOS, and `libcef` with its resources elsewhere. The universal macOS `.dmg` doubles CEF's size, so `release.yml` switches to separate `aarch64` and `x86_64` `.dmg`s, with `latest.json` gaining both `darwin-*` entries. The plan measures the size on the first build and records it in the release notes.
- **Root workspace**: untouched. The app is its own workspace (`app/Cargo.lock`), and the root `policy` job only compares native-dependency versions shared with the root lockfile. That rule is re-checked once `webkit2gtk` and the WebKit crates leave the app lock.

## R15. Trials (before Phase 2 work depends on them)

| # | Question | Pass | If it fails |
|---|---|---|---|
| T1 | Does a Tauri-hidden agent window give screencast frames and `captureScreenshot` after `was_hidden(0)` plus the two backgrounding switches, on all three platforms? | Frames at ≥ 24/s while a page animates, a picture under 200 ms | Offscreen browsers, with take over in the card (R7 option 2, spec change and mockup) |
| T2 | Do flattened child sessions (`Target.setAutoAttach flatten`) work through `send_dev_tools_message` (the `sessionId` field is passed through)? | `Accessibility.getFullAXTree` on a cross-origin iframe's session returns its fields | Read cross-origin frames with `Page.createIsolatedWorld` on the frame id plus `Runtime.evaluate`. Same-process frames still use `pierce` |
| T3 | Do all seven plugins' v3 alphas work with the CEF runtime (tray, notifications, deep link, updater relaunch)? | The existing `smoke.rs` plus a manual pass | Hold the plugin on a git rev until it does. A missing tray or updater blocks the release |
| T4 | Sizes: download and installed size per platform, idle memory with one conversation | Recorded | Recorded only. Download growth is accepted in the spec |

## R16. Testing

- **Unit, `cd app && cargo test`**: `cdp.rs` against a scripted fake transport (id allocation, result matching, time limits, event fan-out). The outline builder from recorded `getFullAXTree` JSON, including a password field and a shadow root. The settle logic from recorded event sequences. `sandbox::state()`'s rule.
- **Removed tests**: `driver.js`'s happy-dom tests go with the driver.
- **Site fixtures**: `app/src-tauri/tests/browser-site/` gains `trusted.html` (acts only on `isTrusted` events), `frame.html` (a form in an iframe served from a second origin), `shadow.html` (a closed shadow root) and `late.html` (content after 1.5 s). These are SC-007's pages.
- **End-to-end**: the dummyplug steps in `quickstart.md`, in the desktop app on each platform.
- **Visual parity (SC-001)**: the 20 reference screens are captured by a Storybook-free script in the app (a debug-only command that walks routes and saves pictures with `Page.captureScreenshot`). Pictures are compared across the three platforms with a per-pixel tolerance for font smoothing. There is no visual test suite to borrow one from, so the tolerance is set in tasks.
