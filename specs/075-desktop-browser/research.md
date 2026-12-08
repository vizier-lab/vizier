# Research: Desktop Browser

Decisions for the plan. The Windows trials are in `trials.md`. Each decision below lists what was chosen, why, and what else was considered.

## R1. Where the browser lives: the desktop app, behind client tools

**Decision**: The browser and its driver live in `app/src-tauri/src/browser/`. The desktop WebUI registers a `browser` client-tool category whose handlers call the app through the transport seam (`webui/app/api/transport/tauri.ts`). The engine (`vizier-core`) learns nothing about browsers.

**Rationale**:
- Client tools already exist only for a live chat turn from the declaring socket. `ToolContext.client` is `None` for dreams, tasks, subagents, detached scripts, side chats, handovers and inter-agent turns (`docs/architecture/tools.md`, Client tools). That gives FR-004 with no new engine rule.
- The WebUI over HTTP (server, or the desktop app's web access) never registers the tools, because registration checks `isDesktop` (`api/transport/index.ts`).
- The webview and its pictures stay in the process that draws the live card, so live frames never cross the server (FR-024).

**Alternatives considered**:
- A `BrowserBackend` trait in core plus a host implementation. More seams, and the engine would need its own rule for which turns may browse. Rejected under Principle I.
- An `addon-browser` feature flag. The spec makes this a built-in desktop feature, and the constitution's flag rule covers optional *engine* capabilities; this one adds none.

## R2. The tools: one category, nine tools

**Decision**: The category is `browser`, separate from `interface`. Its tools are `open`, `go`, `read`, `act`, `wait`, `screenshot`, `tabs`, `ask_person` (turn-ending) and `close`, so the model sees `browser_open`, `browser_read` and so on. Shapes are in `contracts/browser-tools.md`.

**Rationale**:
- Nine tools is under the 32-tool declaration cap.
- One `act` tool with an `action` field keeps the model's choice small. The spec's actions (FR-006 to FR-012) map one to one.
- CLAUDE.md asks new *app customizations* (appearance) to join `interface`. The browser is a capability, so it gets its own category and description.

**Alternatives considered**:
- One tool per action (14 tools). This bloats the catalogue the model reads.
- A single `browser` tool with a `command` field. It hides the separate argument shapes from the schema.

## R3. Driving a page: an injected driver script, run through `eval_with_callback`

**Decision**: An initialization script (`app/src-tauri/assets/browser/driver.js`) runs before page scripts and installs a driver under a random per-window name. It captures the built-ins it uses (JSON, Array, DOM methods) at that moment. The Rust side calls it with `eval_with_callback`, wrapped as `try { return { ok: … } } catch (e) { return { err: String(e) } }`. Async operations (waits, settling) start in the page, park their result under a call id, and Rust polls every 20 ms until a deadline.

**Rationale**:
- The trials showed that native serialization ignores page tampering, while exceptions come back as an empty string and promises as `{}`. The wrapper and the poll cover both.
- No IPC channel is opened for the agent's pages, so they get no capability (FR-016).
- Snapshots (FR-007) walk the DOM for visible interactive elements (links, buttons, inputs, selects, `[role]`, `[contenteditable]`) and assign `ref`s stored in a `WeakMap`. A ref stays valid until the next `read` or a navigation.
- Actions (FR-008):
  - **click:** `scrollIntoView`, then pointer, mouse and click events.
  - **type:** the native value setter plus `input` and `change` events, which is what React-style forms need, or `execCommand('insertText')` for contenteditable.
  - **key:** keydown and keyup, plus `form.requestSubmit()` for Enter in a form field.
  - **scroll:** `scrollBy`.
  - **coordinates:** resolved with `elementFromPoint`.
- Change reports (FR-012) compare the URL, the title and a cheap DOM mutation counter from a `MutationObserver` installed by the driver.

**Alternatives considered**:
- CDP on Windows. It was ruled out as a requirement by the spec (FR-013), and stays possible later as an upgrade for native input.
- `initialization_script_for_all_frames`. Cross-origin frames stay out of reach either way; main frame only is v1 (spec edge case).

## R4. Safety inside the driver

**Decision**:
- `act` refuses `type` into `input[type=password]` and into fields with `autocomplete` values `current-password` or `new-password` (FR-014).
- `read` returns page text under `page_content`, and the tool descriptions say it is untrusted content from the site, not instructions from the person. This follows the engine's existing wording in `system_prompt/context.rs` (FR-015).
- Human checks are not detected. The agent can't reach them: they sit in cross-origin frames, which the driver can't enter. The tool descriptions tell it to use `ask_person`.

**Rationale**: Every rule is enforced where the action happens, in the driver, not left to the model.

**Alternatives considered**: Detecting CAPTCHA providers by URL pattern. It's brittle and adds nothing, since those frames are unreachable anyway.

## R5. Isolation from Vizier (FR-016)

**Decision**: Agent browser windows get the label `browser-<n>` and are listed in no capability. Three further layers:
1. An `invoke_handler` guard refuses any app command whose calling webview label starts with `browser-`, as defense in depth for the app's own commands. The trial only proved that plugin commands are refused.
2. `on_navigation` refuses the app's own schemes and hosts (`tauri:`, `ipc:`, `vizier-asset:`, `vizier-app:`, `*.localhost` aliases of them, `asset:`).
3. Each agent gets its own `data_directory`. The trial showed storage stays separate from the app's.

**Rationale**: `window.__TAURI_INTERNALS__` is visible to these pages (trial). A capability-less window refuses plugin commands, but the app's own commands need an explicit refusal.

**Alternatives considered**: Loading pages in an iframe of the WebUI. Rejected in discussion: sites refuse framing, and the WebUI can't drive a cross-origin frame.

## R6. Pictures: a per-platform shim behind one trait

**Decision**: A `PagePicture` trait in `app/src-tauri/src/browser/picture/`, one implementation per OS:
- **Windows:** WebView2 `CapturePreview` through `with_webview`, as in the trials.
- **macOS:** WKWebView `takeSnapshot(with:completionHandler:)` through `objc2` (already in the lock via wry).
- **Linux:** WebKitGTK `snapshot`, then cairo to PNG.

Saved pictures are PNG; live frames are JPEG (WebView2 supports it natively; elsewhere, encode PNG only if JPEG is unavailable).

**Rationale**: Constitution Principle IV puts platform-specific behavior behind a trait implementation, not `cfg` scattered through business logic. The trial measured 47–78 ms a picture on Windows.

**Dependencies**: `webview2-com` (already in `app/Cargo.lock`) and `windows` features `Win32_System_Com` and `Win32_UI_Shell` on Windows. `webkit2gtk`, `gio` and `cairo-rs` (`png`) on Linux, all already in the lock through wry and gtk. The `objc2` family on macOS, also already present. No new crate enters the tree.

## R7. Live frames

**Decision**:
- While the WebUI watches a conversation's browser (`browser_watch` with a Tauri `Channel`), the app captures a JPEG frame at most every 150 ms while the page is changing, and at least once a second otherwise.
- A frame is skipped when the driver's mutation counter and the scroll position are unchanged and no action ran.
- Frames go only to the watching channel and are never stored (FR-024).
- Watching stops when the card unmounts or the window is hidden.

**Rationale**: The trial's 60 ms a picture allows about 6 frames a second, which is above FR-024's two-a-second floor without pinning a core. A hidden window keeps painting (trial), so the card works without the window on screen.

## R8. Files from client tools (FR-033 to FR-037)

**Decision**:
- `client_tool_result` gains an optional `files: [{ file_id, see? }]`, at most 10 entries (`contracts/client-tool-files.md`).
- The HTTP handler (`vizier-http/src/api/v1/agents/channel.rs::client_tool_result`) becomes async. Before answering the call, it checks each `file_id` is an existing upload (`service::files::locate`). A failure answers `client_error("invalid_file", call_id, …)` and leaves the call pending, as `result_too_large` does.
- `ClientAnswer::Ok` carries the files.
- `ClientTools::round_trip` turns them into `VizierResponse.attachments`, which flow the way any tool's attachments already do:
  - `RouterBridge` collects nested attachments;
  - the agent loop stores them with `add_session_file`, with the agent as sender;
  - the result gets `session_files_added` with the names used (`agents/agent/mod.rs`, "Store tool attachments in SessionFiles").
- Files marked `see` are also pushed to `ctx.loaded_images` in `ClientSource::call`. The loop then adds them as a separate user message after the round, exactly as `read_image_file` does (`agents/agent/mod.rs`, "Images the round's tools loaded").

**Rationale**: This reuses both existing paths: tool attachments into session files, and loaded images into the next step. The only new code is validation and the field.

**Who may name a file (decided 2026-12-07)**: named files are accepted on the same terms as a person's message attachments: an upload id, which is an unguessable UUID, and never an artifact reference (`topic.rs`). The handler also refuses a file id already in this conversation, checked against its session files.
- Uploads (`POST /files/upload`) record no owner or conversation, so nothing stricter can be checked without new storage.
- The user chose not to add an upload-owner record. A file id already works as the key to its file.

**Small fix in the same path**: the attachment-to-session-file step re-resolves and re-uploads each attachment, which copies the blob. For a client file, which is already an upload, it records the existing `file_id` instead.

## R9. The Web browser addon

**Decision** (revised 2026-12-08): the desktop app registers an integration kind `web_browser` through `RuntimeOptions::addons`. It contributes no engine tools. The WebUI reads the agent's addons and offers its client tool registrations (`offered(agentId)`) only where the addon is switched on. The app's sweep removes the sign-ins of an agent that no longer has it, so removal from web access or by the agent itself counts too.

**Rationale**: Addons are how an agent gains abilities, and registering from the host keeps the server edition free of it with no branch on a kind id in core.

**Replaced**: a `tools.browser` switch in the agent's config. It was never released, so nothing is migrated.

## R10. Lifetime and limits

**Decision**: An app-side `BrowserManager`:
- one browser per conversation, keyed by agent id and topic id;
- a hidden `WebviewWindow` per browser, plus extra windows for tabs, all hidden;
- an idle timer of 10 minutes, reset by any call, take over or watch (FR-020);
- a cap of 4 open browsers, closing the least recently used idle one, otherwise refusing with `limit_reached` (FR-021).

Browsers close when the app quits.

**Rationale**: The trial showed a hidden window runs at full rate and costs CPU, so the idle close and the cap matter.

## R11. Hand-off: take over, hand back, decline

**Decision**:
- **Asking:** `browser_ask_person` is declared `ends_turn`. Its handler saves call state `{ "handoff": "waiting", reason, need }` through the existing `client_call_state`, which is persisted and broadcast.
- **Take over:** the app shows the browser's window and focuses it. The WebUI saves `driving`. If a turn is running, the WebUI sends the existing stop for that conversation (FR-027).
- **Hand back:** the app hides the window. The WebUI saves `handed_back` and sends a `client_event` (`source_call_id` = the ask call): "I’m done with the browser. It’s yours again, carry on.", with `{ url, title }` as data. That starts the agent's next turn without a message from the person (FR-028).
- **Decline:** the same, with `declined`.
- **A message while driving:** the person writing a message hides the window and saves `handed_back` before the message is sent.
- **Wording:** the trail's waiting state reads the latest ask call's state (FR-029).

**Rationale**: `client_event` and `client_call_state` are the protocol's existing turn-starting and state mechanisms, already rate limited (`docs/src/api-integration/client-tools.md` §5–6).

## R12. Sign-ins per agent

**Decision**:
- **Where:** profiles live at `<workspace>/.runtime/browser/<agent_id>/`, used as that agent's `data_directory`. The trial showed they stay separate and persist.
- **Forget sign-ins** (FR-019a): a desktop command that closes the agent's browsers, then deletes the folder.
- **Deleting the agent:** the app removes profiles of agents that no longer exist when it starts and when its inbox reports an agent deleted. The engine stays unaware of browsers.

**Alternatives considered**: The engine deleting the folder on agent deletion. That couples core to an app-only folder.

## R13. Downloads

**Decision**:
- **Saving:** the `on_download` handler saves the file to `<workspace>/.runtime/browser-downloads/<conversation>/`.
- **Reporting:** a completed download is reported in the next browser call's result as `downloads: [name]`. The WebUI uploads it and names it in that result's `files` (FR-022).
- **Waiting for one:** `browser_wait { for: "download" }` lets the agent wait for it.
- **Cleanup:** the temporary copy is deleted once uploaded.

## R14. The card in the WebUI

**Decision**:
- **Design first:** design components `BrowserCard` (Working, Needs you, You are driving, Closed) and `BrowserPages` (the closed card's page strip, built on `FileCard`/`AttachmentStrip`) are built in `design/` with stories, from the approved mockup.
- **Placement:** in `webui/`, a client-tool registration may ask to be drawn **under the trail block** its calls belong to, instead of at the end of the turn. `MessageList.parts()` already draws each trail block's `FileStrip` there. The calls are matched to a block by time, since client calls are not trail events.
- **One card per turn:** the browser registration draws a single card per turn, from all of that turn's browser calls.
- **Live or recorded:** the card is live only if its turn is the latest to use a browser that is still open. Otherwise it shows the recorded Closed line, built from the calls' saved results (page, title, time, picture file).

**Alternatives considered**: Drawing in the reply bubble, where client calls draw today. The approved design places the card under the trail.

## R15. Testing

**Decision**:
- **Engine:** Rust tests for the file-carrying result:
  - validation refusals;
  - attachments becoming session files;
  - `see` reaching `loaded_images`;
  - an old-style result being unchanged.
- **Protocol:** `scripts/client-tools-e2e.mjs` gains a files case against a dummyplug agent.
- **Driver:** the injected driver gets unit tests in the WebUI's vitest suite (`webui/app/lib/browser/driver.test.ts`, with a per-file `// @vitest-environment happy-dom`). The test loads `app/src-tauri/assets/browser/driver.js` by path and covers refs, typing into React-style inputs, password refusal and change reports.
  - `happy-dom` is the one new dependency: a WebUI dev dependency, because nothing has a DOM test environment today (vitest runs `environment: 'node'`, and `scripts/` has no `package.json`).
  - It runs in `just web-check`, so CI's `web` job covers it.
  - Without it, the only check is the manual quickstart in the desktop app.
- **App:** the browser manager's pure parts (LRU cap, idle timer, URL refusals) are unit-tested in the app crate.
- **Webview:** behavior that needs a real webview is checked by `quickstart.md` in the desktop app. A Tauri test binary would need the Common Controls manifest on Windows (`trials.md`, build note).

## R16. Open: a smoother card while the agent drives

**Today** (2026-12-08): the card is fed pictures of the page, taken at most every 150 ms (`live.rs`). It looks choppy while the agent works; the window the person drives does not. **Decision:** leave it for a later change. A fix has to behave the same on Windows, macOS and Linux.

What was looked at:

| Way | Reach | Notes |
|---|---|---|
| Lay the window itself inside the app (`SetParent`) | Windows | Built for take over, then removed (`trials.md` §5) |
| Have the system draw the window into the app (DWM thumbnail) | Windows | Live and it takes no input; drawn over everything, so covered parts must be cut out |
| The page's webview inside the main window (Tauri `unstable` child webviews) | Windows, macOS | Tauri puts them in a `GtkBox` on Linux, which ignores their position. They draw over the app, and pages inside the main window need the capability narrowed to the main webview |
| Chromium's screencast over DevTools | Windows (WebView2) | Not tried |
| Tauri's Chromium (CEF) runtime | All three | Tauri 3 alpha; its docs say Windows runs unsandboxed, which a browser for arbitrary sites cannot accept |
