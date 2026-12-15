# Research: Google Workspace Addon with a Gmail Inbox Trigger

Phase 0 for [plan.md](plan.md). Every Google claim below was re-checked against Google's own
documentation on **2026-12-12**; the URL follows the claim. Anything that could not be confirmed is
marked **unverified** and does not carry a requirement.

The previous draft of this spec carried numbers and behaviours that are now wrong. They are listed
in "Corrections", so nobody copies them back in.

## R1 — One OAuth descriptor on the kind, one flow in the engine

**Decision**: `IntegrationKind::oauth()` returns a static `OAuthSpec`: authorize URL, token URL,
`scopes(&settings) -> Vec<&'static str>`, the field keys for client id, client secret, refresh token
and account, and fixed authorize parameters (`access_type=offline`, `prompt=consent`). The flow code
reads nothing else about the provider.

**Rationale**: The issue asks for a client "that an IntegrationKind can declare … reusable later
for Microsoft 365, Slack, GitHub". A descriptor is the smallest thing that satisfies it and keeps
`match` on a provider out of the flow (Constitution II). Google needs `access_type=offline` to issue
a refresh token; that belongs in the descriptor, not in the client.

**Alternatives**: (a) a per-provider `OAuthProvider` trait with one impl per vendor — a second
abstraction layer with one real implementation today, rejected under Lean; (b) reading the endpoints
from a settings blob — puts security-relevant URLs in person-editable JSON, rejected.

## R2 — PKCE, state, and the two redirects

| Claim | Verified | Source |
|---|---|---|
| Desktop clients are public clients; Google directs apps to use PKCE (`code_challenge`, `S256`) | yes | https://developers.google.com/identity/protocols/oauth2/native-app |
| Loopback redirect `http://127.0.0.1:PORT` is the recommended installed-app mechanism; any port is allowed for a Desktop client | yes | same |
| Out-of-band (`urn:ietf:wg:oauth:2.0:oob`) is blocked for production clients since 2023-01-31 | yes | https://developers.google.com/identity/protocols/oauth2/resources/oob-migration |
| The device flow's allowed scopes are only `openid`, `email`, `profile`, `drive.appdata`, `drive.file`, `youtube*` — **no Gmail scope** | yes | https://developers.google.com/identity/protocols/oauth2/limited-input-device#allowedscopes |
| Incremental authorization is not supported for installed apps | yes | native-app guide |

**Decision**: PKCE S256 always; a random 32-byte state kept only as a hash; ten-minute life; single
use; bound to person, integration and the exact redirect. The desktop needs **no extra listener**:
the desktop app *is* a loopback server, so the redirect is its own
`http://127.0.0.1:<port>/api/v1/integrations/oauth/callback`, and the client registered in the
person's Cloud project is of the "Desktop app" type. A served deployment uses a "Web application"
client whose redirect URI is exactly `{base_url}/api/v1/integrations/oauth/callback`.

**Rationale**: The issue's "loopback redirect on a short-lived 127.0.0.1 port" is satisfied by the
server's own loopback address; the alternative (a listener in the desktop shell that forwards the
code to the server) adds a component and a second credential path for no benefit. Device flow is
excluded by Google, as the issue says — now confirmed rather than assumed.

**Unverified**: PKCE is a documented directive ("Always use PKCE"), but the parameters are marked
"Recommended", so enforcement by Google is not documented.

## R3 — Tokens at rest, refresh, and what "revoked" looks like

| Claim | Verified | Source |
|---|---|---|
| Token endpoint `POST https://oauth2.googleapis.com/token`, grants `authorization_code` and `refresh_token` | yes | https://developers.google.com/identity/protocols/oauth2/native-app |
| Access-token lifetime is returned as `expires_in`; **3600 s is not a documented constant** (examples show 3920) | yes (the absence) | same |
| A refresh token dies on: user revoke, 6 months unused, password change **when it carries Gmail scopes**, the 100-token-per-user cap, admin policy, or a Testing-mode consent screen (7 days) | yes | https://developers.google.com/identity/protocols/oauth2 |
| A dead grant answers `invalid_grant` (400) on refresh; `error_subtype` refines it | yes | same |

**Decision**: the refresh token is a `Secret` field, so spec 031 encrypts it at that path; access
tokens live in an in-memory cache and are refreshed when `expires_in` says so (60 s early). Any
`invalid_grant`, or a 401 `UNAUTHENTICATED` from an API call after a successful refresh, sets
`needs_attention`; a 403 rate limit does not.

**Rationale**: Reading `expires_in` avoids a stale assumption; the password-change rule is exactly
the case a person cannot diagnose alone, which is why the reason shown must say "sign in again".

## R4 — Verifying a Pub/Sub push

| Claim | Verified | Source |
|---|---|---|
| Push is a JSON POST: `message.data` (base64), `message.messageId`, `message.publishTime`, `subscription` | yes | https://cloud.google.com/pubsub/docs/push |
| The OIDC JWT arrives as `Authorization: Bearer <token>`, RS256, `kid` in the header | yes | https://cloud.google.com/pubsub/docs/authenticate-push-subscriptions |
| `iss` is `https://accounts.google.com`; Google's own sample accepts `accounts.google.com` too | yes | same |
| `aud` must equal the audience configured on the subscription; the default is the push endpoint URL | yes | same |
| `email` is the configured push service account and `email_verified` must be true | yes | same |
| Tokens may be up to **one hour old** | yes | same |
| Keys come from `https://www.googleapis.com/oauth2/v3/certs` | yes | same + https://accounts.google.com/.well-known/openid-configuration |
| Non-2xx means retry with exponential backoff (100 ms – 60 s); delivery is at-least-once, duplicates are normal | yes | push guide, https://cloud.google.com/pubsub/docs/subscription-overview |
| A subscription is push **or** pull; the type can be changed, not both at once | yes | https://cloud.google.com/pubsub/docs/push |

**Decision**: verify issuer (both spellings), audience (the trigger's own hook URL, overridable per
trigger), service-account address (exact match with the trigger's setting), `email_verified`, `exp`,
and the RS256 signature against cached keys. Every failure is `Intake::Reject`, which the route
already answers exactly like an unknown hook. `authenticates_without_body` runs the same check from
the header alone, so an oversized body is only told `413` to an authenticated sender.

**Sync constraint**: `TriggerKind::receive` is synchronous, so keys are cached; the source refreshes
them at start and when a `kid` is unknown. With no cache the push is refused (fail closed) and
Pub/Sub's retry delivers it later. This is a deliberate trade against making `receive` async, which
would touch every kind and the route.

**Rationale**: A path secret cannot authenticate Google (the issue says so explicitly), and the
`404`-for-everything rule already exists in the hook route — the push path inherits it for free.

## R5 — Delivery modes

| Claim | Verified | Source |
|---|---|---|
| `users.watch` needs `topicName` as `projects/P/topics/N`, an existing topic, publish rights for `gmail-api-push@system.gserviceaccount.com`, same project as the watch call | yes | https://developers.google.com/workspace/gmail/api/reference/rest/v1/users/watch |
| A watch lasts at most 7 days; renewal at least every 7 days, **once a day recommended**; a successful watch emits one immediate notification | yes | https://developers.google.com/workspace/gmail/api/guides/push |
| Notifications are capped at ~1/second/user and may be delayed or dropped; `history.list` is the fallback | yes | same |
| `history.list` takes `startHistoryId`, `historyTypes`, `maxResults` (≤500), `pageToken`, and returns `history[]` + a current `historyId` | yes | https://developers.google.com/workspace/gmail/api/reference/rest/v1/users.history/list |

**Decision**: `auto` resolves to push when `base_url` is set **and** a topic, a subscription and a
push service account are configured; to pull when a subscription exists and the `pubsub_pull` switch
grants the Pub/Sub scope; to poll otherwise. Desktop defaults to poll (D4). The source ticks every
15 s for pull and wake-ups, and runs each trigger's poll on its own `next_run_at` (default 300 s,
floor 60 s). The watch is renewed when under 24 h remain, which lands on roughly one renewal a day.

**Rationale**: The three modes share one history read, so the payload and the dedup are identical
whichever is used; only the trigger and the cursor source differ.

## R6 — The history cursor, and a 404

| Claim | Verified | Source |
|---|---|---|
| An invalid or too-old `startHistoryId` answers **404**; the app must resynchronise | yes | history.list reference |
| The cursor may be valid for "at least a week", sometimes only hours | yes | same |
| History records usually carry only `id` and `threadId`; content needs `messages.get` | yes | same |

**Decision**: a 404 replaces the cursor with the mailbox's current `historyId` (from the profile),
records `resynced_at`, and sets a `resync` marker that the next payload carries as
`{"resync": "history_expired"}`. No message is invented and none is back-filled.

**Rationale**: The issue asks for exactly this ("starts again from now and says so in the run");
reporting it in the payload keeps it inside the fenced data the agent already reads.

## R7 — Dedup, in two layers

**Decision**: (1) the existing delivery table dedups a redelivered Pub/Sub notification by
`message.messageId`; (2) the source admits each message with `delivery_id = "gmail:<message id>"`, so
the same message found twice — push then poll, or two overlapping history windows — is a duplicate
and starts nothing. The cursor advances only after the admissions return.

**Rationale**: At-least-once delivery is documented, and a push racing a poll is the realistic
double-fire; one delivery id per message covers both without a second store.

## R8 — The payload

| Claim | Verified | Source |
|---|---|---|
| `id`, `threadId`, `labelIds`, `snippet`, `internalDate` (epoch ms as a string), `payload`, `sizeEstimate` | yes | https://developers.google.com/workspace/gmail/api/reference/rest/v1/users.messages |
| `payload` is a `MessagePart` tree: `mimeType`, `headers[]`, `body{size,data,attachmentId}`, `parts[]` | yes | same |
| `format` is `minimal`, `full`, `raw` or `metadata`; `full` gives the parsed tree, `raw` the RFC 2822 bytes | yes | https://developers.google.com/workspace/gmail/api/reference/rest/v1/Format |
| An attachment's bytes come from `messages.attachments.get` | yes | https://developers.google.com/workspace/gmail/api/reference/rest/v1/users.messages.attachments |

**Decision**: `format=full`, top-level headers for from/to/subject/date, `internalDate` for the date,
a depth-first walk that prefers `text/plain` and converts `text/html` otherwise, the body capped at
8 KiB, attachments as `{name, size}` only. The event payload is the message object, fenced by the
existing `accept` path.

**Rationale**: `format=full` costs 60 units instead of 20 but saves a second call per message and
gives both body parts; the caps keep a 10-message payload inside the hook's body limit.

## R9 — Scopes per service

**Decision**: the scope set is computed from the three switches, never requested up front:

| Switch | Scopes |
|---|---|
| Gmail | `gmail.readonly`, `gmail.compose` |
| Calendar | `calendar.readonly` |
| Drive, Docs and Sheets | `drive.readonly`, `documents.readonly`, `spreadsheets.readonly` |
| Pub/Sub pull (advanced, off) | `pubsub` |

| Claim | Verified | Source |
|---|---|---|
| `gmail.readonly`, `gmail.compose`, `gmail.modify`, `gmail.metadata` are **restricted**; `gmail.send` is sensitive; `gmail.labels` is non-sensitive | yes | https://developers.google.com/workspace/gmail/api/auth/scopes |
| `drive.readonly` is restricted; `drive.file` is not (but only sees files the app created or the user picked) | yes | https://developers.google.com/workspace/drive/api/guides/api-specific-auth |
| `documents.readonly` and `spreadsheets.readonly` are sensitive | yes | https://developers.google.com/workspace/docs/api/auth , https://developers.google.com/workspace/sheets/api/scopes |
| Restricted scopes on a server require a security assessment (CASA), renewed yearly | yes | https://developers.google.com/identity/protocols/oauth2/production-readiness/restricted-scope-verification |
| Calendar scope sensitivity is **not** stated on the Calendar scopes page | yes (absence) | https://developers.google.com/workspace/calendar/api/auth |

**Consequence for the plan**: a bring-your-own client keeps the verification burden on the person's
own project (D2). `drive.readonly` is chosen over `drive.file` because search and read of arbitrary
files is the feature; the cost is a restricted scope, which is why Drive is off by default.
Calendar's classification must be read from the person's Cloud console (unverified), so the guide
says "sensitive or restricted" rather than promising a timeline.

## R10 — Quotas

| Claim | Verified | Source |
|---|---|---|
| Gmail per user: **6,000 units/minute**; per project **1,200,000/minute** | yes | https://developers.google.com/workspace/gmail/api/reference/quota |
| There is **no published daily unit quota** any more | yes (absence) | same |
| Unit cost: `watch` 100, `history.list` 2, `messages.list` 5, `messages.get` 20 (60 for `full`/`raw`) | yes | same |
| Exceeding it answers 403 "User rate limit exceeded"; back off | yes | same |
| Calendar: 10,000 requests/min/project, 600/min/user; Drive: 325,000 units/min/user | yes | calendar/guides/quota , drive/api/guides/limits |

**Decision**: a pass makes at most 100 calls and 10 message reads; a 403 pauses the trigger with
backoff and never marks the connection as needing a person.

## R11 — The source hook, and moving the monitor onto it

**Decision**: `TriggerKind::source() -> Option<Arc<dyn TriggerSource>>` (default `None`);
`#[async_trait] TriggerSource { fn id(&self) -> &'static str; async fn run(&self, deps, gate); }`.
The scheduler iterates `TriggerKinds::all()` and spawns each declared source once. `monitor.rs`'s
`run_source` becomes `MonitorSource::run` with the same body. The `trigger_monitor` table becomes
`trigger_source_state` (`trigger_id` key, `state` JSON, `next_run_at`, `last_run_at`, `failures`,
`failed_at`, `last_error`) with a data move in the migration. The three `kind == "monitor"` branches
in `service/triggers.rs` and `monitor.rs` read the state table instead of a kind id.

**Rationale**: The docs already admit the gap (`docs/architecture/triggers.md`: "There is no generic
long-running source yet"). Two spawn paths would be the defect Principle II forbids; the move also
gives the Gmail trigger the same visible health (last/next pass, last error) the monitor has.

**Alternative rejected**: leaving the monitor alone and adding a second spawn — cheaper now, adds a
fourth kind-id branch, and the next Google source would add a fifth.

## R12 — `needs_attention` for an integration

**Decision**: a nullable `attention` text column on `integration`, written through one helper that
also notifies the owner once per distinct reason, surfaced as
`IntegrationStatus::NeedsAttention { reason }`. Cleared when a save produces a grant the addon can
use, or when a call succeeds.

**Rationale**: The trigger has had this field since 071; an integration's only durable carrier today
is `IntegrationHealth`, an in-memory map that a restart empties — so a revoked grant would silently
come back as "healthy" with no tools. Reusing `Failed` would conflate a channel's fatal error with a
recoverable sign-in.

## R13 — Unverified, and therefore not relied on

- **Access-token lifetime of 3600 s** — not documented; read `expires_in`.
- **Calendar scope classification** — absent from Google's Calendar scopes page; the plan treats it
  as "sensitive or restricted" and defers to the Cloud console.
- **Whether `gmail.metadata` is enforced for `q`/`format`** — documented as a limitation, not tested
  here; this version does not use the metadata scope.
- **Pub/Sub subscription auto-expiry (31 days idle)** — documented, but whether the person's
  project has it disabled is theirs to know; the guide mentions it, the code does not depend on it.
- **Whether Google enforces PKCE** for desktop clients — directed but not stated as enforced.

## Corrections to the previous draft

1. **Gmail rate limit**: the old figure (250 units/user/minute) is stale. It is **6,000/minute/user**
   (1,200,000/project) and there is no published daily unit quota.
2. **Device flow**: not "does not allow Gmail scopes" as a guess — it is a documented allow-list that
   excludes them, which is why the loopback flow is mandatory.
3. **Access-token lifetime**: do not hard-code 3600 s.
4. **`users.watch` renewal**: the 7-day limit is hard and daily renewal is Google's recommendation;
   the old "watchdog" thread with no anchor in the trigger runtime is replaced by the source hook.
5. **No side panel, no Apps Script, no manifest**: the old draft's whole premise was removed with it.
