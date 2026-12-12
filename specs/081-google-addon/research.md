# Research: Google Workspace Add-on for Gmail (081)

**Date**: 2026-12-03 · **Branch**: `081-google-addon` · **Spec**: [spec.md](./spec.md)

Everything below was checked against primary sources on 2026-12-03 (Google's developer and Cloud
documentation, and the named RFCs); each finding carries its URL. Anything not confirmed by a primary
source is marked **unverified** and is never used as the basis of a requirement. Code findings were read
from this checkout at `64ec48ac`.

## Findings

### F1. The two add-on runtimes, and the one this feature uses

A Google Workspace add-on that appears in Gmail is either an **Apps Script add-on** (the UI is built with
`CardService` inside Apps Script) or an **HTTP add-on** (any backend serves card JSON over HTTPS; the
deployment is registered through the Workspace Marketplace SDK, resource `projects.deployments`). Both
declare `addOns.gmail.contextualTriggers` (exactly one, `unconditional`), an optional
`composeTrigger` with **one** action and `draftAccess: NONE | METADATA`, and an optional homepage trigger.
The contextual trigger fires when a message is opened while the add-on is open, when the add-on starts on a
message, and when the person switches messages. The event carries `gmail.messageId`, `gmail.threadId` and a
temporary access token; an HTTP add-on also receives `authorizationEventObject.systemIdToken` (an OIDC ID
token for the deployment's service account), `userOAuthToken` and, when asked for, `userIdToken`.
(https://developers.google.com/apps-script/manifest/gmail-addons,
https://developers.google.com/workspace/add-ons/guides/alternate-runtimes,
https://developers.google.com/workspace/add-ons/concepts/event-objects)

Cards are a fixed widget set (header, sections, text/decorated text, images by public URL, buttons,
selection inputs, text/date/time inputs, grids, fixed footer, peek card) with **no HTML, CSS or
client-side script**, at most 100 widgets per card and 100 sections; external links and URL fetches must be
allow-listed in the manifest. (https://developers.google.com/workspace/add-ons/concepts/widgets,
https://developers.google.com/workspace/add-ons/guides/workspace-restrictions)

An add-on execution may run **30 seconds**; a plain Apps Script execution 6 minutes; URL Fetch 20k/day on a
consumer account, 100k on Workspace. No official page states a card/JSON byte limit, a per-message
contextual-trigger quota or an HTTP-runtime request timeout — **unverified**, and the design does not rely
on any of them. (https://developers.google.com/apps-script/guides/services/quotas)

### F2. Scopes decide the compliance burden

| Scope | Class | Grants |
|---|---|---|
| `gmail.addons.current.action.compose` | non-sensitive | drafts and send while the add-on is in use; required by a compose trigger |
| `gmail.addons.current.message.metadata` | sensitive | headers of the open message (no body) |
| `gmail.addons.current.message.readonly` | sensitive | the open message and the rest of its thread |
| `gmail.readonly`, `gmail.compose`, `gmail.modify` | **restricted** | any message read / drafts+send / read+compose+labels, no permanent delete |

(https://developers.google.com/workspace/gmail/api/auth/scopes,
https://developers.google.com/workspace/add-ons/concepts/workspace-scopes)

Two consequences drive the whole plan:

1. `users.watch` requires `mail.google.com`, `gmail.modify`, `gmail.readonly` or `gmail.metadata` — all
   restricted. The `gmail.addons.current.*` scopes **cannot** register a watch.
   (https://developers.google.com/workspace/gmail/api/reference/rest/v1/users/watch)
2. A public app holding restricted scopes needs OAuth verification **and** an annual security assessment
   (Google now calls the levels AL1/AL2; "CASA tier" is the older name). Internal-use apps are exempt, and
   apps under 100 users may be used unverified subject to a disclosure screen.
   (https://support.google.com/cloud/answer/13464323, https://support.google.com/cloud/answer/13465431)

So the panel alone (sensitive scopes) and ingestion (restricted scope) have different costs, and the spec
offers them as separate modes.

### F3. Gmail push: `watch`, `history.list`, and the traps

`users.watch` takes `topicName` (`projects/{project}/topics/{topic}`, project must match the OAuth client's
project), optional `labelIds` with `labelFilterBehavior` `include`/`exclude`, and returns `historyId` and
`expiration` (epoch milliseconds). A successful watch **immediately publishes one notification**. The
mailbox emits at most **one notification per second** and drops the excess; a watch must be renewed before
it expires, "at least once every 7 days", with a daily renewal recommended; `users.stop` is empty-bodied
and takes "a few minutes" to take effect, so queued notifications still arrive afterwards.
(https://developers.google.com/workspace/gmail/api/reference/rest/v1/users/watch,
https://developers.google.com/workspace/gmail/api/guides/push,
https://developers.google.com/workspace/gmail/api/reference/rest/v1/users/stop)

`history.list` requires `startHistoryId`, pages at 100 by default (max 500), and answers 404 for an
"invalid or out of date" position, which "should" trigger a full sync; a position is "typically valid for
at least a week, but in some rare circumstances ... only a few hours". Critically, the push guide's own
worked example passes the **watch-time** `historyId` as `startHistoryId` and only persists the response's
top-level `historyId` afterwards — using the notification's `historyId` as the cursor skips that window.
Notification delivery is documented as possibly "delayed or dropped", and the guide recommends a periodic
`history.list` fallback when a mailbox goes quiet.
(https://developers.google.com/workspace/gmail/api/reference/rest/v1/users.history/list,
https://developers.google.com/workspace/gmail/api/guides/sync,
https://developers.google.com/workspace/gmail/api/guides/push)

### F4. The push envelope and what a handler must verify

The default (wrapped) push is `POST` with
`{"message":{"data":"<base64url>","messageId":"…","publishTime":"…","attributes":{…}},"subscription":"projects/…/subscriptions/…"}`;
decoded, Gmail's payload is exactly `{"emailAddress":"…","historyId":"…"}`. `message.messageId` is a Pub/Sub
id "unrelated to Gmail messages" and is the idempotency key. Unwrapped delivery (`--push-no-wrapper`) is
not what the Gmail guide assumes and is not used.
(https://developers.google.com/workspace/gmail/api/guides/push,
https://docs.cloud.google.com/pubsub/docs/push)

Push authentication is an OIDC JWT in `Authorization: Bearer` signed by the configured service account.
Signature (RS256, key by `kid`, JWKS at `https://www.googleapis.com/oauth2/v3/certs` via
`https://accounts.google.com/.well-known/openid-configuration`), `iss` (`https://accounts.google.com`),
`aud` (the subscription's configured audience, defaulting to the push endpoint URL), `email` (must equal
the configured service account — the docs call out that signature checks alone do not cover it),
`email_verified` and `exp` must all be checked; tokens "may be up to an hour old", so `iat` freshness must
not be enforced. A firewall or WAF in front of the endpoint has to allow the traffic, and Pub/Sub does not
verify domain ownership, so the JWT is the only gate.
(https://docs.cloud.google.com/pubsub/docs/authenticate-push-subscriptions,
https://developers.google.com/identity/openid-connect/openid-connect)

### F5. Delivery semantics: at-least-once, and the numbers that matter

Ack codes are 102, 200, 201, 202, 204; anything else is a nack. Default ack deadline is 10 s (max 600 s)
and cannot be changed per message on a push subscription; push backoff runs 100 ms → 60 s; a retry policy
adds 10 s → 600 s (configurable); delivery is at-least-once with no ordering, so a handler must be
idempotent. Retention defaults to 7 days (max 31), after which a message may be discarded
"independent of the acknowledgment state"; a subscription with no activity for 31 days expires. A
dead-letter topic caps attempts at 5–100 and is the only way `deliveryAttempt` appears.
(https://docs.cloud.google.com/pubsub/docs/subscription-overview,
https://docs.cloud.google.com/pubsub/docs/subscription-properties,
https://docs.cloud.google.com/pubsub/docs/subscription-retry-policy,
https://docs.cloud.google.com/pubsub/docs/dead-letter-topics)

Why this matters: retention plus Gmail's own "may be dropped" means a reconciliation timer is not a nicety.

### F6. Quotas and cost are not the constraint; Gmail's per-user unit budget is

Pub/Sub: 10 MB per message, 10,000 topics and subscriptions per project, 6,000 admin operations/minute; the
first **10 GiB/month** of delivery is free, then **$40/TiB**, storage $0.27/GiB-month. A Gmail notification
is ~150 bytes, so a single mailbox is thousands of times inside the free tier.
(https://docs.cloud.google.com/pubsub/quotas, https://cloud.google.com/pubsub/pricing)

Gmail: 1,200,000 units/minute per project, **6,000 units/minute per user**, 80,000,000 units/day. Per call:
`watch` 100, `stop` 50, `history.list` 2, `messages.get` 20 (60 with a full body), `drafts.create` 10,
`messages.send` 100. With a stored cursor, `history.list` costs 2 units per poll, so the reconciliation
fallback is cheap; `messages.get` dominates, which is why bodies are fetched lazily and cached.
(https://developers.google.com/workspace/gmail/api/reference/quota)

Derived (arithmetic, not a quoted figure): 1,000 mailboxes renewed in the same minute cost 100,000 units,
8.3% of the project's per-minute budget — renewal must be spread, not bursted.

### F7. Refresh tokens: what actually expires, and what Google recommends

A refresh token expires after **7 days only** for an External app left in "Testing" publishing status (and
then only when it holds scopes beyond `openid`/`email`/`profile`); a published or internal app's token is
long-lived until revoked. An app has a limit of **100 refresh tokens per Google account per client id**,
and issuing a new one silently invalidates the oldest — so calling consent with `prompt=consent` on every
sign-in would progressively break other installations. Revocation is
`POST https://oauth2.googleapis.com/revoke` with the token form-encoded; revoking an access token also
kills its refresh token, and revoking clears every scope that user granted to the project. Incremental
authorization (`include_granted_scopes=true`) is the supported way to add the ingestion scope to an existing
panel-only grant without a second consent screen for everything.
(https://support.google.com/cloud/answer/15549257,
https://developers.google.com/identity/protocols/oauth2/web-server)

RFC 9700 requires refresh-token rotation and sender constraint for **public** clients; Vizier's backend is a
confidential client, and Google (as the authorization server) does not rotate refresh tokens on request, so
the rotation arm cannot be implemented. Compensating controls: encryption at rest with record-bound AAD,
revocation on disconnect, a single stored token per mailbox, and detection of `invalid_grant` as a terminal
"needs authorisation" state. (https://www.rfc-editor.org/rfc/rfc9700)

### F8. Where a long-lived Google grant may live in this codebase

Three candidate homes were compared against the existing code:

- **`agent_secret` (spec 027)** — rejected. `get_secret` returns the value to any script in that agent's
  turn, so storing a mailbox-wide OAuth grant there hands every prompt-injected script full mailbox access;
  it is also per agent, not per connection.
- **A new encrypted column on a new table** — rejected as a second encryption path. Spec 031 already
  protects every `integration.settings` field the kind declares as `Secret`, with record-bound AAD
  (`vizier:secrets:v1 ␟ integration ␟ <id> ␟ settings ␟ refresh_token`) and redaction on every response
  (`IntegrationKind::redact` / `merge_secrets`).
- **`integration.settings` on a channel-family integration (chosen)** — encryption, redaction, "leave the
  field out to keep it", event history and per-agent ownership all come for free.

Non-secret state (history position, expiry, status) goes in a `google_mailbox` table keyed by the
integration id, so a status read never decrypts a token.

### F9. Runtime seams the feature must use

- Integrations: one `IntegrationKind` per kind (`id`, `family`, `listing` fields, `validate`, `missing`,
  `redact`, `merge_secrets`, `contribute` tools, optional `reader`, optional `trigger_kinds`), registered in
  `IntegrationKinds::builtin()`; addon tools are named `<id>_<tool>` under the addon id as their category.
  A new kind therefore needs no API, page or agent-form change (`crates/vizier-core/src/integrations/`).
- Conversations: `VizierChannelId` is the conversation identity; a new surface adds a variant plus its
  `to_slug`, `usage_activity`, and any `platform()` answer, exactly as `App` (072) and `Trigger` (071) did
  (`crates/vizier-core/src/schema/session.rs`).
- Nothing in `agents/process.rs` needs to know about Gmail if the request is sent by a pump that holds the
  reply receiver — that is how the scheduler consumes task runs and how a trigger run's reply is delivered.
- Public unauthenticated HTTP already exists for trigger webhooks (`crates/vizier-http/src/api/v1/hooks.rs`):
  body limit layer, `client_address` with `trusted_proxies`, one shared miss bucket, and one refusal body for
  every miss. The push endpoint follows that shape.
- Storage: SQLite schema is idempotent `init_*_schema`; PostgreSQL needs one ordered migration, after
  `0020_triggers.sql`.
- `jsonwebtoken` 11 (aws_lc_rs) is already a workspace dependency (used by `vizier-http`), `reqwest` and
  `ring` are too, so JWT verification and the JWKS fetch add no crate.

### F10. What the distribution shapes cost (from the OAuth review)

Own Cloud project + internal app: no review, no assessment, no 7-day token expiry, no 100-user cap; the
operator is the only data controller. Private Marketplace listing in the operator's domain: available
immediately, no review; visibility (public/private) is **permanent once saved**. Vendor-owned public
listing: verification, annual AL1/AL2 assessment, a hosted test instance for reviewers, and a privacy policy
naming the vendor. Domain-wide delegation is an admin trust mechanism (client id + explicit scopes), not a
distribution path, and grants access to every user's data without consent.
(https://developers.google.com/workspace/marketplace/enable-configure-sdk,
https://developers.google.com/workspace/marketplace/how-to-publish,
https://developers.google.com/workspace/marketplace/about-app-review,
https://support.google.com/a/answer/162106)

## Decisions

### D1. Distribution: own OAuth client is the supported default; the other shapes are documented

**Decision**: the deployment ships an OAuth *client configuration* (client id/secret, topic, audience,
service account) entered by the operator; the add-on manifest template is parameterised by the deployment's
public URL. Private listing and a vendor-owned public client are documented alternatives with their costs.
**Rationale**: this is self-hosted software; making the vendor the data controller of every customer's mail
is wrong by default, and per-customer projects are also the only shape with no review latency.
**Alternatives**: (a) a single vendor client for everyone — one review, but the vendor holds restricted-scope
data for all users, which is a different product; (b) Apps Script per deployment — moves the OAuth client
into every user's script, still restricted, adds a second deploy surface.
**Needs approval** (Darma): yes.

### D2. Runtime: HTTP add-on whose cards Vizier serves

**Decision**: an HTTP add-on; cards are JSON produced by Vizier; the manifest lives in the repository under
`deploy/google/` and points at the deployment's URL.
**Rationale**: one process, one deploy, cards call the same service layer and authorization as the WebUI;
no Apps Script project per operator to keep in sync; the 30-second budget is identical either way.
**Alternatives**: Apps Script add-on — would need a second codebase in a second language, with its own
versioning, and would still call Vizier over HTTP for anything real.

### D3. Two modes: panel only, and ingestion

**Decision**: panel-only uses `gmail.addons.current.message.readonly` + `gmail.addons.current.action.compose`
+ identity; ingestion adds `gmail.modify` and is a separate opt-in per deployment and per connection.
**Rationale**: the compliance cost (verification + annual assessment for a public app) must be avoidable by
someone who only wants the panel; the two modes also fail independently.
**Alternatives**: one mode with restricted scopes always — simpler, but forces the assessment on every
user and blocks the panel where Pub/Sub is unavailable.

### D4. Replies are drafts; `messages.send` is never requested

**Decision**: every answer that leaves Vizier for Gmail is a draft in the thread; `gmail.modify` (which
includes drafts) is the only write scope; no send scope, no delete.
**Rationale**: matches the feature decision, removes the worst failure mode (an agent sending mail), and
keeps the scope list at one restricted scope.
**Alternatives**: send with a confirmation card — more power, more scope, more review, and an irreversible
action behind a button press.

### D5. Grant storage: integration settings (encrypted), state in `google_mailbox`

See F8. **Decision**: refresh token in `integration.settings.refresh_token` (a `Secret` field), everything
else in a non-secret table.
**Alternatives**: `agent_secret` (rejected, readable by scripts), new encrypted table (rejected, second
encryption path).

### D6. Conversation identity: `VizierChannelId::Gmail(connection_id, thread_id)`

**Decision**: one conversation per Gmail thread per connection, with `usage_activity` = a new `Gmail`
activity and no `platform()` answer (it is not a chat platform).
**Rationale**: a thread is a conversation, and the existing history, memory and steering machinery then work
unchanged; the connection id (not the address) in the slug keeps personal data out of storage keys.
**Alternatives**: (a) reuse `HTTP(user, "gmail__…")` — would be treated as a WebUI chat and inherit web
access rules it should not have; (b) one trigger run per message — no thread continuity and no place for the
panel's turns.

### D7. Push endpoint: one public URL, JWT as the only authentication

**Decision**: `POST /api/v1/google/push`, outside `require_auth`, verifying the OIDC token before reading
the body, with a 64 KiB body cap and the shared per-address miss bucket; unknown mailboxes are acked.
**Rationale**: this is exactly how Pub/Sub authenticates push; a secret in the URL would leak through proxy
logs and `Referer`s and is not what Google's docs describe.
**Alternatives**: per-connection secret URL (rejected); Cloud Run/Cloud Functions front door (rejected:
adds a required cloud component to a self-hosted product).

### D8. Idempotency: three guards, each with its own job

**Decision**: `google_push_delivery(subscription, message_id)` unique, insert-or-ignore, before any work;
`google_mail_event(connection_id, gmail_message_id)` unique, so two notifications covering one message
produce one event; a monotonic `history_id` on `google_mailbox` so an old notification cannot rewind the
cursor.
**Rationale**: Pub/Sub redelivers, Gmail can send several notifications for one change, and both must be
cheap to reject — the first in one insert, the second in one insert.
**Alternatives**: dedupe only by message id — loses the ability to ack a replay before calling Gmail at all;
dedupe in memory — lost on restart, which is precisely when redelivery happens.

### D9. Watch ownership: one active watch per mailbox, chosen deterministically

**Decision**: when several connections name one mailbox, the oldest enabled connection watches; the others
are `passive` and still serve the panel and drafts from their own grant.
**Rationale**: Gmail's documented model is one watch per mailbox with one position; multiple concurrent
watches are **unverified** and would make two cursors disagree.
**Alternatives**: one watch and fan-out to every agent — more moving parts for a rare case; forbid the second
connection — surprises a person who wants two agents on one mailbox.

### D10. Reply path: a pump holds the reply channel

**Decision**: the mailbox pump sends the request and receives the reply itself, then creates the draft; the
agent loop is untouched.
**Rationale**: no new branch in `process.rs`, no channel-specific response code in the loop, and the same
pattern the scheduler already uses for task runs.
**Alternatives**: teach `process.rs` to route Gmail replies — a per-channel branch in the engine's hottest
path, against Principle II.

### D11. Panel UX: start, then refresh

**Decision**: an ask returns a "working" card with a Refresh action and a turn id; Refresh re-reads the
turn's state.
**Rationale**: 30 seconds is the hard budget and an agent turn with tools regularly exceeds it; a card cannot
stream.
**Alternatives**: block until the turn finishes (fails on any long turn, and a failed card loses the turn's
identity); background-only with a notification (acceptable, and offered as the fallback when the card
budget is exceeded).

### D12. JWT verification: `jsonwebtoken` over a cached JWKS

**Decision**: `jsonwebtoken` (already a workspace dependency) with `RS256` + `kid` lookup, keys cached from
Google's JWKS and refreshed on an unknown `kid`, validated with `Validation { iss, aud, algorithms }` plus
explicit `email`/`email_verified` checks.
**Rationale**: no new crate, and the same library the server already uses for its own tokens.
**Alternatives**: `tokeninfo` per request (throttled, network per push, documented as debugging-only).

### D13. Reconciliation: schedule, startup, and after a 404

**Decision**: reconcile every 15 minutes per watching connection, at startup before the first notification
is trusted, and whenever `history.list` answers 404 (one full sync bounded to 7 days or 500 messages, then
resume incrementally and report the recovered count).
**Rationale**: Pub/Sub retention is 7 days and Gmail's own delivery "might be ... dropped"; a 404 is terminal
and retrying it is a loop.
**Alternatives**: reconcile only on a timer (a restart leaves a visible gap); reconcile only on 404 (a lost
notification is never noticed).

### D14. Gating: `addon-gmail` cargo feature, config presence, and no API-shape change

**Decision**: feature flag `addon-gmail` (in `full`), all routes and the pump mounted only when the feature
is compiled **and** `vizier.google` is configured; `GET /utils/capabilities` reports `google_addon:
"off" | "panel" | "ingest"`; no existing endpoint changes shape.
**Rationale**: constitution (optional capability behind a flag, flag never changes API shape); a deployment
without the configuration behaves exactly as before.
**Alternatives**: always-on routes answering 503 — leaks a surface into every deployment.

### D15. Test seam: a `GoogleApi` trait, not a fake mode

**Decision**: the Gmail calls the feature needs (profile, watch, stop, history, get message, create draft)
sit behind one trait with an HTTP implementation and a test double; JWKS keys are injected in tests.
**Rationale**: two real implementations justify the trait (Principle I), it keeps production code free of
test branches, and it is how `VizierModel`, `CatalogueSource` and the channel `Reader` already work.
**Alternatives**: a `VIZIER_GOOGLE_FAKE=1` switch inside the production client — a test branch shipped to
operators.

## Open items (unverified, not relied on)

1. Whether Gmail tolerates more than one watch per mailbox; D9 avoids needing an answer.
2. Whether Pub/Sub `messageId` is stable across redelivery (implied, never stated); D8 does not depend on it
   alone — the Gmail message id is the second key.
3. A numeric per-push HTTP timeout; only the ack deadline (10 s default) is documented, so the handler does
   no Gmail work inline.
4. Any card/JSON byte limit, contextual-trigger quota, or OAuth/CASA duration in weeks.
5. Whether Gmail ever populates push `attributes`; the handler ignores them.
6. The exact granted lifetime of a `watch`; `expiration` from the response is treated as authoritative.
