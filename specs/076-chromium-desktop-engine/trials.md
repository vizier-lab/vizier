# Trials: Chromium Desktop Engine

The trials run in a throwaway program instead of a ported app. It is a Tauri `3.0.0-alpha.6` + `tauri-runtime-cef` `3.0.0-alpha.7` binary (CEF 154.5.0) with:
- a main window;
- one hidden 800×600 "agent" window;
- a two-origin page server on `127.0.0.1:18787` and `localhost:18788`.

It talks CDP only through `send_dev_tools_message` and `on_dev_tools_protocol`, with ids from `allocate_devtools_message_id`, as `contracts/cdp-session.md` plans. It is not committed: it lived in the session's scratchpad and taught nothing the plan does not now say.

## macOS (arm64, macOS 26.4.1), 2026-12-09

**Build**:
- The first `cargo build` downloaded CEF into the shared cache and finished in 1 m 54 s.
- It needs CMake and Ninja (`brew install ninja`).
- It runs only as a bundle: `cargo tauri dev` (v3 CLI) assembles `CefTrial.app` and builds the CEF helper.
- The runtime logs "DevTools remote debugging is disallowed by the system admin", which is the `RemoteDebugging::Disabled` pin working.

### T1. Frames and pictures from a hidden window

The page is a box animating continuously. Each state was measured for 5 s with `Page.startScreencast` (JPEG, quality 70, 800×600), acking every frame, then one `Page.captureScreenshot` (PNG).

| State | Backgrounding switches on | Switches off |
|---|---|---|
| A. Built hidden, never shown | 93.0 frames/s, picture 42 ms | 92.6/s, 48 ms |
| B. Hidden, `host.was_hidden(0)` | 93.0/s, 45 ms | 93.0/s, 54 ms |
| C. Shown | 93.2/s, 60 ms | 93.0/s, 51 ms |
| D. Hidden again through Tauri (`hide()`) | 91.0/s, 36 ms | 93.2/s, 36 ms |
| E. Hidden again, then `was_hidden(0)` | 92.4/s, 46 ms | 91.8/s, 58 ms |
| F. A still page | **1 frame in 5 s** | **1 frame in 5 s** |

**Result on macOS: pass.**
- A hidden agent window streams and takes pictures as well as a shown one.
- Neither `was_hidden(0)` nor `--disable-renderer-backgrounding` / `--disable-backgrounding-occluded-windows` is needed.
- A still page sends one frame (the first paint) and then nothing, as SC-004 asks.
- Pictures take 36–60 ms in a debug build (075's WebView2 trial: 47–78 ms).

### T2. Cross-origin frames through flattened child sessions

The main page is on `127.0.0.1:18787` and embeds an iframe from `localhost:18788` with a labelled input.

| Step | Result |
|---|---|
| `Target.setAutoAttach {autoAttach, flatten}` on the page | ok |
| `Target.attachedToTarget` | arrives as an event, `type: "iframe"`, with a `sessionId` (url empty at attach time) |
| After `Runtime.runIfWaitingForDebugger` and the frame's load, `Accessibility.enable` + `Accessibility.getFullAXTree` with that `sessionId` | ok, 8 nodes, contains "Inner field"; `location.href` in the session is `http://localhost:18788/inner` |
| `DOM.getDocument {pierce:true}` on the page | does not reach the out-of-process frame (expected) |

**Result: pass.** Child-session calls and their results go through the same in-process channel.

Two implementation notes for `cdp.rs` and `outline.rs`:
- **Results for child sessions** come back in `DevToolsProtocol::Message` (raw JSON carrying `sessionId`), not in `MethodResult`. The observer has to match ids in both.
- **Attach timing**: a frame attaches before it loads. Read a frame's tree after its session reports `Page.frameStoppedLoading` / the lifecycle `load`, not at attach.

Same-site iframes (two ports of one host) stay in-process and have no session. Their tree comes from `Accessibility.getFullAXTree {frameId}` on the page session (the id from `Page.getFrameTree`).

### T3. Plugins

Not run yet. It needs the app itself on Tauri 3 (Phase 2, T009–T012). Results are recorded here when that builds.

### T4. Sizes

- **Current WebKit app**: `/Applications/Vizier.app` (0.17.x, universal) is 528 MB installed.
- **Trial bundle**: `CefTrial.app`, a debug build that is almost all CEF, is 362 MB. The release figure follows below.

## Linux and Windows

**Not run.** This machine is macOS only. T1 and T2 have to be repeated on Linux (AppImage; Ubuntu 22.04 and 24.04) and Windows 11 before Phase 5 (US2) is trusted there.

The trial program's source is short and in `research.md` terms only. To reproduce it, follow the description at the top of this file: hidden window, animated page, five states, the still page, and a cross-site iframe.

## Gate (T008)

- **macOS**: research R7 option 1 is confirmed, and is simpler than planned. No `was_hidden` handling and no switches are needed.
- **Linux and Windows**: open. The plan proceeds with option 1 and keeps the switch and `was_hidden(0)` fallback ready for those two platforms if their trial shows a hidden window going quiet.

## macOS smoke run of the CDP browser (2026-12-09)

The app's own `browser/{cdp,settle,outline,page,input,sound,tools,guard}.rs`, compiled into a throwaway binary inside a CEF debug bundle, against a local page with a form, a `contenteditable`, a long page and a cross-origin (`localhost` vs `127.0.0.1`) iframe. The window stays hidden throughout. 25 of 25 checks pass:

- attach before the first load; navigate, `loaded`, `settle`
- the outline lists the password field with role `password` and no value, and the iframe's button with `frame: "http://localhost:18790"`
- typing replaces and appends (`Ada L`); a password field is refused; a ref from an older read is `stale_ref`
- select by label; checkbox click; typing into `contenteditable`; `Meta+a`
- a trusted click changes the page; waiting for text and for a selector; a bad selector is `no_element`
- a click inside the cross-origin iframe lands; a far element is scrolled into view (y 1511) before the click; a wheel scroll back to 0
- PNG screenshot; a screencast frame from the hidden window
- Enter submits a form and the next document loads; history back; an unknown host is `unreachable` with `net::ERR_NAME_NOT_RESOLVED`

The first run found that a frame's document request ends in the frame's own session, which kept `settle` from ever finishing. In-flight requests are now keyed by request id alone (research R6).

## macOS runs of the finished browser (2026-12-10)

The same harness, now with `live.rs` and `downloads.rs`, against `tests/browser-site/` served on `localhost:8787` and `:8788`:

- **Fixtures, 8 of 8**: a trusted click and trusted typing on `trusted.html`; the field of `frame.html`'s frame from `:8788` listed with its origin, and typing into it; the closed shadow root of `shadow.html` read and typed into; `late.html`'s results found with `browser_wait` after `open` settled at about 0.5 s; the sign-in's password listed without a value, and typing into it refused. Same-site frames (`localhost:8787` and `:8788`) share the page's process, so their text is read through the page's frame tree.
- **Screencast across navigation**: frames keep coming after a same-site and a cross-site navigation. A start while the page is loading fails with "Not attached to an active page" and is now tried again. The freeze people saw (open page A, go to page B, the card stops) was the old watch's late stop ending the new watch's stream; starts and stops are now serialized per browser, and a stop waits until no card watches.
- **Pop-ups and downloads**: `on_new_window` fires for a `target=_blank` link, and a download goes from requested to finished with a path under CEF.
- **App checks**: `cargo test` 69 passed; `cargo clippy --all-targets` clean with and without the `shell` feature.
