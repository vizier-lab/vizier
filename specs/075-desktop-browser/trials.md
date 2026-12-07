# Trials: Desktop Browser

**Date**: 2026-12-07 · **Platform run**: Windows 11 (WebView2), Tauri 2.12.5, wry 0.57.1
**Not run**: Linux (WebKitGTK) and macOS (WKWebView). For now we assume they behave like Windows; re-check them before the feature ships.

These were the three questions the spec asked to settle before planning, plus a fourth on keeping sign-ins per agent (FR-019). A throwaway example program opened webview windows on a local test page, measured them and saved pictures. It is not in the repository.

## 1. Getting results back from a page

Tauri's `eval_with_callback` (native `ExecuteScript` on WebView2) returns the script's last value as JSON.

| Case | Result |
|---|---|
| String, object, `null` | Returned as JSON, correctly |
| `undefined` | `null` |
| A DOM node | `{}` |
| Latency, 50 calls | p50 0.19 ms, p95 0.29 ms, max 0.51 ms |
| 2 MB string | Returned in full in 46 ms |
| A page that replaces `JSON.stringify` | Result still correct: serialization is native, not the page's |
| A thrown exception | Empty string: the callback fires, but the error is lost |
| A syntax error | Empty string |
| A promise or `async` function | `{}`: the native call does not await |
| Start async work, park its result on `window`, poll | Works: the result arrived 8 ms after a deliberate 200 ms wait, polling every 20 ms |

**For the plan:**
- Wrap every script in `try { … } catch (e) { return { err: String(e) } }`, and treat an empty string as "the page could not run it".
- Async work (waiting for an element, for the page to settle) uses start-then-poll, with an id per call. No IPC channel is needed, so the agent's page gets no capability (FR-016).

## 2. A browser that is not on screen

The same page in five windows: visible, created hidden, off screen at (-20000, -20000), minimized, and shown then hidden.

| Measure | All five windows |
|---|---|
| `document.visibilityState` | `visible` |
| Animation frames in 1 s | 60 |
| 100 ms timer ticks in 1 s | 10 of 10 (no throttling) |
| Layout after a click | Updated (button width 67 → 344 px) |
| Picture before and after the click | Both real renders, and different from each other |

**For the plan:** the agent's browser can be an ordinary **hidden window**, shown only for take over (FR-027). No off-screen tricks are needed.

**Watch:** the page believes it is visible and keeps animating at full rate. That's good for fidelity, but it costs CPU while the browser is open. This supports the idle close (FR-020) and the cap on open browsers (FR-021).

## 3. Taking a picture of the page

On Windows, WebView2's `CapturePreview` (PNG) worked through Tauri's `with_webview` → `controller().CoreWebView2()`, with an in-memory stream.

| Measure | Result |
|---|---|
| Time per picture | 47–78 ms (debug build) |
| Size (1000×640, simple page) | 8–12 KB PNG |
| Hidden, off-screen or minimized window | Works, real content |

**For the plan:**
- At about 60 ms a picture, the card's "at least twice a second" (FR-024) is easy; 5–10 a second is possible while someone watches.
- The per-OS shim is one function: WebView2 `CapturePreview` on Windows, WKWebView `takeSnapshot` on macOS, WebKitGTK `snapshot` on Linux (written, not run).
- It needs `webview2-com` (already in the lock through wry) and the `windows` features `Win32_System_Com` and `Win32_UI_Shell` in the app crate.

## 4. Profiles: sign-ins per agent

Two windows with different `data_directory`s, plus one with the app's default.

| Check | Result |
|---|---|
| Cookie and `localStorage` set in profile A, read in B | Empty: kept apart |
| Read in the app's default profile | Empty: the app's own storage is untouched (FR-016) |
| Profile A closed and reopened | Both cookie and `localStorage` kept (FR-019) |

**For the plan:**
- One data directory per agent, under the workspace.
- Forget sign-ins (FR-019a) closes that agent's windows, then deletes the directory.

## Security notes

- **Tauri's internals are visible to the page.** `window.__TAURI_INTERNALS__` is defined on the agent's pages. Calling a plugin command (`plugin:app|version`) was refused because the window has no capability ("not allowed on window … allowed on: main, URL: local"). The plan must confirm that the **app's own commands** (its `invoke_handler`) are refused for these windows too. The trial registered none, so it didn't test them. Sites can also see the object and recognize the app; that's acceptable, but worth knowing.
- **The initialization script runs before the page's scripts.** The page saw our marker, and the real built-ins we stashed stayed usable after the page replaced `JSON.stringify` and `Array.prototype.map`. The agent's page script should use only references it captured at that point.

## Build note

A Tauri **example or test binary** on Windows fails to start (`0xC0000139`, entry point not found) unless it embeds the Common Controls v6 manifest. `tauri-build` links that manifest into the app's binaries only. Any test harness that opens webviews needs `cargo:rustc-link-arg-<target>=/MANIFESTDEPENDENCY:…Common-Controls…` in `build.rs`.
