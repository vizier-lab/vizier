# Quickstart: verify 073 end to end

## Setup

- **Driver agents**: offline `dummyplug` agents (no keys): **Archivist** (with the Shell addon) and **Scout** (no Shell, no HTTP tools).
- **Driving the steps**: each `{…}` is the dummyplug §3 JSON request and its reply the §4 tool-result echo (`specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`). `S(code)` means `{"tool":"execute_python","arguments":{"intent":"test","code":"<code>"}}` with the code JSON-escaped, as in spec 072's quickstart.
- **Fixtures** (in `crates/vizier-core/tests/fixtures/app-assets/`): `lib.js` (`export const answer = 42;`), `dot.png` (1×1 PNG), `data.bin` (16 bytes), `tone.wav` (1 s), `add.wasm` (exports `add(a,b)`).
- **The app** `A`: an app made in spec 072 §1 with page `H0 = <div id=out></div>`.
- **Automated runs**: (T) = `cargo test -p vizier-core --features subapp --test dummyplug_e2e apps` and `cargo test -p vizier-http --test apps --test ui_frames`, with `RuntimeOptions.apps = true` on a temporary workspace. (UI) = the desktop app (`just app-dev`) or its web access in the built-in browser.

## 0. Spike (research R11; before building on the policy)

| Where | Do | Expect |
|---|---|---|
| (UI) Windows, macOS, Linux webview; Chrome | serve a sandboxed test frame from `/x/{t}/` with the app policy; load a module, a font, `fetch`, a worker and `instantiateStreaming` from `/x/{t}/`; fetch `/x/other/a.js` and `/api/v1/utils/capabilities` | the first five load; the last two are blocked with `securitypolicyviolation` |

## 1. Stage and save, several files (Stories 1 and 2)

| Step | Send | Expect |
|---|---|---|
| (T) | `context` in A's chat; `S(describe_tool_function("app_edit"))` | tools list `app_write … app_save, app_discard`, no `app_edit`; the call answers as a retired tool; `describe_tool_function("app_save")` returns the guide |
| (T) | `S(app_migrate(sql="CREATE TABLE spend (month TEXT PRIMARY KEY, total REAL NOT NULL)"))` | `status: staged`, `base_version: 1`, `staged.migrations: 1`; `GET /apps/{id}` still `latest_version: 1`; table `spend` does not exist yet |
| (T) | `S(app_write(path="src/main.js", content="import {answer} from './lib/answer.js'; out.textContent = answer;"))`, `S(app_write(path="lib/answer.js", content="export const answer = 42;"))` | `staged.files.added` lists both |
| (T) | `S(app_patch(path="index.html", edits=[{"find":"</div>","replace":"</div><script type=module src=./src/main.js></script>"}]))` | `staged.files.changed = ["index.html"]` |
| (T) | `S(app_read(path="index.html"))` / `S(app_read(path="index.html", version=1))` | `staged: true` with the script tag / `staged: false` without it |
| (T) | open a frame of A now | the saved v1 page; `GET …/src/main.js` → `404` (staged files are never served) |
| (T) | `S(app_read(part="staged"))` | base 1; 2 added, 1 changed; 1 migration |
| (T) | `S(app_save())` | `status: saved`, `version: 2`, `migrations_applied: [n]`, `files.added` both, `files.changed: ["index.html"]`; one verification (`clean` with a tab open); `spend` exists; `S(app_read(part="staged"))` → nothing staged |
| (T) | `S(app_save())` again | `nothing_staged` |
| (T) | `S(app_patch(path="lib/answer.js", edits=[{"find":"42","replace":"43"}]))`, `S(app_save())` | `version: 3`; `files.changed = ["lib/answer.js"]`; `S(app_read(version=3, diff_from=2))` → `files_changed.changed = ["lib/answer.js"]`, page diff empty |
| (T) | the manifests of v2 and v3 | `src/main.js` has the same `sha256` in both; `apps/{id}/assets/` holds 3 blobs, not 4 |
| (T) | `S(app_remove(path="nope.js"))` after staging a write | `file_not_found`; the earlier write is still staged |
| (T) | `S(app_write(path=p, content="x"))` for `../x.js`, `/x.js`, `a.js`, `C:x.js`, `x.html` | `file_path_invalid` ×4, `file_html` |
| (T) | `S(app_remove(path="index.html"))` | `page_required` |
| (T) | `S(app_patch(path="lib/answer.js", edits=[{"find":"zzz","replace":"y"}]))` | `edit_not_found` with `"path":"lib/answer.js"` |
| (T) | `S(app_manifest(page_callable={"add":["nope"]}))`, then `S(app_save())` | staged; save → `invalid` naming `nope`; still staged; `S(app_discard())` → `discarded`, nothing staged |
| (T) | `S(app_migrate(sql="CREATE TABLE spend (x)"))`, `S(app_save())` | `migration_failed`; `latest_version` unchanged; still staged; discard |
| (T) | stage a write in conversation 1; open conversation 2 of A; `context` | `## App state` shows `staged on v3: 1 file added …`; `S(app_read(part="staged"))` shows it |
| (T) | stage a change; in the test, add a version through `Apps::save` directly (as a second save would); then `S(app_save())` | `stale_base` with `base_version` and `latest`; still staged; `S(app_discard())` and restage → `saved` |
| (T) | stage a write; restart the runtime; `S(app_read(part="staged"))` | still staged |
| (T) | stage a write; switch the driver to **Scout**; in Scout's turn `S(app_read(part="staged"))`, `S(app_save())` | staged; `saved` |
| (T) | stage a write; lock the app; `S(app_write(…))` / `S(app_save())` / `S(app_read(path=…))` / `S(app_discard())` | `locked` / `locked` / content / `discarded` |
| (T) | a function whose script calls `app_write` / `app_save` | manifest problem (`app_change_in_function`) when staged |
| (T) | page references `./src/missing.js`, save with a tab open | version saved; verification `problems` lists `Could not load …/src/missing.js` |
| (T) | `context` | `## App state` shows `files: 3, …` |
| (T) | a new draft: `S(app_write(path="lib/a.js", content="x"))`, `S(app_save())` | `invalid` / `page_required`; then `S(app_write(path="index.html", content=H0))`, `S(app_save())` → `version: 1` |

## 2. Any library or media (Story 3)

| Step | Send | Expect |
|---|---|---|
| (T) | upload `dot.png`, `data.bin`, `tone.wav`, `add.wasm` to the app chat; `S(app_promote(path="img/dot.png", file="dot.png"))` and the same for `bin/data.bin`, `audio/tone.wav`, `wasm/add.wasm`; `S(app_save())` | `saved`; `app_read(part="files")` types `image/png`, `application/octet-stream`, `audio/wav`, `application/wasm` |
| (T) | `S(app_promote(path="x.png", file="nope.png"))` | `session_file_not_found` |
| (T) | promote a file, delete that session file, then `S(app_save())` | `saved` (bytes were copied at staging) |
| (T) | delete the uploaded session files, then `GET` each file through a fresh ticket | all `200` with the original bytes |
| (T) | `S(app_patch(path="img/dot.png", …))` / `S(app_read(path="img/dot.png"))` | `file_not_text` / type and size, no `content` |
| (T, Archivist) | `S` running the shell to write `dist/app.js` + `dist/app.css`, then `load_path_as_session_file` for each, `app_promote` both, `app_save` | `saved`; both files present |
| (UI) | a page that imports `lib/three.module.js` (promoted from a saved copy), fetches `bin/data.bin`, draws `img/dot.png` from CSS `url()`, plays and seeks `audio/tone.wav`, runs `add.wasm` via `instantiateStreaming`, and starts a worker from `src/worker.js` | everything works; no `securitypolicyviolation`; network off on the machine: still works |
| (T) | switch the driver to **Scout**; `GET /apps/{id}` requirement check; open the app | `ok`, no shell or HTTP item listed; the app runs |

## 3. Versions and rollback (Story 4)

| Step | Send | Expect |
|---|---|---|
| (T) | `POST /apps/{id}/current {"version":2}`; open a frame ticket; `GET …/lib/answer.js` | the v2 content (`42`); `GET …/img/dot.png` (added later) → `404` |
| (T) | back to the latest; same `GET` | the latest content |
| (T) | stage a change, then `DELETE /apps/{id}` | `apps/{id}/` has no blobs left; no `app_staged` row |
| (T) | an app made before this feature (manifest without `assets`) | opens; `app_read(part="files")` → only `index.html`; the frame works as before |

## 4. Sandbox (Story 5)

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

## 5. Desktop scheme (FR-028)

| Step | Do | Expect |
|---|---|---|
| (UI) `just app-dev` | open an app with assets; inspect the frame's URL | `http://vizier-app.localhost/{ticket}/` on Windows (`vizier-app://localhost/{ticket}/` elsewhere) |
| (UI) | from devtools of the frame: `fetch('/api/v1/utils/capabilities')` on the scheme origin | `404` from the scheme handler (never dispatched) |
| (UI) | a reply page in a chat | still served from `vizier-asset`, unchanged |
| (UI) | restart the runtime from settings with an app open; then trigger a lazy import | the app frame reloaded with a new ticket; the import works |
| (UI) | leave an app open 8 h (or advance the ticket clock in a debug build), then trigger a lazy import | loads (SC-006) |

## 6. Web access (Story 6)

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
