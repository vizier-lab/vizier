# Contract: OAuth for integrations

The engine half. A kind declares; the client runs; the person consents once.

## 1. What a kind declares

```rust
pub struct OAuthSpec {
    pub authorize_url: &'static str,
    pub token_url: &'static str,
    /// Which listing fields hold what.
    pub client_id_field: &'static str,        // "client_id"
    pub client_secret_field: &'static str,    // "client_secret"
    pub refresh_token_field: &'static str,    // "refresh_token"
    pub account_field: &'static str,          // "account"
    pub granted_scopes_field: &'static str,   // "granted_scopes"
    /// Fixed parameters on the authorize request, e.g. access_type=offline, prompt=consent.
    pub authorize_params: &'static [(&'static str, &'static str)],
}

pub trait IntegrationKind {
    fn oauth(&self) -> Option<OAuthSpec> { None }
    /// The scopes this kind's settings need right now.
    fn scopes(&self, settings: &Value) -> Vec<&'static str> { vec![] }
    /// Whether the settings hold a usable grant.
    fn connected(&self, settings: &Value) -> bool { false }
}
```

Rules:
- `scopes()` is total and cheap: it reads the service switches and returns *only* their scopes. It is
  called on save, on a token refresh and by the tools, and its result must be identical in all three.
- `connected()` is `refresh_token` non-empty; it decides `incomplete` vs `running`, never "healthy".
- A kind that returns `None` behaves exactly as today.

## 2. Starting a flow

`POST /api/v1/agents/{agent_id}/integrations/{integration_id}/oauth/start`

```json
{ "redirect": "server" | "loopback" }
```

- `server`: redirect URI `{base_url}/api/v1/integrations/oauth/callback`; requires `base_url`.
- `loopback`: redirect URI `{base_url}/api/v1/integrations/oauth/callback` where `base_url` is the
  loopback address the desktop set; refused when `base_url`'s host is not `127.0.0.1` or `localhost`.
  There is no second listener: the desktop server is the listener.

Response `200`:

```json
{ "authorize_url": "https://accounts.google.com/o/oauth2/v2/auth?…", "expires_at": "2026-12-12T10:12:00Z" }
```

The server, in one transaction:
1. generates 32 random bytes as `state`, and a PKCE verifier (43–128 chars, unreserved),
   `code_challenge = base64url(sha256(verifier))` without padding, method `S256`;
2. deletes any live row for the same integration, inserts the new one (see data-model §3);
3. returns the URL built from the spec: `client_id`, `redirect_uri`, `response_type=code`,
   `scope` (space-joined `scopes()`), `state`, `code_challenge`, `code_challenge_method=S256`, plus
   `authorize_params`.

Refusals: `400` with `error: "oauth_not_declared"`, `"base_url_required"`, `"no_scopes"` (no service
switched on), `"loopback_not_allowed"`; `403` when the caller may not edit the integration.

## 3. The callback

`GET /api/v1/integrations/oauth/callback?code=…&state=…` — public route, outside `require_auth`,
rate-limited by the existing miss bucket.

Order:
1. `take(state_hash)`; no row → `400` HTML "This sign-in link is no longer valid." (same page for
   unknown, used and expired).
2. Load the integration; unknown, deleted, or not the kind's OAuth → same page.
3. Exchange: `POST {token_url}` form-encoded `grant_type=authorization_code`, `code`,
   `redirect_uri` (the stored one), `client_id`, `client_secret`, `code_verifier`.
4. On success the kind's `merge_oauth_grant(settings, grant)` writes `refresh_token`, `account`
   (from the profile call at the kind's `account_url`), `granted_scopes`; the row is consumed;
   `attention` is cleared; a `Connected` notification is recorded; the page says the account is
   connected and can be closed.
5. On a refusal: the pending row is consumed anyway (a code is single-use), a fixed sentence is
   shown, `attention` is **not** set (a failed sign-in is not a broken grant).

Google's error strings are logged at `debug` with a fixed mapping, never echoed into the page.

## 4. Using and refreshing

```rust
impl GoogleClient { async fn access_token(&self) -> Result<String, GoogleError> }
```

- cache hit with more than 60 s left → use it;
- else `POST {token_url}` `grant_type=refresh_token`, `refresh_token`, `client_id`, `client_secret`;
  read `expires_in` (default 300 s if absent) and store `now + expires_in`;
- update `granted_scopes` if the response carries `scope` (a narrowed grant is detected here);
- `400 invalid_grant` / `401` after a successful refresh → `GoogleError::NeedsAttention` with the
  reason; the integration is marked, the cache entry dropped, one notification recorded;
- `429`/`403 rate limit` → `GoogleError::RateLimited { retry_after }`; attention is **not** set;
- network error → `GoogleError::Transient`; neither attention nor a cursor move.

## 5. Scope escalation

For a connected integration whose settings now ask for scopes outside `granted_scopes`, the save
succeeds but sets `attention = "consent_required"`; the kind's `contribute` returns nothing for the
un-granted services only. A new flow replaces the grant with the wider set; the mark clears.
`scopes()` never returns fewer scopes than a service that is switched on needs, so the diff is exact
set subtraction, not a subtree check.

## 6. Tests this contract implies

- unknown / used / expired state → one page, nothing stored;
- a second `start` invalidates the first state;
- callback with `error=access_denied` consumes the row, sets no attention, stores nothing;
- refresh reads `expires_in` (a stub returning 5 s must refresh again within 10 s);
- `invalid_grant` → attention + no tools + one notification; reconnect clears it;
- scope escalation → attention `consent_required`, calendar tools absent, Gmail tools still present;
- no token, code, verifier or secret appears in any response body or log line (scan).
