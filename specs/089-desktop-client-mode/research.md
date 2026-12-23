# Research: Desktop client mode

Decisions behind the plan. Each names what was chosen, why, and what was weighed against it.

## R1. Where requests go: through the app's native side, not the webview

**Decision**: The WebUI stays on its desktop transport (`tauri.ts`) and the same four IPC paths (`api`, the `vizier-asset` and `vizier-app` schemes, `topic_*`/`inbox_*`, `desktop_*`). Behind them, `app/src-tauri` gets a `Backend` trait with two implementations: `Embedded` (today's `Dispatcher` and `TopicConnection` on the local `Engine`) and `Remote` (HTTP with `reqwest`, sockets with `tokio-tungstenite`, to one server). The shell holds the active backend and swaps it when the person switches accounts.

**Rationale**:
- No CORS: the server never has to allow the app's origin, so an unchanged server works (FR-006).
- The session never enters the webview (FR-007): Rust attaches it to every call.
- TLS, proxies and trust on first use live in one place (R5).
- Streams, ranged files and frames keep their desktop schemes, so `assetUrl`, `frameUrl`, `appFrameUrl` and the window's CSP (`tauri.conf.json`) do not change.
- The agent-window refusal on `vizier-asset`/`vizier-app` sits in `shell.rs` before any backend is asked, so it holds for both backends unchanged (FR-022).
- One trait with two registered implementations is how the codebase extends (constitution II): dispatch code never branches on the mode.

**Alternatives considered**:
- *Point `http.ts` at an absolute server URL from the webview.* Needs the server to allow the app's origin (CORS), puts the token in `localStorage`, leaves self-signed certificates to Chromium's own prompt, and changes the asset and frame URLs and the CSP. Rejected.
- *Load the server's own WebUI in the app window.* The page would come from the server, so the desktop IPC (tray, save-as, notifications, the browser) would be exposed to a remote origin, and the WebUI version would be the server's rather than the app's. Rejected for security.

## R2. Sessions: the server's ordinary JWT, kept in the OS credential store

**Decision**: Sign-in is `POST /api/v1/auth/login` (username + password → JWT), called from Rust. The token is stored with the `keyring` crate (macOS Keychain, Windows Credential Manager, Linux Secret Service) under service `rs.vizier.app`, entry = account id. It is never sent to the webview. A `401` from the server marks the account `signed_out` and removes the stored token; the WebUI shows the password prompt for that account.

**Rationale**: Uses only what every server already offers (FR-006); the principal on the server is a normal `Network` one, so nothing in `Services::principal_for` or `AuthMode` changes (FR-009). The default JWT lifetime (`jwt_expiry_hours: 720`, 30 days) covers "still signed in after a restart" (US1-5); expiry lands on the same signed-out path as revocation (FR-010).

**Alternatives considered**:
- *An API key per device* (`POST /auth/api-keys`): long-lived and revocable from the server, but the route needs `settings:api_keys`, which ordinary members do not hold. Rejected for v1; noted as a follow-up if servers want per-device revocation.
- *A refresh-token endpoint on the server*: new server surface for a 30-day token. Not needed now.
- *Storing the token in the app's config file*: readable by any process of the user, against FR-007. Rejected. When the credential store is unavailable (a locked or missing keyring on Linux), the app keeps the token in memory for this run only and says the session cannot be remembered (spec edge case).

**New dependency**: `keyring` (app workspace only). Nothing already in the tree talks to the OS credential stores; Tauri's stronghold plugin is a password-encrypted file, not the OS store. Platform features: `apple-native`, `windows-native`, `async-secret-service` with `tokio` and `crypto-rust` (pure-Rust Secret Service through `zbus`, so neither libdbus nor OpenSSL is needed to build). Version 3: version 4 reorganised its stores and API. The app is not in `Cross.toml`'s targets, so no musl build is affected.

## R3. API version: `MAJOR.MINOR` on `/utils/capabilities`, with the major as the path

**Decision**: `vizier-http` gains `pub const API_VERSION: ApiVersion = ApiVersion { major: 1, minor: 0 }`, reported as `"api_version": { "major": 1, "minor": 0 }` in `GET /api/v1/utils/capabilities` (public, no auth). Two integers, never a string, so `1.10` can never sort below `1.9`.

- **Major** = the path. Every `1.x` is served under `/api/v1`. A `2.0` is a deliberate overhaul of the API, the WebUI and the app together, served under `/api/v2`; whether the server keeps `/api/v1` alongside for a while is decided then, not now.
- **Minor** rises with every addition: a route, a response field, an optional request field, a socket frame type or a frame field.
- **Within a major nothing breaks.** No removal, rename or type change, and no new required request field. A change that would break is done additively instead (add the new field, keep the old one) and the old shape goes at the next major.
- **The app** is built against one version, `REQUIRED_API` (the server's `API_VERSION` at the app's build). It accepts a server with the same major and a minor ≥ its own. A newer server works with an older app (it only adds); an older server is refused, since the app's WebUI may call what it lacks. A server without the field is refused.
- **The rule is enforced in CI** (FR-024a): `crates/vizier-http/api.lock.json` holds the OpenAPI description and the socket frame schemas for the current `API_VERSION`. A test regenerates them and compares: any addition without a minor bump fails, any removal, rename or retype fails outright within the major, and a bump comes with a refreshed lock (`just openapi` writes it). The socket frames get `ToSchema` derives so they are part of the description instead of living only in `webui/app/api/frames.ts`.

The rule goes in `docs/architecture/desktop.md`.

**Rationale**: Release versions change for reasons the API does not, and the server and the app release on separate schedules once client mode exists. `/api/v1` alone locks nothing: the API under it has changed in 55 commits of `schema.d.ts`, safely only because the WebUI shipped inside the server. A bare integer bumped only on breaks would let a newer app call a route an older server lacks; the minor closes that. Forbidding breaks within a major keeps the app's check to one comparison and the WebUI to one shape. A version nobody is forced to bump is worthless, hence the lock file.

**Alternatives considered**: same release version (rejected in clarification: forces lockstep upgrades); a single integer with a supported range in the app (misses additions, and a range means the WebUI speaking several shapes); OpenAPI diffing at connect time (heavy and slow); `oasdiff` in CI (a Go tool, and it doesn't see socket frames).

## R4. Switching accounts: swap the backend, then reload the page

**Decision**: Switching calls `desktop_account_switch(id)`. Rust closes the window's open topics and inbox streams, makes the chosen backend active, and answers with the route that account was last on. The WebUI then does `location.replace(route)`. The page shows the "Opening …" veil from the mockup until the shell answers.

**Rationale**: Every WebUI store (session, agents, rail, caches, the client-tool registry, the browser-addon set) is per account. Reloading the bundled page is the one way to guarantee none of one account's state leaks into the next, and the bundle is served from the app itself, so it takes well under a second (SC-005). The app process, the tray and the local engine are untouched: this is not an app restart.

**Alternatives considered**: resetting every store in place: a long list that must be kept complete forever, and a missed store shows another account's data. Rejected.

## R5. TLS and trust on first use

**Decision**: The `Remote` backend builds one `rustls::ClientConfig` per account, used by both `reqwest` (`use_preconfigured_tls`) and `tokio-tungstenite` (`Connector::Rustls`). Its certificate verifier first runs `rustls-platform-verifier`. If that fails only because the issuer is unknown (self-signed, private CA), it accepts the end-entity certificate when its SHA-256 equals the account's pinned fingerprint. With no pin, the connect fails with a `certificate_untrusted` error that carries the fingerprint, subject, issuer and expiry, for the trust dialog. A pinned account whose server shows a different untrusted certificate gets `certificate_changed`, with old and new fingerprints, and sends nothing. A certificate the system knows but refuses (expired, revoked, misnamed) is refused as the system says; only an unknown issuer can be overridden. A pinned certificate is then trusted as an exact SHA-256 match, as SSH trusts a host key: it is pinned per account, so it only vouches for the address it was trusted on. The trust dialog's subject, issuer and expiry are read by a small DER reader in `tls.rs`, since no X.509 parser is in the tree.

**Rationale**: `rustls`, `rustls-platform-verifier`, `reqwest` and `tokio-tungstenite` are already in the tree (constitution: prefer crates already present). Only `tokio-tungstenite`'s rustls connector feature is new. One verifier for both kinds of connection means a pinned certificate can't be honoured by one and refused by the other.

**Alternatives considered**: refuse every untrusted certificate (rejected in clarification); let Chromium handle certificates (not applicable, since the webview never connects to the server).

## R6. The local engine runs on while a server account is active

**Decision**: `Engine` keeps running whenever This computer is set up, whichever account is active (clarified). While a server account is active, the shell subscribes to the local inbox itself (`Inboxes::open` with a sink that raises a native notification). Clicking that notification switches to This computer and opens the item. While This computer is active, the WebUI does this, as it does today, and the shell's own subscription is closed, so nothing is announced twice.

If This computer was never set up, `Engine::start` is not called and no workspace is created (FR-004a). The first-run choice "This computer" creates it as today's first run does.

**Rationale**: Matches what the app already does when closed to the tray, and keeps switching back instant (SC-005).

## R7. The Web browser addon on a server

**Decision**: Move `WebBrowserKind` from `app/src-tauri/src/browser/addon.rs` to `vizier-core` (`integrations/kinds/web_browser.rs`, behind no feature flag: it adds no tools or dependencies) and register it in core's built-in kinds, so every host lists it. Its listing says it works only while someone chats in the desktop app. The app stops passing it through `RuntimeOptions::addons`. The WebUI keeps declaring the browser tools only when `isDesktop` (in the app window), now in both local and client mode. A browser tab on a server declares nothing, as today.

**Rationale**: The engine already resolves client tools from the declaring socket only, and only on chat turns, so nothing in core needs a new rule: no browser in tasks, dreams, reflections, channels, side chats or subagent pieces (FR-019). The `Remote` backend's topic carries the declaring frames to the server like a browser socket would.

**Profiles**: `profile_name(key, agent)` already takes a key. In client mode the key is the first 6 bytes of SHA-256 over `"{base_url}\n{user_id}"`, so two servers, two people on one server, and a local workspace never share a profile (FR-020). The sweep runs per key: it lists agents and their addons through the active backend (`GET /agents`, then `GET /agents/{id}/integrations?family=addon`). It runs only for an account whose server answered, so the profiles of an unreachable server are kept (FR-021). Downloads are staged under the app's cache directory in client mode, since there is no workspace.

## R8. What the WebUI needs to know: the app window vs where Vizier runs

**Decision**: `authMode` becomes `'http' | 'desktop' | 'desktop-remote'`. `isDesktop` keeps meaning "in the app window" (tray, save-as, notifications, the browser tools, the account switcher). `authMode === 'desktop'` keeps meaning "the engine is local" (no sign-in, web access, workspace picker, owner setup). `'desktop-remote'` signs in through the shell (`accounts.signIn`), never through `apiLogin`, and shows Sign out. The 33 existing `authMode`/`isDesktop` checks are reviewed one by one against that split. The vitest suite pins all three cases (FR-028).

**Rationale**: The two meanings were the same until now (issue #263, gap 1). Splitting them at the transport keeps the rest of the WebUI reading one value.

## R9. Testing against a real server without new harness

**Decision**: The app's `tests/smoke.rs` already starts an `Engine` with opt-in web access, which serves the real `vizier_http` router on `127.0.0.1`, with `dummyplug` agents. The `Remote` backend tests point at that server: sign in, a chat turn, a ranged file read, a topic reconnect after the server restarts, a `401` after a password change, a refused API version, and a self-signed listener for the trust and pin paths: a `tokio-rustls` acceptor in front of the same router, with two fixed test certificates checked in under `tests/certs/` (no `rcgen`, which is not in the tree; a test-only key is not a secret).

**Rationale**: Exercises the real router and the real sockets with no new process to manage (constitution e2e gate).
