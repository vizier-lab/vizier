# Quickstart: Google Workspace addon and the Gmail trigger

Two ways to run this: the end-to-end tests (no Google account, no network) and the manual walk
against a stub Google. The second is what a reviewer does to see the feature.

## 1. Build

```bash
cargo build -p vizier
# the binary gets every addon through `full`; the flag alone is for the lean-build check
cargo build -p vizier-core --features addon-google-workspace
```

Node 20+ is needed for dummyplug (the model side of the e2e tests). PostgreSQL is needed only for
the storage matrix.

## 2. The checks, in the order they fail loudest

```bash
# OAuth: state single use, expiry, loopback, scope set per switch
cargo test -p vizier-core --features addon-google-workspace oauth
cargo test -p vizier-http --features addon-google-workspace --test integrations_oauth

# Tools: presence per service, caps, fencing, no send tool
cargo test -p vizier-core --features addon-google-workspace agents::tools::google_workspace

# Source hook and the monitor's move onto it
cargo test -p vizier-core --features addon-google-workspace trigger_source
cargo test -p vizier-core --features addon-google-workspace monitor

# Push verification and dedup
cargo test -p vizier-core --features addon-google-workspace google_workspace::trigger

# The end-to-end file
cargo test -p vizier-core --features addon-google-workspace --test google_workspace_e2e -- --test-threads=1
```

## 3. The fake Google (in `tests/google_workspace_e2e.rs`)

One axum server on `127.0.0.1:0`, serving:

| Path | Answers |
|---|---|
| `POST /token` | `authorization_code` → a grant; `refresh_token` → a token with a short `expires_in`; `invalid_grant` once a flag is set |
| `POST /gmail/v1/users/me/watch` | `{historyId, expiration}`; records the topic |
| `POST /gmail/v1/users/me/stop` | `{}` |
| `GET /gmail/v1/users/me/history` | records built from a scripted mailbox; `404` when `startHistoryId` is `"stale"` |
| `GET /gmail/v1/users/me/messages`, `/messages/{id}`, `/threads/{id}` | scripted messages with multipart bodies and one attachment |
| `POST /gmail/v1/users/me/drafts` | creates a draft, records it |
| `GET /oauth2/v3/certs` | a test RSA key set (regenerated per run) |
| `POST /v1/{sub}:pull`, `:acknowledge` | scripted Pub/Sub messages, records the ack order |
| `GET /userinfo` | the account address |

A second, tiny server plays Pub/Sub's push sender: it signs a JWT with the test key and POSTs the
wrapped body to the trigger's hook address. Nothing listens on a public port for this; the address
is the in-process server's.

## 4. Manual walk

1. `vizier serve` with `VIZIER_BASE_URL=http://127.0.0.1:8080` and the stub's addresses pointed at by
   an environment override the kind reads in tests only (`VIZIER_GOOGLE_STUB`).
2. Create an agent; install **Google Workspace**; paste `client_id=test.apps.googleusercontent.com`
   and any secret; leave Gmail on, Calendar and Drive off; press **Connect**.
3. The stub's consent page approves; the browser returns to `/api/v1/integrations/oauth/callback`;
   the card shows `person@example.com` and a healthy state.
4. Ask the agent: "search my mail for invoices from acme" → `google_workspace_gmail_search`; "read the newest one" →
   fenced markdown and one attachment listed; "draft a reply saying it is approved" → a draft exists
   and the stub recorded no send (there is no send endpoint).
5. Add a trigger of kind **New Gmail message**: leave delivery on `auto` (it resolves to `poll` with
   no subscription), watch `INBOX`, instruction "summarise it". Use the trigger's test action to
   append one message to the stub mailbox; within one pass a run appears with a fenced payload.
6. Append the same message again with the same Gmail id → the second pass records a duplicate and no
   run appears.
7. Set `history.list` to answer `404` (stub flag) and append a message → the pass resyncs from the
   current position, the payload carries `"resync": "history_expired"`, and the trigger's health
   shows the pass.
8. Configure a topic, subscription and push service account; set delivery to `push`; restart. The
   source registers a watch. Use the stub sender to POST a signed notification → `202`, one run.
   Replay the same `messageId` → `202 duplicate`, no run. Resign with another key, or change `aud`,
   `iss` or `email` → `404 not_found` each time, and the trigger's log shows only a fixed code.
9. Switch Calendar on without reconnecting → the card says consent is needed, no calendar tool
   appears, and Gmail tools still work. Reconnect → the consent asks for the calendar scope, the
   calendar tools appear.
10. Revoke the grant at the stub → the next tool call marks the addon as needing attention, the
    tools disappear, one notification arrives; reconnect → they come back and the trigger's cursor
    is unchanged.

## 5. What each check proves

| Check | Spec | Proves |
|---|---|---|
| scope set per switch | FR-006, SC-003 | a disabled service asks for nothing and gets no tool |
| state single use / expiry | FR-002 | a replayed callback cannot mint a second grant |
| restart keeps the grant | FR-010 | the token is at rest, encrypted, and read back |
| duplicate push | FR-030, SC-004 | one message, one run |
| push racing a poll | FR-030 | the delivery id, not luck |
| expired cursor | FR-032, SC-007 | recovery without invention |
| wrong audience / issuer / signature | FR-027 | the same `404`, nothing recorded |
| revoked grant | FR-005, SC-005 | attention is durable and actionable |
| token scan | FR-042, SC-006 | no secret in a log, a body or a notice |
| no send tool | FR-013, SC-008 | safety does not rest on a setting |

## 6. Not checkable here

- A real Google consent screen, a real `users.watch`, and a real Pub/Sub delivery. The first needs a
  person's Cloud project; the second needs their mailbox; the third needs a topic with the Gmail
  publisher grant. The guide covers all three; the tests use the stub.
- Google's verification and the restricted-scope security assessment — avoided by the
  bring-your-own-client decision (D2), so nothing in this feature depends on them.
- Calendar scope classification: read it from the person's Cloud console (research R13).
