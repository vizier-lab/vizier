# Implementation Plan: Desktop client mode

**Branch**: `089-desktop-client-mode` | **Date**: 2026-12-22 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/089-desktop-client-mode/spec.md`

## Summary

The desktop app can show either the Vizier on this computer or a server edition the person signs in to. It can remember several accounts and switch between them from the account menu (approved mockup: [mockups/account-switcher.html](mockups/account-switcher.html)).

The approach keeps the WebUI on its desktop transport and the app's four IPC paths. Behind those paths, a `Backend` trait in `app/src-tauri` has two implementations, chosen per account:

- `Embedded`: today's in-process dispatcher.
- `Remote`: `reqwest` and `tokio-tungstenite` to the server, with one `rustls` config that verifies certificates and remembers a certificate the person chose to trust.

Sessions are the server's ordinary JWT, held in the OS credential store and never handed to the webview. The local engine keeps running while a server account is active.

The server changes in two small ways:

- an `api_version` (`MAJOR.MINOR`, major = the `/api/vN` path) in `/utils/capabilities`, kept honest by a CI lock file;
- the Web browser addon kind moves into core, so a server can switch it on for an agent.

The WebUI splits "in the app window" (`isDesktop`) from "where Vizier runs" (`authMode`: `http` / `desktop` / `desktop-remote`) and adds the account switcher, the add-account flow and the accounts section of Settings › Desktop.

## Technical Context

**Language/Version**: Rust 2024 (workspace toolchain), TypeScript 5 / React 19 (WebUI)

**Primary Dependencies**:
- Already present: Tauri 3 alpha + CEF (app), axum (server), `reqwest` 0.13, `tokio-tungstenite` 0.30 (gains its rustls connector feature in the app), `rustls` 0.23, `rustls-platform-verifier`, `ring`.
- New: `keyring` (app workspace only, research R2).
- Test only: `tokio-rustls` (already in the app's lock).

**Storage**: `{app_config_dir}/accounts.json` (accounts, active, order), plus session tokens in the OS credential store. Nothing new on the server.

**Testing**:
- `cargo test` in `app/` (`--no-default-features` for the non-Tauri core), with a new `tests/remote.rs` against the engine's web access as a real server.
- `cargo test -p vizier-http` for the capability field and `-p vizier-core` for the moved addon kind.
- vitest in `webui/` for the transport mode split and the account UI.
- Storybook stories in `design/`.
- End-to-end: the dummyplug steps in [quickstart.md](quickstart.md).

**Target Platform**: The desktop app on macOS 12+, Windows 10+ and Linux (AppImage). Server edition unchanged (Linux, macOS, Docker).

**Project Type**: Desktop app + web service + WebUI (one repo, two Cargo workspaces).

**Performance Goals**: Account switch under 3 s to a reachable server and under 1 s to This computer (SC-005). Streams resume within 10 s of the server returning (SC-004).

**Constraints**:
- No token in the webview (FR-007).
- No server configuration needed (FR-006).
- No branching on mode in dispatch code (constitution II).
- Agent windows refused in both modes (FR-022).

**Scale/Scope**:
- A handful of accounts per person.
- One active server connection at a time (FR-004b).
- About 33 `authMode`/`isDesktop` call sites in the WebUI to review.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Gate | Status | How |
|---|---|---|
| I. Lean by default | ✅ | One trait with two implementations, both needed now. One new crate (`keyring`), justified in R2. The rest reuses crates already in the tree. No new feature flag: the Web browser kind adds no tools or dependencies, so it needs none. |
| II. Trait-based extensibility | ✅ | `Backend` trait registered per account; `ipc.rs`, `shell.rs` and `desktop.rs` call the trait and never match on account kind. The browser kind moves into core's kind registry instead of being special-cased. |
| III. Self-contained default | ✅ | Client mode is opt-in. The default app still runs its own engine with embedded SQLite. A server-only install creates no workspace, by choice. The server needs nothing new. |
| IV. Portability | ✅ | Credential stores through `keyring`'s per-OS backends, one module. TLS through `rustls` (no OpenSSL). Paths through `dirs`/Tauri's path API. |
| V. Errors and observability | ✅ | App code keeps its `CommandError`/`IpcError` (the app's established error types at the IPC boundary). Server code uses `VizierError`. `tracing` only. |
| Ownership fencing | n/a | No new in-flight work writes on the server. |
| Agent seam / authorization in core | ✅ | No new server authorization. A remote principal is an ordinary `Network` one. |
| Time | ✅ | `added_at` is a `Timestamp` written through `time::stored`. |
| Compatibility tracking (#82) | ✅ | The `accounts.json` migration from `settings.json` and the removal of `addon` from `RuntimeOptions::addons` get #82 entries. |
| Design first | ✅ | Switcher, add account, trust, disconnected page and Settings list are approved in `mockups/account-switcher.html`. The first-run choice is approved in `mockups/first-run.html`. |
| e2e via dummyplug | ✅ | quickstart.md, automated in `app/src-tauri/tests/remote.rs`. |
| Lint hygiene / CI | ✅ | Both workspaces at zero clippy warnings. `just web-check`. The app job already runs on every OS. |
| Feature map | ✅ | Update the "Desktop app" row in `docs/feature-map.md` (new `app/backend/`, `app/accounts.rs`, `ui/accounts/`). |

**Post-design re-check**: unchanged. No violations, so Complexity Tracking is empty.

## Project Structure

### Documentation (this feature)

```text
specs/089-desktop-client-mode/
├── spec.md
├── plan.md                 # this file
├── research.md             # R1–R9
├── data-model.md           # accounts, statuses, profile key
├── quickstart.md           # dummyplug e2e steps
├── contracts/
│   ├── http.md             # api_version, the browser kind on every host
│   └── ipc-accounts.md     # new commands, events, transport changes
├── mockups/
│   ├── account-switcher.html   # approved 2026-12-22
│   └── first-run.html          # approved 2026-12-22
└── checklists/requirements.md
```

### Source Code (repository root)

```text
crates/vizier-http/src/
├── lib.rs                          # pub const API_VERSION: ApiVersion { major, minor }
├── api/v1/utils.rs                 # Capabilities.api_version
├── api/v1/…                        # ToSchema on the socket frames
└── ../api.lock.json + tests/api_lock.rs   # pinned description; fails on unaccounted changes

crates/vizier-core/src/integrations/
└── kinds/web_browser.rs            # moved from app/src-tauri/src/browser/addon.rs, registered as built-in

app/src-tauri/
├── Cargo.toml                      # + keyring; tokio-tungstenite rustls feature; dev: tokio-rustls
├── src/
│   ├── backend/
│   │   ├── mod.rs                  # trait Backend { api, asset, app_frame, open_topic, open_inbox, browser_agents }
│   │   ├── embedded.rs             # today's ipc.rs bodies over Engine
│   │   ├── remote.rs               # reqwest + tungstenite client, 401 → signed_out, reconnect
│   │   └── tls.rs                  # rustls config: platform verifier + pinned SHA-256
│   ├── accounts.rs                 # accounts.json, active account, statuses, switch, credential store
│   ├── ipc.rs                      # Topics/Inboxes keep their API, take &dyn Backend
│   ├── engine.rs                   # start only when This computer is set up
│   ├── desktop.rs                  # save/open file over &dyn Backend
│   ├── shell.rs                    # desktop_account_* commands, desktop://accounts, local-inbox notifier
│   └── browser/manager.rs          # profile key per account, sweep through the backend, downloads dir
└── tests/
    ├── remote.rs                   # Remote backend against web access + dummyplug
    └── certs/                      # two fixed self-signed test certificates

design/src/components/
├── UserMenu/UserMenu.tsx           # grows the accounts list (+ stories: local, servers, signed out, unreachable, never set up)
└── AccountMark/                    # the 32px mark and the rail avatar's server tile (+ story)

webui/app/
├── api/transport/{common,tauri,index}.ts   # authMode getter, DesktopShell.accounts
├── stores/{session,accounts}.ts            # sign-in through the shell in desktop-remote
├── screens/accounts/                       # ServerSteps (address → plain-HTTP warning → certificate → sign in), shared by
│                                           #   first run and AddAccountDialog; SignInAgainDialog, Disconnected
├── screens/desktop/Bootstrap.tsx           # first run: the AuthLayout frame, SetupChoice "On this computer" / "On a server"
├── screens/shell/{ShellRail,MobileNavDrawer}.tsx   # the switcher in the account menu / drawer sheet
├── routes/settings-desktop.tsx             # Accounts and Certificates sections; web access only for local
└── (33 call sites)                         # authMode/isDesktop reviewed against R8

docs/
├── architecture/desktop.md         # client mode, backends, API version rule, profile keys
├── feature-map.md                  # Desktop row
└── src/…/desktop-app.md            # user doc: using the app with a server ("Connections" wording rules apply)
```

**Structure Decision**: The work spans four existing areas:
- the server, which gets two small additions;
- the app's Rust side, where most of the work is;
- the design library, where components and stories come first;
- the WebUI.

The `Remote` backend lives in `app/src-tauri/src/backend/` and depends on no Tauri type, so it builds and tests under `--no-default-features`. A future mobile build (#214) can lift it into its own crate once a second user exists (constitution I).

## Phases for tasks

1. **Server**: `API_VERSION` + `api_version`; frame schemas; `api.lock.json` and its test, with `just openapi` writing the lock; move `WebBrowserKind` into core; schema regen. Testable alone.
2. **Backend seam**: introduce `Backend` with `Embedded` only and route `ipc.rs`, `desktop.rs` and `shell.rs` through it. No behaviour change; the existing smoke tests must stay green.
3. **Accounts and Remote**: `accounts.rs`, the credential store, `remote.rs`, `tls.rs`, the commands and events; `tests/remote.rs`.
4. **Local engine lifecycle**: start only when set up; the local-inbox notifier while away; the settings migration.
5. **Browser in client mode**: profile keys, the sweep through the backend, the downloads dir; e2e step 6.
6. **Design**: `UserMenu` accounts list, `AccountMark`, dialogs, Settings sections, the first-run steps, as stories matching both mockups in both themes.
7. **WebUI**: transport mode split, session, first run (choice + server steps in `AuthLayout`; the board's live dot once a server answers), switcher, add account, sign-in-again, disconnected page, Settings › Desktop, the 33 call sites; vitest.
8. **Docs and polish**: architecture note, feature map, user doc, #82 entries, clippy in both workspaces, `just web-check`, quickstart run.

## Complexity Tracking

None.
