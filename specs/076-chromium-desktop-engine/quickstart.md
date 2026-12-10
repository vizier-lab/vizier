# Quickstart: checking 076

Run on macOS, Linux and Windows. Prerequisites: `just install`. The first `just app-dev` downloads CEF (about 1 GB, cached). macOS also needs CMake and Ninja; Linux needs GTK 4 development packages.

## 1. The engine

1. `just app-dev`. The window opens on the WebUI.
2. In DevTools (F12 in a debug build), `navigator.userAgentData.brands` lists Chromium 154.
3. Tray, a notification, a `vizier://` deep link, a file dialog and a second launch (single instance) all behave as before.
4. Switch theme: the view transition plays in the desktop window (R13).

## 2. The agent's browser through dummyplug

Use an agent with the dummyplug provider and the **Web browser** addon. Serve the fixtures: `npx http-server app/src-tauri/tests/browser-site -p 8787`, plus a second origin on `-p 8788` for `frame.html`. Then send these messages to the agent, each followed by its JSON (`specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`):

| Send | Expect |
|---|---|
| `browser_open` `{"url":"http://localhost:8787/trusted.html"}` | Card appears under the trail and shows the page live |
| `browser_read` `{}` | Outline lists the button with a ref |
| `browser_act` `{"ref":"<button ref>","action":"click"}` | The page reads "trusted click"; the card shows it within a fraction of a second |
| `browser_open` `{"url":"http://localhost:8787/frame.html"}` then `browser_read` | The cross-origin frame's field is listed, with `frame: "http://localhost:8788"` |
| `browser_act` type into that field | The text appears in the frame |
| `browser_open` `.../shadow.html` then `browser_read` | The field inside the closed shadow root is listed |
| `browser_open` `.../late.html` | Returns once the page is still (the 1.5 s timer cannot be seen), then `browser_wait` for the results' text sees them |
| `browser_open` `.../signin.html`, then `browser_act` type into the password field | `refused`, and the outline shows no password value |
| `browser_screenshot` `{}` | A PNG comes back as a conversation file the agent sees |

## 3. The card

- **Still page**: while the page is still, the app logs no frames (`RUST_LOG=vizier_app::browser::live=debug`).
- **Scrolling**: scroll a long page through `browser_act`. The card moves smoothly at a rate comparable to the window.
- **Off screen**: scroll the card out of view, and the frames stop. Scroll back, and they resume.

## 4. Sign-ins and profiles

- **Separate sign-ins**: two agents sign in on `signin.html` as different users; each sees only its own (works on macOS 11–13 too).
- **Forget sign-ins**: removes `<cache>/rs.vizier.app/cef/agent-<workspace key>-<agent id>/`.

## 5. The update

1. Install the last WebKit release, add an agent with browser sign-ins, then update through the in-app updater.
2. All conversations, agents and files are present.
3. The "sign in again" notice shows once; `<workspace>/.runtime/browser/` is gone.
4. **Windows**, and an AppImage on Ubuntu 24.04 without the AppArmor exception: the sandbox notice shows once.
