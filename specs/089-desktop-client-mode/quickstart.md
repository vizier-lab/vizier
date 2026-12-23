# Quickstart: desktop client mode end to end

Everything runs offline. The "server" is a second Vizier: `just run` with `dev.vizier.yaml` on port 9999, with a `dummyplug` provider and two agents, `atlas` and `hearth`, and two users, `admin` and `sam` (default role). The app runs with `just app-dev`. The automated versions live in `app/src-tauri/tests/remote.rs`, which uses the engine's opt-in web access as the server, as `smoke.rs` already does. No step needs a real model.

## 1. First run against a server (US1)

1. Quit the app and move its config folder aside (macOS: `~/Library/Application Support/rs.vizier.app`), then start it. **Expect**: the first-run choice, "On this computer" / "On a server" (mockups/first-run.html).
2. Choose "On a server", enter `localhost:9999`. **Expect**: no certificate step and no HTTP warning (loopback), then the sign-in form whose server card shows `Vizier <version> · API 1.0`, and the status line "Server online" with the board's dot live.
   Then Back, and enter `localhost:1`. **Expect**: "Nothing answered" under the field, still on the address step.
3. Sign in as `sam` with a wrong password. **Expect**: the server's refusal text. Then the right password. **Expect**: Home on the server with `atlas` and `hearth` on the rail. The avatar has an "L" tile (label "localhost").
4. Check the server's audit or usage for that request. **Expect**: recorded as `sam`, method network, not desktop.
5. `security find-generic-password -s rs.vizier.app` (macOS) shows an entry. Open the app's DevTools and check `localStorage`. **Expect**: no token key.

## 2. A chat through the app (US1-7, FR-011)

In `atlas`, send `hello`. **Expect**: a streamed dummyplug reply. Send `tools`, then `shell_exec`, then `{"command":"sleep 20"}`, and press Stop. **Expect**: the turn stops. Upload a 5 MB `.mp4`, open it and seek to the middle. **Expect**: playback resumes from there (ranged reads through `vizier-asset`).

## 3. Switching (US5)

1. Account menu → "Set up This computer". **Expect**: local owner setup, then This computer is active. The menu lists This computer and localhost.
2. Make a local scheduled task that runs in 1 minute, switch to localhost, and wait. **Expect**: a native notification from the local task. Clicking it switches to This computer and opens the run.
3. Switch back and forth 5 times, timing each. **Expect**: no password, each lands on that account's last page, under 3 s to the server and under 1 s to local.
4. On the server, change `sam`'s password. Then make any request from the app. **Expect**: the menu shows localhost as "Signed out". Picking it asks for the password only.

## 4. Losing the server (US6)

Stop the server while a chat is open. **Expect**: the offline banner "Vizier can't reach localhost:9999". Start it again. **Expect**: the banner clears and a new `hello` streams, with no reload.

## 5. Version and certificate (US6-3, 4, 5)

Covered by `tests/remote.rs` rather than by hand:

- `incompatible_server_is_refused`: a stub server reporting `api_version` 2.0, then 1.0 to an app requiring 1.1, then no `api_version`. **Expect**: `incompatible_server` each time, with both versions.
- `newer_minor_is_accepted`: a stub reporting 1.5 to an app requiring 1.0. **Expect**: accepted.
- `self_signed_asks_then_pins`: the TLS listener with test cert A. **Expect**: `certificate_untrusted` with A's SHA-256. Then add with `trust_sha256 = A`. **Expect**: success.
- `changed_certificate_is_refused`: the same account, now serving cert B. **Expect**: `certificate_changed` and no login request in the server's log.

## 6. The browser on a server (US4)

1. As `admin` on the server's own WebUI in a browser, add the Web browser connection to `atlas`. **Expect**: it is listed, with the "desktop app" description.
2. In the app as `sam`, in `atlas`, send `tools`, `browser_open`, `{"url":"http://127.0.0.1:<site>/"}` (the test site from `tests/browser-site`). **Expect**: the card shows the page; take over works.
3. `tools`, `browser_download` on the site's file link. **Expect**: the file appears in the conversation's files on the server (`GET /agents/atlas/…/files` from the browser WebUI).
4. In the server's browser WebUI, send the same `browser_open`. **Expect**: the tool is unknown for that turn.
5. Check `<cache>/rs.vizier.app/cef/`. **Expect**: one `agent-<key>-atlas` folder whose key differs from the local workspace's.
6. Stop the server and wait for the sweep (or trigger it in the test). **Expect**: the folder is kept.

## 7. Never set up locally (US5-9)

With the config folder moved aside again, choose only "On a server". **Expect**: no workspace folder created under the app's data dir, and no `vizier.lock`.
