# Contract: HTTP routes

Base `/api/v1/google`. Response envelope is the server's existing one:
`{ "status": <u16>, "message": <string|null>, "data": <T|null> }`; failures carry a `details` object with
`{"error": "<code>"}`. Every route is absent (`404`, no body) when the feature is not compiled or
`vizier.google` is not configured — a deployment cannot tell an unconfigured Vizier from an old one.

Permissions follow the secrets/artifacts pattern: `all_agents:google` or `owned_agents:google`.

## Routes

| Method | Path | Auth | Purpose |
|---|---|---|---|
| `GET` | `/connections` | `require_auth` + `google` view | list the caller's visible connections |
| `POST` | `/connections/oauth/start` | `require_auth` + `google` manage | begin consent; returns the Google URL and a `state` |
| `GET` | `/connections/oauth/callback` | public, `state` + `code` | exchange the code, create/update the connection, redirect to the WebUI |
| `GET` | `/connections/{id}` | `require_auth` + view | one connection's status |
| `PATCH` | `/connections/{id}` | manage | change `agent_id`, `policy`, `mode` |
| `POST` | `/connections/{id}/reconnect` | manage | incremental consent for a connection in `needs_authorisation` |
| `POST` | `/connections/{id}/resync` | manage | ask for one reconciliation now |
| `DELETE` | `/connections/{id}` | manage | disconnect: `stop`, delete grant, keep conversations |
| `GET` | `/connections/{id}/events` | view | recent `google_mail_event` rows, metadata only |
| `POST` | `/addon` | Google-signed (system ID token) | **contracts/addon-cards.md** |
| `POST` | `/push` | Google-signed (OIDC JWT) | **contracts/pubsub-push.md** |

`GET /utils/capabilities` gains two fields:

```json
{ "google_addon": "off", "google_distribution": null }
{ "google_addon": "panel", "google_distribution": "own_client" }
{ "google_addon": "ingest", "google_distribution": "private_listing" }
```

`google_addon` is `off` | `panel` | `ingest`; `google_distribution` is `own_client` | `private_listing` |
`public_listing` | `null`.

## Types

```jsonc
// Connection (one row of google_mailbox + integration identity)
{
  "id": "int_…",
  "email": "dana@acme.com",
  "agent_id": "agt_…",
  "agent_name": "Archivist",
  "mode": "panel",                  // panel | ingest
  "policy": "notify",               // notify | draft
  "watch_state": "watching",        // idle | watching | passive | needs_authorisation | failed
  "watch_expires_at": "2026-12-10T08:15:02Z",
  "history_read_at": "2026-12-03T09:41:00Z",
  "history_kind": "incremental",
  "reconcile_at": "2026-12-03T09:30:00Z",
  "ingested_today": 14,
  "last_error": null,
  "last_error_at": null,
  "scopes": ["openid", "email", "…/auth/gmail.modify"],
  "created_at": "2026-12-01T10:00:00Z"
}
```

No field ever carries the refresh token, the access token, a client secret, or a message body. `email` is
returned to someone who may view the connection and is the only personal datum in the payload.

```jsonc
// Event (metadata only)
{
  "id": 9182,
  "message_id": "18c…",
  "thread_id": "18c…",
  "direction": "inbound",
  "from": { "name": "Dana Whitfield", "address": "dana@acme.com" },
  "subject": "Renewal terms",
  "sent_at": "2026-12-03T09:38:11Z",
  "status": "drafted",
  "reason": null,
  "draft_id": "gd_…",
  "attachments": [ { "name": "terms.pdf", "mime": "application/pdf", "size": 182341 } ]
}
```

## Status codes

| Code | When | `details.error` |
|---|---|---|
| 400 | bad body, unknown mode/policy, `policy=draft` with `mode=panel` | `invalid_request` |
| 401 | no session; panel/push token failed verification | `unauthorized` |
| 403 | authenticated without the permission | `forbidden` |
| 404 | unknown connection **or** another person's connection (identical) | `not_found` |
| 409 | a second connection would take the mailbox's only watch and the request insisted on `watching` | `watch_held` |
| 422 | `mode=ingest` without the restricted scope in the grant | `scope_missing` |
| 429 | rate limited | `rate_limited` |
| 503 | storage or Gmail unavailable | `unavailable` |

## OAuth start / callback

1. `POST /connections/oauth/start` with `{mode, agent_id}` returns
   `{"url": "https://accounts.google.com/o/oauth2/v2/auth?…", "state": "<opaque>"}`. The URL carries
   `access_type=offline`, `include_granted_scopes=true`, `prompt=consent` **only when a refresh token is
   not yet stored** (research F7: repeated consent invalidates the oldest of 100 tokens), and the exact
   scope list for the mode.
2. Google redirects to `/connections/oauth/callback?state=…&code=…`. The callback validates `state` against
   the stored, single-use, 10-minute record, exchanges the code, reads `users.getProfile`, and either creates
   the connection (if the address is free) or updates the existing one owned by the same person.
3. It then redirects to `<webui>/settings/google?connection=<id>`; the fragment never carries a token.

The `state` record is bound to the person and the mode, so a callback cannot create a connection for another
user or with another mode.

## Disconnect

`DELETE /connections/{id}` is one service call: `users.stop` (best effort, failure logged, never blocks),
delete the integration's settings secrets, mark the row `idle`, delete `google_push_delivery` rows older
than the retention window, and publish `IntegrationChanged`. Conversations, events and drafts stay. A second
disconnect is `404`.
