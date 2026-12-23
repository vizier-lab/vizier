# Data model: Desktop client mode

Everything here lives on the person's machine, in the app. The server stores nothing new; its only change is one field in its capability report (contracts/http.md).

## Account

One place the app can show. Kept in `{app_config_dir}/accounts.json`, next to today's desktop `settings.json`.

| Field | Type | Notes |
|---|---|---|
| `id` | string | `local` for This computer; a UUID v4 for each server account. Stable for the account's life. |
| `kind` | `local` \| `server` | |
| `label` | string | Display name. Defaults to "This computer", or to the server's host. The person can rename it (FR, US5-10). 1–64 characters after trimming. |
| `base_url` | string | Server accounts only. Normalized: scheme + host + optional port, no path, no trailing slash, no `/api/v1` (edge case). `http` or `https`. |
| `username` | string | Server accounts only. As signed in; fixed for the account. |
| `user_id` | string | Server accounts only. From `GET /auth/users/me` after sign-in; part of the browser profile key. |
| `role` | string | Last role name seen, for the account menu's identity block. Refreshed on every successful connect. |
| `last_route` | string | The WebUI route last shown for this account (path + query), so switching lands where the person left. Default `/`. |
| `pinned_cert_sha256` | string \| null | Server accounts only. Hex SHA-256 of a certificate the person chose to trust (FR-025). Absent for a server the system trusts. |
| `added_at` | timestamp | Local time (`Timestamp`), written through `time::stored`. |

**Uniqueness**: one account per (`base_url`, `username`) (US5-6), and at most one `local`.

**Not stored here**: the session token, which lives only in the OS credential store under service `rs.vizier.app`, entry = `id` (FR-007).

## Accounts file

```json
{
  "version": 1,
  "active": "local",
  "order": ["local", "3f0c…", "9a1e…"],
  "accounts": { "local": { … }, "3f0c…": { … } }
}
```

- `active`: the account shown at start. Absent on a fresh install, which opens the first-run choice.
- `order`: the order of the account menu and the Settings list.
- A file from an app version without accounts is read as `{ active: "local", accounts: { local } }` when a workspace exists in `settings.json`, so an upgrade lands where the person was. This is a startup migration: add it to #82.

## Account status (runtime only)

What the shell knows about each account right now. Never persisted; sent to the WebUI with the account list.

| Status | Meaning | Shown as |
|---|---|---|
| `ready` | Local engine serving, or server answered and the session is valid | no mark; ✓ if active |
| `starting` | Local engine starting, or first connect in flight | no mark |
| `signed_out` | Server answered `401`, or no token is stored | amber "Signed out" |
| `unreachable` | Network error, DNS failure, timeout | ember "Unreachable" |
| `incompatible` | API major differs, or minor below the app's | ember "Needs update" |
| `certificate_changed` | Pinned account, different untrusted certificate | ember "Certificate changed" |
| `unavailable` | Local only: the engine failed or the workspace is locked | ember, with the `DesktopState` reason |

Transitions (server account):

```text
            connect ok                 401 / token missing
starting ───────────────▶ ready ─────────────────────────▶ signed_out
   │                        │  ▲                               │
   │ network error          │  │ reconnect ok                  │ sign in ok
   ▼                        ▼  │                               ▼
unreachable ◀──────────── (any) ─────────────────────────▶ ready
   │ api_version not accepted ⇒ incompatible (until the app or server updates)
   │ pinned and different untrusted certificate ⇒ certificate_changed (until the person re-trusts)
```

`unreachable` keeps retrying with the topic backoff the WebUI already uses. Nothing else retries by itself.

## Server capabilities (as read by the app)

From `GET /api/v1/utils/capabilities` on every connect: `api_version` (new), `version`, `features`, `flavour`, `apps`. `apps` decides whether the apps entry shows (FR-015). `features` is passed through to the WebUI unchanged, as today.

## Browser profile key

| Account kind | Key |
|---|---|
| `local` | today's workspace key: first 6 bytes of SHA-256 of the canonical workspace path |
| `server` | first 6 bytes of SHA-256 of `"{base_url}\n{user_id}"` |

Profile folder: `<cache>/rs.vizier.app/cef/agent-<key>-<agent>/`, unchanged in shape.
