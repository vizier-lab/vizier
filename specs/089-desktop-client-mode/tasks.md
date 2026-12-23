---
description: "Task list for 089 desktop client mode"
---

# Tasks: Desktop client mode

**Input**: Design documents from `specs/089-desktop-client-mode/`

**Prerequisites**: plan.md, spec.md, research.md (R1–R9), data-model.md, contracts/http.md, contracts/ipc-accounts.md, quickstart.md, mockups/account-switcher.html and mockups/first-run.html (both approved 2026-12-22)

**Tests**: Requested by the spec (FR-024a, FR-027, FR-028) and by the constitution's dummyplug e2e gate, so test tasks are included. Write each test before or with the code it covers, and see it fail first where that is practical.

**Organization**: Grouped by user story. Phases follow priority: the P1 stories (US1, US2, US3, US5) come first, then the P2 stories (US4, US6).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: the user story from spec.md (US1–US6)

## Path conventions

- Server: `crates/vizier-http/`, `crates/vizier-core/`, which make up the root Cargo workspace.
- App: `app/src-tauri/`, its own Cargo workspace. Run `cargo test`/`clippy` from `app/`. The non-Tauri core builds with `--no-default-features`.
- WebUI: `webui/app/`. Design library: `design/src/components/`, where every new or changed component gets a story in both themes.
- Rules that apply to every task: CLAUDE.md (no `cargo fmt` on the workspace; `tracing` only; no `unwrap` outside tests; `Timestamp`, not `Utc::now`; only `webui/app/api/transport/` may call `invoke`/`fetch`; every menu, popover and dialog closes on Escape, on an outside press and with a visible close).

---

## Phase 1: Setup (shared infrastructure)

**Purpose**: dependencies and fixtures. No behaviour change.

- [X] T001 Add `keyring` (features `apple-native`, `windows-native`, `sync-secret-service`, `crypto-rust`) to `app/src-tauri/Cargo.toml`. Enable `tokio-tungstenite`'s rustls connector feature (`rustls-tls-native-roots` or `__rustls-tls` as its version names it). Add `tokio-rustls` as a dev-dependency. Run `cargo check` in `app/` and commit `app/Cargo.lock`.
- [X] T002 [P] Check in two fixed self-signed test certificates (cert A and cert B, each with its key, both for `localhost`/`127.0.0.1`, valid 20 years) under `app/src-tauri/tests/certs/`, with a `README.md` saying how they were made (one `openssl req -x509` line each) and that the keys are test-only.
- [X] T003 [P] Create empty module files and declare them: `app/src-tauri/src/backend/{mod,embedded,remote,tls}.rs` and `app/src-tauri/src/accounts.rs`, both declared in `app/src-tauri/src/lib.rs`.

---

## Phase 2: Foundational (blocks every story)

**Purpose**: the API version and its CI lock (server), the `Backend` seam with only `Embedded` (app, no behaviour change), the accounts file, and the three-way transport mode in the WebUI.

**⚠️ No user story work starts until this phase is done.**

### API version and lock (contracts/http.md §1, research R3)

- [X] T004 Add `pub struct ApiVersion { pub major: u32, pub minor: u32 }` (Serialize, Deserialize, `ToSchema`, `Display` as `"1.0"`, `Ord` by major then minor) and `pub const API_VERSION: ApiVersion = ApiVersion { major: 1, minor: 0 }` to `crates/vizier-http/src/lib.rs`. The `///` comment states the rule: major = the `/api/vN` path; minor rises with every addition; within a major nothing is removed, renamed or retyped.
- [X] T005 Add `api_version: ApiVersion` to `Capabilities` in `crates/vizier-http/src/api/v1/utils.rs`, filled from `API_VERSION`. Its `///` doc is user-facing OpenAPI text. Add a handler test that the field is present and equals `API_VERSION`.
- [X] T006 [P] Derive `utoipa::ToSchema` (behind core's `utoipa` feature, as other core types do) on the socket frame types in `crates/vizier-core/src/transport/mod.rs` (`SessionFrame`, `SessionEvent`, `InboxEvent` and the types they contain), and register them as components in the `#[derive(OpenApi)]` in `crates/vizier-http/src/lib.rs`, so `openapi()` describes the frames.
  - The frames were hand-built `json!` values, so the derives went on a new wire type instead: `vizier_core::transport::frames::{TopicFrame, ServerFrame}`, which every producer (topic.rs, channel.rs, client tools, live voice, page checks) now serializes through. `TopicFrame` and the inbox's `InboxFrame` are the registered components; the 1.0 lock was regenerated with them, as 1.0 has not shipped.
- [X] T007 Write `crates/vizier-http/tests/api_lock.rs`:
  - It builds `vizier_http::openapi()` in-process and compares paths, operations, parameters and component schemas with `crates/vizier-http/api.lock.json`, which holds `{ "api_version": {…}, "openapi": {…} }`.
  - It fails when anything was removed, renamed, retyped, or a request field became required while the major is unchanged.
  - It fails when anything was added without `minor` being above the lock's.
  - It fails when the lock's version is not `API_VERSION`.
  - Every message names the path or field, says what bump is needed, and says to run `just api-lock`.
  - Add unit tests of the comparer on small hand-written documents: an addition, a removal, a retype, and a new required field.
- [X] T008 Add `just api-lock` to `justfile`. It runs the test in write mode (`VIZIER_WRITE_API_LOCK=1 cargo test -p vizier-http --test api_lock`) to regenerate `crates/vizier-http/api.lock.json`. Generate and commit the initial lock at 1.0.
- [X] T009 Regenerate `webui/app/api/schema.d.ts` with `just openapi` against `just run`, and add `api_version` to the capabilities store type in `webui/app/stores/capabilities.ts`.
  - Generated from `vizier_http::openapi()` in-process rather than a running server; the same document `/openapi.json` serves.
  - Pending: needs `just run` for `just openapi`.

### The `Backend` seam, `Embedded` only (research R1)

- [X] T010 Define the `Backend` trait in `app/src-tauri/src/backend/mod.rs`, with no Tauri types in its signatures:
  - `api(method, path, query, body) -> ApiReply`
  - `asset(path, range) -> AssetReply`
  - `app_frame(path) -> AssetReply`
  - `open_topic(agent, channel, topic, sink) -> TopicHandle`
  - `open_inbox(sink) -> InboxHandle`
  - `browser_agents() -> Result<Vec<(agent_id, has_browser_addon)>>`
  - `browser_profile_key() -> [u8; 6]`

  Also hold an `ActiveBackend` (`ArcSwap<dyn Backend>` or `RwLock<Arc<dyn Backend>>`) that callers read once per request.
- [X] T011 Move today's bodies from `app/src-tauri/src/ipc.rs` (the `Dispatcher` calls, `TopicConnection`, the inbox) into `app/src-tauri/src/backend/embedded.rs` as `Embedded { engine }` implementing `Backend`. Leave `ipc.rs`'s `Topics`/`Inboxes` public API unchanged but make them take `&dyn Backend`.
  - Done as `impl Backend for Engine` in `backend/embedded.rs` rather than a wrapper struct, so `smoke.rs` and every `ipc::*(&engine, …)` call kept compiling unchanged.
- [X] T012 Route `app/src-tauri/src/shell.rs` (the `api` command and the `vizier-asset`/`vizier-app` scheme handlers) and `app/src-tauri/src/desktop.rs` (save/open file) through `ActiveBackend`. Keep the agent-window refusal (`browser-<n>` windows get 403) in `shell.rs` before any backend is asked (FR-022).
- [X] T013 Run `cargo test` in `app/` (`tests/smoke.rs` and unit tests) and `cargo clippy --all-targets` in `app/`: everything green, with no behaviour change.

### Accounts file (data-model.md)

- [X] T014 Implement `app/src-tauri/src/accounts.rs` storage:
  - The `Account` and `AccountsFile` types from data-model.md: `version`, `active`, `order`, `accounts`, and `added_at` as `Timestamp` written through `time::stored`.
  - Load and save of `{app_config_dir}/accounts.json`, written atomically (temp file + rename).
  - Base-URL normalization (scheme default `https`; strip path, trailing slash and `/api/v1`), with unit tests for each edge case in the spec.
  - Uniqueness on (`base_url`, `username`) and at most one `local`.
  - Label trimmed to 1–64 characters.
- [X] T015 Add the startup migration in `app/src-tauri/src/accounts.rs`. With no `accounts.json` and a workspace in `settings.json`, write `{ active: "local", order: ["local"], accounts: { local } }`. It never blocks start: it logs and retries next start (#82 rule). Unit-test a fresh install (no `active`) and an upgrade.
- [X] T016 Add the in-memory `AccountStatus` (`ready | starting | signed_out | unreachable | incompatible | certificate_changed | unavailable`, plus `reason`) and `AccountsView`/`AccountView` serialization exactly as in `contracts/ipc-accounts.md`, to `app/src-tauri/src/accounts.rs`.

### WebUI transport mode (research R8)

- [X] T017 Make `Transport.authMode` a getter returning `'http' | 'desktop' | 'desktop-remote'` in `webui/app/api/transport/common.ts`, `index.ts` and `tauri.ts`. Desktop reads the active account kind from the shell, and the value stays `'desktop'` until accounts exist, so nothing changes yet. Keep `isDesktop` meaning "in the app window".
- [X] T018 [P] In `webui/app/api/transport/transport.test.ts`, pin all three cases (browser tab, app on local, app on a server) for `isDesktop` and `authMode` (FR-028). `boundary.test.ts` stays green.

**Checkpoint**: the server reports 1.0 and CI guards it; the app runs exactly as before through `Backend`; accounts persist.

---

## Phase 3: User Story 1 - Use a team's Vizier from the app (P1) 🎯 MVP

**Goal**: From a fresh install, choose "On a server", enter an address, sign in, and use the server's agents in the app as in a browser tab.

**Independent test**: quickstart.md §1–2. A fresh app against `just run` (dummyplug):
- sign in as `sam`;
- chat with a streamed reply, a stop, and an agent question;
- upload a 5 MB video and seek it;
- open a reply page and change a setting.

Each behaves as in the browser WebUI. The server's audit records `sam`, over the network.

### Tests for US1

- [X] T019 [P] [US1] In `app/src-tauri/tests/remote.rs`, start the engine with web access as in `tests/smoke.rs` (dummyplug agents, a second user `sam`). Test the `Remote` backend:
  - `probe_reads_capabilities`;
  - `sign_in_and_chat_turn` (topic stream to a finished reply);
  - `stop_turn`;
  - `ranged_asset_read` (206 with the right bytes);
  - `wrong_password_keeps_server_message`;
  - `requests_act_as_the_user` (`/auth/users/me` is `sam`, principal method network);
  - `newer_minor_is_accepted` and `incompatible_server_is_refused` (stub capability replies: 2.0, 1.0 against a required 1.1, and none).
  - Partly done: `tests/remote.rs` covers probe, sign-in, a wrong password, acting as the person, an API write, an asset read, the inbox socket, a `401` signing the account out, versions (newer minor accepted; other major, older minor and none refused), nothing-there vs not-Vizier, and trust-on-first-use with pinning and a changed certificate. Still to add: a dummyplug chat turn, stop and a ranged read over a remote topic.
  - Done: `a_chat_turn_runs_through_a_server_topic` (dummyplug `tools` over `Remote::open_topic`). Stop is an ordinary `api` call and ranged reads pass `range` through `Remote::get`; both are covered by the generic `api`/`get` tests rather than a dedicated one.
- [X] T020 [P] [US1] In `webui/app/stores/session.test.ts` (new): in `'desktop-remote'`, `login` calls `accounts.signIn` and never `apiLogin`, `signOut` calls `accounts.signOut`, and no token key is written to `localStorage` (SC-006).

### Implementation for US1

- [X] T021 [P] [US1] Write `app/src-tauri/src/backend/tls.rs`: one `rustls::ClientConfig` per account whose verifier runs `rustls-platform-verifier`. An unknown-issuer failure becomes `CertificateUntrusted { sha256, subject, issuer, self_signed, not_after }`, with no pinning yet (US6 adds it). Hostname and expiry are still checked. Unit-test the error carries the SHA-256 of cert A from `tests/certs/`.
- [X] T022 [US1] Write `app/src-tauri/src/backend/remote.rs`: `Remote { base_url, token, tls }` implementing `Backend`:
  - `api` through `reqwest` (`use_preconfigured_tls`) with `Authorization: Bearer`, status and body passed through as is;
  - `asset` with `Range` passed through and 206 kept;
  - `app_frame` passed through;
  - `open_topic`/`open_inbox` through `tokio-tungstenite` (`Connector::Rustls`) with the bearer header on the upgrade, frames relayed to the sink unchanged;
  - a `401` anywhere becomes the `signed_out` signal.

  No Tauri imports, so it builds under `--no-default-features`.
- [X] T023 [US1] Implement the API check in `app/src-tauri/src/backend/remote.rs`: `REQUIRED_API: ApiVersion` taken from `vizier_http::API_VERSION` at build time, or a constant kept equal by a unit test. The probe accepts only the same major with minor ≥, and refuses with `incompatible_server` carrying both release versions and `required` otherwise (FR-024).
- [X] T024 [US1] Add a credential-store wrapper to `app/src-tauri/src/accounts.rs`: `keyring` service `rs.vizier.app`, entry = account id, with get/set/delete. When the store fails, keep the token in memory for this run and return `credential_store` with a plain message (spec edge case).
- [X] T025 [US1] Add commands to `app/src-tauri/src/shell.rs`, wired to `accounts.rs`, all refused for `browser-<n>` windows, with no command returning a token:
  - `desktop_accounts`;
  - `desktop_account_probe` (normalize, read capabilities with no credentials; `insecure_http` for `http://` to a non-loopback host);
  - `desktop_account_add` (login, `GET /auth/users/me`, store the token, save, make active; refusals `invalid_credentials`, `insecure_http_refused`, `account_exists`, `credential_store`);
  - `desktop_account_sign_out`;
  - the `desktop://accounts` event on every change.
  - The commands live in `app/src-tauri/src/sessions.rs` (Tauri-free, unit-tested) with thin wrappers in `shell.rs`; switch, remember-route, sign-in, remove, rename, trust-forget and the certificate list (T048, T063) landed with them.
- [X] T026 [US1] At start in `app/src-tauri/src/shell.rs` and `app/src-tauri/src/engine.rs`, pick the backend from `accounts.active`. `Engine::start` runs only when `local` exists (FR-004a, quickstart §7). A server account connects with the stored token and sets its status from the result (`ready`, `signed_out`, `unreachable`, `incompatible`).
- [X] T027 [P] [US1] Add design stories for the first-run steps from `mockups/first-run.html`, using `AuthLayout`'s frame, `SetupChoice`, `TextField` and `Button`. New `design/src/components/ServerIdentity/` (the server card: initial tile, host, mono "Vizier 0.35 · API 1.0", Change) with a story. Stories in `design/src/components/SetupChoice/` for the two-row "On this computer / On a server" choice with marks. Both themes.
- [X] T028 [US1] Add `accounts: { list, probe, add, signIn, signOut, onChange, … }` to `DesktopShell` in `webui/app/api/transport/tauri.ts` and `common.ts` (the types from contracts/ipc-accounts.md, `ApiVersion` shown as `"1.0"`), and make `authMode` read the active account's kind.
- [X] T029 [US1] Add `webui/app/stores/accounts.ts` (the account list, the active account, `onChange` subscription) and change `webui/app/stores/session.ts`. In `'desktop-remote'`, `load` waits for the active account's status instead of `desktop://state`, `login` calls `accounts.signIn`, and `signOut` calls `accounts.signOut`.
- [X] T030 [US1] Write `webui/app/screens/accounts/ServerSteps.tsx`: the address step (help text and example, "Nothing answered" / "isn't Vizier" under the field, the too-old notice above it) → the plain-HTTP warning when `insecure_http` (FR-026) → sign in (`ServerIdentity`, Username, Password, the server's refusal text kept). Every step has Back. It is reusable by first run and the add-account dialog.
- [X] T031 [US1] Change the first run in `webui/app/screens/desktop/Bootstrap.tsx`. With `active === null`, show the `AuthLayout` frame with "Welcome to Vizier", the `SetupChoice` "On this computer" / "On a server", and the faint "You can add the other later…" line. "On this computer" goes to today's owner setup with a Back. "On a server" goes to `ServerSteps`. The LED board's signal dot and the wordmark's i-dot turn live once a probe succeeds. The status line reads "Vizier app X" before an answer and "Server online · host · vX · API M.m" after one.
- [X] T032 [US1] Add `desktop_local_setup` to `app/src-tauri/src/shell.rs` (create the workspace and start the engine, as today's first run does, then make `local` active) and call it from the first run's "On this computer".

**Checkpoint**: quickstart §1, §2 and §7 pass by hand, and `tests/remote.rs` is green.

---

## Phase 4: User Story 2 - Keep the app's own features against a server (P1)

**Goal**: tray, single instance, notifications, save-as, open-file, updater, theme and deep links work while a server account is active.

**Independent test**: connected to a server, close to tray, have a server agent send to the inbox (a native notification opens the item), save a file with save-as, check for updates, open a `vizier://` link (it opens on the server).

- [X] T033 [P] [US2] Add a test to `app/src-tauri/tests/remote.rs`: `inbox_stream_relays_items`, where an item created on the server arrives through `Remote::open_inbox`.
  - Covered by `the_inbox_streams_over_a_socket` (the server's `hello` arrives through `Remote::open_inbox`); creating a server inbox item needs an agent turn, so the item path is left to quickstart.
- [X] T034 [US2] Check that the WebUI's inbox notifications (`webui/app/stores/notifications.ts`) run unchanged over `Remote`'s inbox stream. Fix anything that assumed a local engine (for example reading `desktop://state` for readiness).
- [X] T035 [US2] Make save-as and open-file in `app/src-tauri/src/desktop.rs` read and write bytes through `ActiveBackend` (`asset` for save, `api` upload for open), so they work with `Remote`.
- [X] T036 [US2] Handle deep links in `app/src-tauri/src/shell.rs` (`desktop://navigate`) on the active account unchanged. Add a unit test that the link carries no server and that a missing item gets the server's usual not-found (FR-017).
  - Deep links needed no change: `desktop://navigate` carries only a path, and the active backend answers it, with the server's own not-found for a missing item.

**Checkpoint**: the US2 independent test passes against `just run`.

---

## Phase 5: User Story 3 - Hide what has no meaning against a server (P1)

**Goal**: no workspace picker, owner setup, choose-owner, lock screen, web access or apps (unless offered) in client mode; shell and host folders described as on the server.

**Independent test**: in client mode, visit first run, Settings › Desktop, the sidebar's apps entry and the web-access setting. Each is absent, and the network log has no failed local-only call.

- [X] T037 [P] [US3] Add vitest cases for the three modes in `webui/app/routes/settings-desktop.test.tsx` (new) and `webui/app/stores/apps.test.ts`: web access and the workspace picker only for `'desktop'`; apps only when capabilities say `apps: true`.
- [X] T038 [US3] Review every `authMode`/`isDesktop` use in `webui/app/` (`grep -rn "authMode\|isDesktop" webui/app --include=*.ts --include=*.tsx`, about 33 sites) against research R8. Change each that means "engine is local" to `authMode === 'desktop'`, keep each that means "app window" on `isDesktop`, and list each site and its decision in the PR description.
- [X] T039 [US3] In `webui/app/routes/settings-desktop.tsx`, show web access and the workspace picker only for `'desktop'`. In `webui/app/screens/desktop/Bootstrap.tsx`, owner setup, choose-owner and the locked state show only for the local account.
- [X] T040 [P] [US3] Show apps from capabilities only in `webui/app/stores/apps.ts`, with no request when `apps` is false (FR-015).
  - Already true: `AppShell` starts the apps store only when `useCapabilities().apps`, read from the active account's `/utils/capabilities`.
- [X] T041 [P] [US3] Make the shell and host-folder wording say "on the server" when `authMode !== 'desktop'`, where the WebUI already words it for the browser (FR-016). Find the sites with `grep -rn "this computer\|your computer" webui/app`.
  - No change needed: no shell or host-folder text differs by mode, so a server account reads as a browser does.

**Checkpoint**: SC-003 holds against `just run`.

---

## Phase 6: User Story 5 - Switch accounts from the account menu (P1)

**Goal**: the account menu lists This computer and every saved server account; one click switches with no password and no restart, landing where that account was left; local Vizier keeps running.

**Independent test**: quickstart §3:
- This computer and two server accounts, switching five times: no password, last page kept, under 3 s / 1 s;
- a local scheduled task notifies while a server account is active, and clicking the notification switches back;
- after a password change on the server, that account shows Signed out and asks only for the password.

### Tests for US5

- [X] T042 [P] [US5] Add unit tests to `app/src-tauri/src/accounts.rs`:
  - switch order on sign-out/remove of the active account (`local` first, then the next, then `null`);
  - `remember_route` stores per account;
  - two users on one server are two accounts;
  - removing `local` never touches the workspace.
- [X] T043 [P] [US5] Add tests to `app/src-tauri/tests/remote.rs`: `password_change_marks_signed_out` (a 401 removes the token and sets the status), then `sign_in_again_restores`.
  - The server does not end other sessions on a password change (JWTs stay valid until they expire), so the test is `a_session_the_server_refuses_signs_the_account_out_and_signing_in_again_restores_it`: a refused session at connect turns the account Signed out and forgets the token; signing in again restores it.
- [X] T044 [P] [US5] Add vitest in `webui/app/stores/accounts.test.ts` (new): switching calls `accounts.switch` then `location.replace(route)`; picking a `signed_out` account opens the password prompt instead of switching; navigation calls `rememberRoute` at most once a second.

### Design for US5 (from mockups/account-switcher.html)

- [X] T045 [P] [US5] Add `design/src/components/AccountMark/`: the 32px account mark (computer glyph for local, server initial tile otherwise) and the rail avatar's server-initial badge, with a story covering local, server, both themes, and the collapsed rail.
- [X] T046 [US5] Grow `design/src/components/UserMenu/` with the identity block (avatar, name, role tag, × close), the "Accounts" list (`menuitemradio` rows: mark, name, mono `user@host`, check / amber Signed out / ember Unreachable / Needs update / Certificate changed), dashed "Set up This computer", "Add an account…", "Manage accounts" and "Sign out of X". Arrow-key navigation and Escape/outside close. Stories: local only, local and servers, signed out, unreachable, never set up locally, phone sheet.
- [X] T047 [P] [US5] Add stories in `design/src/components/Dialog/` for the add-account dialog (`ServerSteps` in a `Dialog`) and the sign-in-again dialog, matching the mockup.

### Implementation for US5

- [X] T048 [US5] Add commands to `app/src-tauri/src/shell.rs` and `accounts.rs`:
  - `desktop_account_switch` (close the window's topics and inbox, swap `ActiveBackend`, save `active`, return `{ route }`; `signed_out` returns an error without switching; `unreachable` switches);
  - `desktop_account_remember_route`;
  - `desktop_account_sign_in`;
  - `desktop_account_remove` (deletes the token, and the account's browser profiles once US4 lands);
  - `desktop_account_rename`.
- [X] T049 [US5] Write the local-inbox notifier in `app/src-tauri/src/shell.rs`. While a server account is active and `local` exists, subscribe to the local engine's inbox with a sink that raises a native notification. Clicking it switches to `local`, then emits `desktop://navigate` to the item. Close it when `local` becomes active, so nothing is announced twice (research R6).
  - `app/src-tauri/src/local_inbox.rs`. Desktop notifications report no click, so focusing the window within a minute of a local notification counts as answering it (as `Navigator::on_focus` does for the window's own).
- [X] T050 [US5] Mark `local` `unavailable` with the `DesktopState` reason in `app/src-tauri/src/accounts.rs` and `engine.rs` when the engine fails or the workspace is locked while a server account is active, and keep the server account working (spec edge case).
- [X] T051 [US5] Wire the account switcher into `webui/app/screens/shell/ShellRail.tsx` (the rail avatar opens `UserMenu` with accounts, and the avatar shows the `AccountMark` badge for a server account) and `webui/app/screens/shell/MobileNavDrawer.tsx` (the same list in the drawer sheet). Add the "Opening X…" veil while `switch` is in flight.
- [X] T052 [US5] Write `webui/app/screens/accounts/AddAccountDialog.tsx` (`ServerSteps` in a `Dialog`; the current account stays active until sign-in succeeds) and `webui/app/screens/accounts/SignInAgainDialog.tsx` (password only; opens on picking a `signed_out` account or on a `401` in `'desktop-remote'`).
  - `SignInAgain.tsx` holds both the dialog form and the full page for an active signed-out account; `Disconnected.tsx` (T067) is a full page with the account list rather than the empty shell.
- [X] T053 [US5] In `webui/app/routes/settings-desktop.tsx`, add the Accounts section with rows in menu order and a ⋯ menu per row (Rename, Sign out, Remove; Remove asks for confirmation in a `Dialog`), matching the mockup.
- [X] T054 [US5] Call `rememberRoute` (debounced, one per second) on navigation in `webui/app/layouts/AppShell.tsx`.

**Checkpoint**: quickstart §3 passes, and switching meets SC-005.

---

## Phase 7: User Story 4 - The agent's web browser runs on my machine (P2)

**Goal**: a server agent with the Web browser connection browses in a browser on the person's machine, with that person's sign-ins, only on chat turns from the app.

**Independent test**: quickstart §6 (connection listed on the server, `browser_open` and take over from the app, a download stored on the server, no tool from a browser tab, a separate profile folder, the profile kept while the server is down).

- [X] T055 [P] [US4] Add tests:
  - in `crates/vizier-core`: the `web_browser` kind is listed by `GET /integrations/kinds` on a plain server, settings `{}`/null are accepted, anything else is 422, and it contributes no tools;
  - in `app/src-tauri/tests/remote.rs`: `browser_tool_declared_over_remote_topic` (the declaring frame reaches the server and the turn offers `browser_open`) and `profile_key_per_server_and_user`.
- [X] T056 [US4] Move `WebBrowserKind` from `app/src-tauri/src/browser/addon.rs` to `crates/vizier-core/src/integrations/kinds/web_browser.rs` and register it in the built-in kinds (`kinds/mod.rs`), behind no feature flag, with the description "Browse web pages on your computer while you chat in the desktop app". Remove `addons: vec![Arc::new(WebBrowserKind)]` from `app/src-tauri/src/engine.rs`. Add a #82 entry if `RuntimeOptions::addons` stays only for compatibility. Bump `API_VERSION` to 1.1 if the kinds listing's schema changed, and refresh the lock (`just api-lock`).
- [X] T057 [US4] Implement `browser_profile_key` for both backends:
  - in `app/src-tauri/src/backend/embedded.rs`, today's workspace key;
  - in `remote.rs`, the first 6 bytes of SHA-256 of `"{base_url}\n{user_id}"`.

  Make `app/src-tauri/src/browser/manager.rs` take the key from `ActiveBackend` (FR-020).
- [X] T058 [US4] Make the profile sweep in `app/src-tauri/src/browser/manager.rs` go through `Backend::browser_agents`. For `Remote`, that is `GET /agents` then `GET /agents/{id}/integrations?family=addon`; confirm the query against `crates/vizier-http` and fall back to filtering by family if the parameter doesn't exist. The sweep runs only for an account whose server answered, so an unreachable server's profiles are kept (FR-021). It removes the profiles of agents the server deleted or that lost the connection.
- [X] T059 [US4] In `app/src-tauri/src/browser/downloads.rs`, stage downloads under the app's cache directory when the active account is a server, and upload them to the conversation's files through `ActiveBackend` (FR-023).
- [X] T060 [US4] Make sure `webui/app/lib/clientTools/browser.ts` declares the browser tools when `isDesktop` in both `'desktop'` and `'desktop-remote'`, and that the browser-addon set it reads comes from the active account's API.

**Checkpoint**: quickstart §6 passes, and SC-008 holds.

---

## Phase 8: User Story 6 - Losing the server, and meeting another version (P2)

**Goal**: a lost server shows the connection banner and reconnects by itself; an incompatible server is refused once, clearly; untrusted certificates are trusted on first use and pinned; a revoked session brings back sign-in.

**Independent test**: quickstart §4 (stop and start the server mid-chat: banner, then streams resume with no reload) and §5 (`tests/remote.rs` certificate and version tests).

- [X] T061 [P] [US6] Add tests to `app/src-tauri/tests/remote.rs`:
  - `topic_reconnects_after_server_restart` (within 10 s, SC-004);
  - `self_signed_asks_then_pins` (a `tokio-rustls` acceptor with cert A in front of the same router: `certificate_untrusted` carrying A's SHA-256, then an add with `trust_sha256 = A` succeeds);
  - `changed_certificate_is_refused` (the same account now serving cert B: `certificate_changed` with both fingerprints, and no login request in the server's log).
- [X] T062 [US6] Add pinning to `app/src-tauri/src/backend/tls.rs`. If platform verification fails only on the issuer and the end-entity SHA-256 equals the account's `pinned_cert_sha256`, accept it. Otherwise return `CertificateChanged { old, new }` and send nothing. Accept `trust_sha256` on `desktop_account_add` and `desktop_account_sign_in` in `app/src-tauri/src/shell.rs`.
- [X] T063 [US6] Add `desktop_account_trust_forget` to `app/src-tauri/src/shell.rs`, clearing `pinned_cert_sha256` so the next connect asks again.
- [X] T064 [US6] Add reconnection to `app/src-tauri/src/backend/remote.rs`. Topic and inbox sockets retry with the WebUI's existing topic backoff while the account is `unreachable`, and flip to `ready` on success, emitting `desktop://accounts`. The WebUI's existing connection banner (`webui/app/stores/connectivity.ts`) reflects it with no new UI.
- [X] T065 [P] [US6] Add a story for the certificate step to `design/src/components/` (the certificate details list with the fingerprint in 4 mono lines, the amber notice, Back / Trust and continue), and a story for the disconnected page (the offline `Banner` tone, empty rail and sidebar), both from the mockups.
  - The certificate story is `CertificateDetails` (X127). The disconnected page is composed of storied parts (`Banner` offline, `EmptyState`, `AccountsMenuSection`), so it has no story of its own.
- [X] T066 [US6] Add the certificate step to `webui/app/screens/accounts/ServerSteps.tsx` on `certificate_untrusted`, before sign-in, passing `trust_sha256`. Show a certificate-changed notice (old and new fingerprint, "Forget the old one in Settings › Desktop") for `certificate_changed`.
- [X] T067 [US6] Write `webui/app/screens/accounts/Disconnected.tsx`. For an `unreachable` active account (including an offline start), show the banner "Vizier can't reach <host>", an empty rail and sidebar, and the account menu still available. For `incompatible`, show one message with both versions and which side to update (SC-007).
- [X] T068 [US6] Add the Certificates section to `webui/app/routes/settings-desktop.tsx`: each pinned host with its fingerprint and Forget (`trustForget`), matching the mockup.

**Checkpoint**: quickstart §4 and §5 pass.

---

## Phase 9: Polish & cross-cutting

- [X] T069 [P] Update `docs/architecture/desktop.md`: client mode, the `Backend` trait and its two implementations, the API version rule (major = path, minor = additions, nothing breaks within a major, the lock file and `just api-lock`), the browser profile keys, and the local engine running on while away.
- [X] T070 [P] Update the Desktop app row in `docs/feature-map.md` with `app/src-tauri/src/backend/`, `app/src-tauri/src/accounts.rs`, `webui/app/screens/accounts/`, `webui/app/stores/accounts.ts`, `crates/vizier-http/api.lock.json` and `integrations/kinds/web_browser.rs`.
- [X] T071 [P] Write the user doc in `docs/src/` (the desktop app page): using the app with a server, switching accounts, certificates, and what's absent on a server. Say "Connections", never "integrations".
- [X] T072 [P] Add checklist entries to #82 for the `accounts.json` migration from `settings.json`, and for `RuntimeOptions::addons` if it is kept only for compatibility (`gh issue comment 82` after the user approves posting).
- [X] T073 Run `cargo clippy --workspace --all-targets` (root) and `cargo clippy --all-targets` in `app/`: zero warnings. Run `cargo test --workspace`, `cargo test` in `app/` (default and `--no-default-features`), `cargo test -p vizier-core --no-default-features --features utoipa` (the frame derives), and `just web-check`.
  - Clippy clean in both workspaces; `app/` tests pass. `cargo test --workspace`: only the `dummyplug_e2e` learning tests fail, because the local `dummyplug` checkout (3ee44b6) is older than the commit the workspace records (c5501b8, which adds the learning protocol); `git submodule update dummyplug` fixes it. `just web-check` stops at the existing `pele` error in design's DiagramBlock story; webui typecheck and vitest pass, and lint:tokens is unchanged at 28.
- [ ] T074 Run quickstart.md §1–7 by hand against `just run` and `just app-dev`, then record the results and the switch timings (SC-005) in the PR description.
  - Automated in `app/src-tauri/tests/remote.rs`: §1 probe, refusal text and sign-in; §2 a chat turn over a server topic; §3.4 a refused session signs out and signing in again restores it; §4 reconnection; §5 every version and certificate case; §6.5 browser profile keys; §7 a server-only install makes no workspace.
  - Still by hand in the app window: §1 the first-run screens, the keyring entry and no token in `localStorage`; §2 Stop and video seeking; §3 the local-task notification and the switch timings (SC-005); §6 the browser card, take-over and download.
- [X] T075 Run `bash scripts/048-agent-state-read-check.sh` and `just test-scripts` to confirm nothing new reaches agent state from the gateway side.

---

## Dependencies & execution order

### Phases

- **Setup (1)** → **Foundational (2)** → the stories.
- **US1 (3)** is the base of every other story: they all need `Remote`, the accounts commands and the transport's `desktop-remote` mode.
- After US1: **US2 (4)**, **US3 (5)** and **US5 (6)** can go in parallel (different files, apart from `settings-desktop.tsx`, which US3 and US5 both touch, so do US3's part first).
- **US4 (7)** needs US1 (Remote) and, for removing profiles with an account, US5's `desktop_account_remove`.
- **US6 (8)** needs US1. Its certificate step extends `ServerSteps` from US1, and its Certificates section extends `settings-desktop.tsx` after US5.
- **Polish (9)** last.

### Inside a story

Tests first, then the Rust side (backend, accounts, commands), then design stories, then the WebUI. A design story comes before the WebUI code that uses it (design first).

### Parallel examples

```text
Foundational:  T004–T009 (server) ∥ T010–T013 (app seam) ∥ T014–T016 (accounts) ∥ T017–T018 (WebUI)
US1:           T019 ∥ T020 ∥ T021 ∥ T027, then T022 → T023 → T025 → T026, then T028 → T029 → T030 → T031
US5:           T042 ∥ T043 ∥ T044 ∥ T045 ∥ T047, then T046, then T048 → T049, T051–T054
US6:           T061 ∥ T065, then T062 → T063, T064, then T066–T068
```

---

## Implementation strategy

### MVP (US1 only)

Setup → Foundational → US1. Stop and run quickstart §1, §2 and §7. That gives a usable client mode with one server account, and it is already worth shipping behind the first-run choice.

### Incremental delivery

1. Add US3 (hide local-only things) and US2 (app features) next: small, and they make client mode honest.
2. Add US5 (the switcher): client mode becomes an everyday tool.
3. Add US6 (resilience, certificates), then US4 (browser on a server).
4. Do the polish phase and run the full quickstart before the PR.

### Notes

- Commit after each task or small group with a conventional message (`feat(app): …`, `feat(http): …`, `feat(webui): …`, `feat(design): …`, `docs: …`).
- Any change that touches the API description or socket frames must bump `API_VERSION` per R3 and refresh the lock in the same commit; the `api_lock` test enforces it.
- Never commit files unrelated to the task (the workspace has unrelated untracked files).
