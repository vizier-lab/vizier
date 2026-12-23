# Contract: the app's IPC for accounts

Extends `specs/038-desktop-app-edition/contracts/ipc-protocol.md`. The four existing paths (`api`, `vizier-asset`/`vizier-app`, `topic_*`/`inbox_*`, `desktop_*`) keep their shapes and are now answered by the active account's backend. What follows is new.

## Commands

All return `Result<T, CommandError>`, where `CommandError` is `{ code, message, detail? }`.

### `desktop_accounts() → AccountsView`

```ts
type AccountsView = {
  active: string | null            // null on a fresh install: show the first-run choice
  accounts: AccountView[]          // in menu order
}
type AccountView = {
  id: string                       // "local" or a UUID
  kind: 'local' | 'server'
  label: string
  host: string | null              // "team.example.com", "home.lan:8080"; null for local
  username: string | null
  role: string | null
  status: 'ready' | 'starting' | 'signed_out' | 'unreachable' | 'incompatible' | 'certificate_changed' | 'unavailable'
  reason: string | null            // plain sentence for unavailable / incompatible
  capabilities: { apps: boolean; features: string[]; version: string } | null
}
```

### `desktop_account_probe(address: string) → Probe`

Normalizes the address, connects, reads `/utils/capabilities`. Sends no credentials.

```ts
type Probe =
  | { ok: true; base_url: string; version: string; api_version: ApiVersion; insecure_http: boolean }
  | { ok: false; code: 'unreachable' | 'not_vizier' | 'incompatible_server'; message: string;
      server_version?: string; api_version?: ApiVersion; required?: ApiVersion }
  | { ok: false; code: 'certificate_untrusted'; certificate: Certificate }

type ApiVersion = { major: number; minor: number }   // shown as "1.4"
type Certificate = { sha256: string; subject: string; issuer: string; self_signed: boolean; not_after: string }
```

`insecure_http` is true for `http://` to anything but a loopback address. The WebUI then shows the warning and asks for confirmation before sign-in (FR-026).

### `desktop_account_add(base_url, username, password, trust_sha256?: string, allow_insecure_http?: boolean) → AccountView`

Signs in (`POST /auth/login`), reads `/auth/users/me`, stores the token in the credential store and the account in `accounts.json`, and makes it active (like `desktop_account_switch`). Refusals:

| `code` | When |
|---|---|
| `invalid_credentials` | the server's 401/403, its message kept |
| `certificate_untrusted` | untrusted certificate and no matching `trust_sha256` |
| `insecure_http_refused` | `insecure_http` and `allow_insecure_http` not set |
| `account_exists` | same `base_url` + `username` already saved; `detail.id` names it |
| `credential_store` | the OS store refused; the account is kept for this run only, `message` says so |

### `desktop_account_sign_in(id, password) → AccountView`

For a `signed_out` server account. The username is fixed.

### `desktop_account_switch(id) → { route: string }`

Closes the window's topics and inbox streams, makes `id` active, saves `active`, and returns the account's `last_route`. The WebUI then does `location.replace(route)`. Switching to a `signed_out` account returns `signed_out` without switching. Switching to an `unreachable` account does switch.

### `desktop_account_remember_route(route: string)`

Fire and forget. Called by the WebUI on navigation, debounced to one call a second. Stores `last_route` for the active account.

### `desktop_account_sign_out(id)` / `desktop_account_remove(id)`

Sign out deletes the stored token and marks the account `signed_out`. Remove also deletes the account and its browser profiles, and for `local` only the entry, never the workspace. Either one switches first when `id` is active: to `local` if it exists, otherwise to the next account, otherwise `active = null`.

### `desktop_account_rename(id, label)`

### `desktop_account_trust_forget(id)`

Clears `pinned_cert_sha256`. The next connect asks again.

### `desktop_local_setup()`

Creates This computer on a fresh or server-only install: today's first run (workspace, owner setup), then switches to it.

## Events

| Event | Payload | When |
|---|---|---|
| `desktop://accounts` | `AccountsView` | any account's status, label or order changes |
| `desktop://navigate` | `{ href }` (existing) | also after a local-inbox notification is clicked while a server account was active, once the switch has happened |

`desktop://state` keeps describing the local engine only.

## The transport (`webui/app/api/transport/`)

- `Transport.authMode` is a getter: `'desktop'` while the active account is `local`, `'desktop-remote'` while it is a server account, `'http'` in a browser.
- `DesktopShell` gains `accounts: { list, probe, add, signIn, switch, rememberRoute, signOut, remove, rename, trustForget, setupLocal, onChange }`, wrapping the commands above.
- In `'desktop-remote'`, `session.login` calls `accounts.signIn` for the active account, `session.signOut` calls `accounts.signOut`, and `session.load` waits for the active account's status instead of `desktop://state`.
- A `401` from `api` in `'desktop-remote'` arrives as today's `401` reply. The shell has already marked the account `signed_out`, and the WebUI opens the password prompt for it.
- `boundary.test.ts` stays as is: the new code calls `invoke` only inside `tauri.ts`.

## Unchanged guarantees

- Agent windows (`browser-<n>`) are refused every command above, and the `vizier-asset`/`vizier-app` schemes still answer them 403, in both modes.
- No command returns a session token.
