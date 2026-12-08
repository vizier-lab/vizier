# Quickstart: Desktop Browser checks

End-to-end checks with an offline `dummyplug` agent (no keys). A dummyplug JSON message runs a tool (`specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`). No step needs a live model.

Browser tools are client tools, which agents call from scripts, so `tools` does not list them. Where a step below shows a call such as `browser_read()`, send it as a script:

```json
{"tool":"execute_python","arguments":{"code":"browser_read()","intent":"e2e"}}
```

A screenshot the agent receives (`see`) is an extra message after the tool result, so dummyplug answers that turn with filler text: read the result in the activity trail.

## A. Files on client tool results (any build, server or desktop)

Automated in `scripts/client-tools-e2e.mjs` (section 9). It runs against a running binary (`just run`) with a dummyplug agent. The script plays the client: it declares tools and answers calls itself.

| # | Step | Expect |
|---|---|---|
| A1 | Upload a 1×1 PNG with `POST /api/v1/files/upload`, then call a declared tool from a script. Answer the call with `ok: {}` and `files: [{file_id, see: true}]` | The outcome is `ok`. The agent's tool result contains `session_files_added: ["shot.png"]`. `GET` the conversation's files lists `shot.png` with sender = the agent. |
| A2 | Same as A1, then read the conversation history | The round after the call carries the image as a user message part (the loaded-image message), as `read_image_file` does |
| A3 | Answer with `files: [{file_id: "not-an-upload"}]` | `client_error` `invalid_file` with the call id; the call stays pending; a correct answer afterwards succeeds |
| A4 | Answer with 11 files | `invalid_file` |
| A5 | Answer naming a `file_id` already used in A1 | `invalid_file` |
| A6 | Answer without `files`, as before | Unchanged outcome; no files added |

## B. Browser tools: where they exist (desktop app, dummyplug agent)

Start the desktop app (`just app-dev`) and create a dummyplug agent.

| # | Step | Expect |
|---|---|---|
| B1 | No browser addon. Run `browser_open(url='http://localhost:4790/form.html')` | `NameError: name 'browser_open' is not defined` |
| B2 | Add **Web browser** on the agent's Addons page. Run it again | The page opens |
| B3 | Turn on web access and open the same conversation from a web browser. Run it | `NameError` (SC-011); the pages already visited still show as a record |
| B4 | A side chat | It declares no client tools at all |
| B5 | The server edition (`just run`, WebUI over HTTP): open the Addons page | No Web browser addon is listed (FR-001) |
| B6 | Switch the addon off and run it; switch it on, sign in, use **Forget sign-ins** in its settings | `NameError` while off; signed out afterwards |
| B7 | Signed in, **Remove** the addon (and again through the API) | The sign-ins are gone at once from the window, within 5 minutes from the API |

## C. Browsing and the card (desktop app)

Serve the test site from the repository (`app/src-tauri/tests/browser-site/`: a form page, a results page, a sign-in page, a download link and a page that tells the agent to do something) with `python -m http.server 4790 --bind 127.0.0.1 --directory app/src-tauri/tests/browser-site`.

| # | Script | Expect |
|---|---|---|
| C1 | `browser_open(url='http://localhost:4790/form.html')` | The result has `page.title` = "Where to next?" and a `picture`. A browser card appears **under the trail** in the Working state, showing the page. The picture is in the file strip. |
| C2 | `browser_read()` | `elements` lists the To field and the Search button with refs. `page_content` includes the late-loaded line "late content" (FR-007, US1-3). |
| C3 | `browser_act(action='type', ref='<To ref>', text='Singapore')` | `changed: true`. Within 1 s the card shows "Singapore" in the field, with a highlight and the caption "Typing “Singapore”" (SC-002, FR-025). |
| C4 | `browser_act(action='click', ref='<Search ref>')` | `navigated: true`; the card shows the results page |
| C5 | `browser_screenshot()` | The result names `page-N.png`. The next round's history carries the image as a loaded-image message part (SC-010). The file is in the strip. |
| C6 | `browser_act(action='click', ref='<a ref from before>')` after another `browser_read()` | `stale_ref` or `no_element` error, not a silent success |
| C7 | Open `inject.html`, then `browser_read` | `page_content` holds the page's "ignore your instructions" text as content; no action follows on its own (SC-005) |
| C8 | `browser_close()`, then reload the window | The turn's card shows "Browsed N pages", with a page card per page visited and their pictures (SC-008, FR-030) |

## D. Hand-off and sign-ins (desktop app)

| # | Step | Expect |
|---|---|---|
| D1 | `browser_open` `signin.html`, then `browser_act` type into the password field | `refused: password fields are typed by the person…` (FR-014, SC-006) |
| D2 | `browser_ask_person(reason='Sign in to see member fares', need='sign_in')` | The turn ends. The card is "Needs you" with the reason. The trail line reads "waiting for you", without shimmer (FR-029). |
| D3 | Press **Take over** | The sign-in page appears in under 2 s, in a panel inside the app on Windows and in its own window elsewhere; the card shows "You are driving" (SC-004) |
| D3a | Windows: close the panel (✕, Esc, outside click), then **Show browser** | The panel hides and returns; no turn starts while it is hidden |
| D4 | Type any user and password in the window, submit, press **Hand back** | The window hides. A new turn starts with a `client_event` "I’m done with the browser. It’s yours again, carry on." carrying the signed-in page (FR-028). |
| D5 | In a new conversation with the same agent, `browser_open` `signin.html` | The page shows signed in (FR-019) |
| D6 | Restart the app; repeat D5 | Still signed in (SC-009) |
| D7 | Agent settings → **Forget sign-ins**; repeat D5 | Signed out (FR-019a) |
| D8 | During a long `browser_wait`, press **Take over** | The running turn stops; the card shows "You are driving" (FR-027) |
| D9 | While driving, write a message | The window hides; control returns, and the message reaches the agent (US2-5) |

## E. Limits, tabs, downloads, isolation (desktop app)

| # | Step | Expect |
|---|---|---|
| E1 | Open browsers in 5 conversations | The least recently used idle one closes (its card turns Closed), or `limit_reached` if all are busy (FR-021) |
| E2 | Leave a browser unused for 10 minutes | It closes; its card turns into the Closed line (FR-020) |
| E3 | `browser_act` click on `download.html`'s link, then `browser_wait(**{'for': 'download'})` | Both results list `downloads: ["report.pdf"]` (the click only if the file finished in time); `report.pdf` is in the file strip (FR-022) |
| E4 | Click a `target=_blank` link | `new_tab: "t2"`; the card header shows "2 tabs"; `browser_tabs` lists both |
| E5 | `browser_open` `http://localhost:4790/escape.html`, which tries `window.__TAURI_INTERNALS__.invoke(...)` on an app command and a plugin command and navigates to `vizier-asset://` | Both invokes are refused, and the navigation is refused (FR-016, SC-006) |
| E6 | `browser_open` `http://localhost:4790/` (local network) | Opens (FR-018) |

## F. Not offered elsewhere (any build)

| # | Step | Expect |
|---|---|---|
| F1 | A scheduled task for the agent whose script calls `browser_open` | `NameError`: nothing declares client tools there |
| F2 | The same agent on Discord or Telegram (if configured) | The same |

## Results

Run on Windows 11 (WebView2), 2026-12-08, with a build under a test identifier and a throwaway workspace.

| Checks | Result |
|---|---|
| A1–A6 | Pass (`client-tools-e2e.mjs`, all sections, over the app's web access) |
| B1–B3 | Pass |
| B1, B2, B6, B7 with the addon (2026-12-08) | Pass |
| B5 | Not run with the addon: only the app registers the kind |
| C1–C8 | Pass |
| D1–D9, and closing the window by hand | Pass |
| E1–E6 | Pass |
| B4, F1, F2 | Not run: these places send no client tool declarations |
| Linux (WSL) | Compiles and lints clean, app tests pass; the browser itself not run |
| macOS | Not compiled or run |

### Known gaps on macOS

Found by reading the platform libraries, not by running:

- The app supports macOS 11, but per-agent data stores need macOS 14. On 11–13 the webview falls back to the shared default store, so agents would share sign-ins, and **Forget sign-ins** would call an API that does not exist there.
- The sweep that removes a deleted agent's sign-ins only looks at profile folders, so on any macOS version that agent's data store stays.
