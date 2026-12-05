# Quickstart: verify 073 end to end

## Setup

- **Driver agents**: offline `dummyplug` agents (no keys): **Archivist** (with the Shell addon) and **Scout** (no Shell, no HTTP tools).
- **Driving the steps**: each `{…}` is the dummyplug §3 JSON request and its reply the §4 tool-result echo (`specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`). `S(code)` means `{"tool":"execute_python","arguments":{"intent":"test","code":"<code>"}}` with the code JSON-escaped, as in spec 072's quickstart.
- **Fixtures** (in `crates/vizier-core/tests/fixtures/app-assets/`): `lib.js` (`export const answer = 42;`), `dot.png` (1×1 PNG), `data.bin` (16 bytes), `tone.wav` (1 s), `add.wasm` (exports `add(a,b)`).
- **The app** `A`: an app made in spec 072 §1 with page `H0 = <div id=out></div>`.
- **Automated runs**: (T) = `cargo test -p vizier-core --features subapp --test dummyplug_e2e apps_assets` and `cargo test -p vizier-http --test apps --test ui_frames`, with `RuntimeOptions.apps = true` on a temporary workspace. (UI) = the desktop app (`just app-dev`) or its web access in the built-in browser.

## 0. Spike (research R11; before building on the policy)

| Where | Do | Expect |
|---|---|---|
| (UI) Windows, macOS, Linux webview; Chrome | serve a sandboxed test frame from `/x/{t}/` with the app policy; load a module, a font, `fetch`, a worker and `instantiateStreaming` from `/x/{t}/`; fetch `/x/other/a.js` and `/api/v1/utils/capabilities` | the first five load; the last two are blocked with `securitypolicyviolation` |

## 1. Several files (Story 1)

| Step | Send | Expect |
|---|---|---|
| (T) | `S(app_edit(base_version=1, edits=[{"find":"</div>","replace":"</div><script type=module src=./src/main.js></script>"}], assets=[{"op":"write","path":"src/main.js","content":"import {answer} from './lib/answer.js'; out.textContent = answer;"},{"op":"write","path":"lib/answer.js","content":"export const answer = 42;"}]))` | `status: saved`, `version: 2`, `assets.added` = both paths; verification `clean` with a tab open |
| (T) | `S(app_read(path="src/main.js"))` | `content` is exactly the text written; no `page` in the result |
| (T) | `S(app_read(part="assets"))` | two entries with `text/javascript` and sizes |
| (T) | `S(app_edit(base_version=2, assets=[{"op":"edit","path":"lib/answer.js","edits":[{"find":"42","replace":"43"}]}]))` | `version: 3`; `assets.changed = ["lib/answer.js"]`; `S(app_read(diff_from=2))` → `assets_changed.changed = ["lib/answer.js"]`, page diff empty |
| (T) | the manifests of v2 and v3 | `src/main.js` has the same `sha256` in both; the blob folder `apps/{id}/assets/` holds 3 blobs, not 4 |
| (T) | `S(app_edit(base_version=3, assets=[{"op":"write","path":"a.js","content":"x"},{"op":"remove","path":"nope.js"}]))` | `status: invalid`, one `asset_not_found` for index 1; `latest_version` still 3; `a.js` not in any manifest |
| (T) | `… assets=[{"op":"write","path":"../x.js",…}]`, `"/x.js"`, `"a\\b.js"`, `"C:x.js"`, `"x.html"`, the same path twice | `asset_path_invalid` ×4, `asset_html`, `asset_path_repeated` |
| (T) | `S(app_edit(base_version=3, assets=[{"op":"edit","path":"lib/answer.js","edits":[{"find":"zzz","replace":"y"}]}]))` | `edit_not_found` with `"path":"lib/answer.js"` |
| (T) | page references `./src/missing.js`, open tab | version saved; verification `problems` lists `Could not load …/src/missing.js` |
| (T) | `context` in the app chat | `## App state` shows `assets: 2 files, …` |
| (T) | lock the app, `S(app_edit(…assets…))` / `S(app_read(path="src/main.js"))` | `status: locked` / content returned |

## 2. Any library or media (Story 2)

| Step | Send | Expect |
|---|---|---|
| (T) | upload `dot.png`, `data.bin`, `tone.wav`, `add.wasm` to the app chat; `S(app_edit(base_version=N, assets=[{"op":"promote","path":"img/dot.png","file":"dot.png"}, … "bin/data.bin", "audio/tone.wav", "wasm/add.wasm"]))` | `saved`; types `image/png`, `application/octet-stream`, `audio/wav`, `application/wasm` |
| (T) | `S(app_edit(…, assets=[{"op":"promote","path":"x.png","file":"nope.png"}]))` | `asset_file_not_found` |
| (T) | delete the uploaded session files, then `GET` each asset through a fresh ticket | all `200` with the original bytes |
| (T) | `S(app_edit(…, assets=[{"op":"edit","path":"img/dot.png",…}]))` / `S(app_read(path="img/dot.png"))` | `asset_not_text` / type and size, no `content` |
| (T, Archivist) | `S` running the shell to write `dist/app.js` + `dist/app.css`, then `load_path_as_session_file` for each, then `app_edit` promoting both | `saved`; both assets present |
| (UI) | a page that imports `lib/three.module.js` (promoted from a saved copy), fetches `bin/data.bin`, draws `img/dot.png` from CSS `url()`, plays and seeks `audio/tone.wav`, runs `add.wasm` via `instantiateStreaming`, and starts a worker from `src/worker.js` | everything works; no `securitypolicyviolation`; network off on the machine: still works |
| (T) | switch the driver to **Scout**; `GET /apps/{id}` requirement check; open the app | `ok`, no shell or HTTP item listed; the app runs |

## 3. Versions and rollback (Story 3)

| Step | Send | Expect |
|---|---|---|
| (T) | `POST /apps/{id}/current {"version":2}`; open a frame ticket; `GET …/lib/answer.js` | the v2 content (`42`); `GET …/img/dot.png` (added later) → `404` |
| (T) | back to the latest; same `GET` | the latest content |
| (T) | `DELETE /apps/{id}` | `apps/{id}/` has no blobs left |
| (T) | an app made before this feature (manifest without `assets`) | opens; `app_read(part="assets")` → `[]`; the frame works as before |

## 4. Sandbox (Story 4)

| Step | Do | Expect |
|---|---|---|
| (T) | `GET /ui-frames/{ticket}/` of an app | `Content-Security-Policy` contains `connect-src {prefix}` with this ticket's prefix, `'wasm-unsafe-eval'`, `sandbox allow-scripts`, no `allow-same-origin`, no `'self'` (unless the fallback was taken) |
| (T) | `GET /ui-frames/{reply-page ticket}/` | `FRAME_CSP` exactly as before |
| (T) | asset `GET` headers | `Access-Control-Allow-Origin: *`, `nosniff`, `Cross-Origin-Resource-Policy: cross-origin`, the right `Content-Type`; `Range: bytes=0-3` → `206` |
| (T) | `GET /ui-frames/{app A ticket}/{a path of app B}` | `404` |
| (T) | `GET /ui-frames/{reply-page ticket}/x.js` | `404` |
| (T) | an asset `GET` 20 minutes after minting (clock advanced) | `200`; the document `GET` with the same ticket → `404` |
| (UI) | from the page: `fetch('/api/v1/utils/capabilities')`, `fetch('<other app prefix>/x.js')`, `localStorage`, `document.cookie`, `parent.document` | each refused or throws; the kit reports the policy blocks |
| (UI) | an asset script calls `vizier.db.query(…)`, `vizier.fn.call(…)` | works as from the page |

## 5. Desktop scheme (FR-020)

| Step | Do | Expect |
|---|---|---|
| (UI) `just app-dev` | open an app with assets; inspect the frame's URL | `http://vizier-app.localhost/{ticket}/` on Windows (`vizier-app://localhost/{ticket}/` elsewhere) |
| (UI) | from devtools of the frame: `fetch('/api/v1/utils/capabilities')` on the scheme origin | `404` from the scheme handler (never dispatched) |
| (UI) | a reply page in a chat | still served from `vizier-asset`, unchanged |
| (UI) | restart the runtime from settings with an app open; then trigger a lazy import | the app frame reloaded with a new ticket; the import works |
| (UI) | leave an app open 8 h (or advance the ticket clock in a debug build), then trigger a lazy import | loads (SC-006) |

## 6. Web access (Story 5)

| Step | Do | Expect |
|---|---|---|
| (UI) | turn on web access, open the same app in the built-in browser | every asset loads; behaviour as in the window; §4 UI checks hold |

## 7. Quality gates

```sh
cargo clippy --workspace --all-targets          # zero warnings (Linux/WSL)
(cd app && cargo clippy --all-targets)          # zero warnings
cargo test -p vizier-core --features subapp
cargo test -p vizier-http --test apps --test ui_frames
just web-check
node --test scripts/ui-kit-reference.test.mjs
```
