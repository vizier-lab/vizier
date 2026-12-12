# Data Model: Google Workspace Addon with a Gmail Inbox Trigger

Two new tables, one new column, one in-memory cache, and two JSON shapes the settings already carry.
Nothing existing changes shape except the monitor's record, which becomes the source record.

## 1. Integration (table `integration` — changed)

| Column | Type | Change | Notes |
|---|---|---|---|
| `attention` | TEXT NULL | **new** | Why a person must act, or NULL. Written and cleared by one helper; never at rest unencrypted because it holds no secret — only a fixed sentence from a closed set. |

`IntegrationStatus` gains:

```text
NeedsAttention { reason: String }
```

Validation: the reason is one of `invalid_grant` (sign in again), `consent_required` (a service was
switched on whose scopes were not granted), `account_mismatch`, `client_rejected` (the client id or
secret was refused). The text shown comes from a fixed table, never from Google's response body.

### Transitions

```text
incomplete ──(client id + secret saved)──> disabled? no ──> connecting ──(callback OK)──> running
running ────(refresh refused)──────────> needs_attention ──(reconnect)──> running
running ────(service switched on, scope not granted)──> needs_attention(consent_required)
needs_attention ──(save that changes client_id/secret)──> needs_attention (kept: the grant is dead)
needs_attention ──(grant replaced by a callback)──> running
any ────────(addon disabled)──────────> disabled        (attention untouched, tools off)
```

`attention` survives `enabled = false` so a person can see why before turning it back on; tools and
triggers are off either way.

## 2. Settings JSON — `google_workspace`

Stored in `integration.settings`, protected by the kind's declared secret paths (spec 031).

| Key | Field type | Default | Rules |
|---|---|---|---|
| `client_id` | string, required | — | Non-empty; ends in `.apps.googleusercontent.com` is *not* enforced (stub tests use other ids). |
| `client_secret` | **secret**, required | — | Encrypted at path `client_secret`; masked in every response; omitted on save keeps the old one. |
| `account` | string, generated | — | The connected address, filled from the grant's profile; never typed by a person. |
| `gmail` | bool | `true` | Gates the Gmail tools and the `gmail.readonly` + `gmail.compose` scopes. |
| `calendar` | bool | `false` | Gates the calendar tools and `calendar.readonly`. |
| `drive` | bool | `false` | Gates the Drive/Docs/Sheets tools and the three read scopes. |
| `allow_send` | bool | `false` | Recorded for the later version; **no tool reads it in this version** because there is no send tool. |
| `pubsub_pull` | bool, advanced | `false` | The only source of the `pubsub` scope; gates `delivery = pull` |
| `granted_scopes` | string list, generated | — | What Google actually granted, refreshed on every token response; drives `consent_required`. |
| `refresh_token` | **secret**, generated | — | Written only by the callback; never accepted from a request body. |

Validation (`kind.validate`):
- `client_id` and `client_secret` non-empty after trim;
- at least one service switch on, else "turn on at least one service";
- `allow_send` accepted but irrelevant in this version (documented in the field's label).

Redaction/merge: inherited from the listing (`Secret` fields), so nothing Google-specific is written
by hand.

## 3. `oauth_pending` (new table)

One row per started flow; deleted on use or expiry.

| Column | Type | Notes |
|---|---|---|
| `state_hash` | TEXT PK | SHA-256 of the state value; the value itself is never stored. |
| `integration_id` | TEXT NOT NULL | FK to `integration`, cascade delete. |
| `agent_id` | TEXT NOT NULL | Denormalised for the callback's permission check. |
| `person` | TEXT NOT NULL | The user id that started the flow. |
| `redirect_uri` | TEXT NOT NULL | The exact redirect; the token exchange reuses it byte for byte. |
| `code_verifier` | TEXT NOT NULL | Sealed with the engine cipher (same envelope as settings secrets). |
| `created_at` | INTEGER | Stored time, milliseconds. |
| `expires_at` | INTEGER | `created_at + 10 min`. |
| `used_at` | INTEGER NULL | Set when taken; a second take with the same hash finds nothing. |

Invariants:
- `take(state_hash)` is one statement (`UPDATE … SET used_at = ? WHERE state_hash = ? AND used_at IS
  NULL AND expires_at > ?` returning the row) so two callbacks cannot both win;
- a row older than a day is purged by the existing daily trigger purge;
- no token, code or verifier is ever logged from this table.

## 4. Access tokens (in memory only)

```text
TokenCache: integration_id -> { token, expires_at }
```

- filled by an exchange or a refresh, read by `GoogleClient`;
- refreshed when `expires_at - 60s <= now`;
- dropped when attention is set, when the kind is disabled, and on process start (empty);
- never serialised, never logged, `Debug` renders `«redacted»`.

## 5. Trigger settings JSON — `google_workspace_gmail`

| Key | Field type | Default | Rules |
|---|---|---|---|
| `label_ids` | string list | `["INBOX"]` | At least one; ids or names accepted by Gmail. |
| `query` | string | empty | Gmail search syntax; applied with the label; empty means none. |
| `include_body` | bool | `false` | Body vs snippet only. |
| `mark_read` | bool | `false` | **Refused in this version** ("marking read needs a permission this version does not ask for"), so the field exists but cannot be saved on. |
| `delivery` | select `auto|push|pull|poll` | `auto` | `auto` resolves per §6. |
| `pubsub_topic` | string | empty | `projects/P/topics/N`; required for push and pull. |
| `subscription` | string | empty | `projects/P/subscriptions/N`; required for push and pull. |
| `push_audience` | string, advanced | empty | Defaults to `{base_url}/api/v1/hooks/{trigger id}`; validated as an absolute URL when set. |
| `push_service_account` | string, advanced | empty | Required for push; compared exactly with the token's `email`. |
| `poll_interval_secs` | number, advanced | `300` | Floor 60. |

Validation:
- `delivery = push` requires `base_url` set, `pubsub_topic`, `subscription`, `push_service_account`;
- `delivery = pull` requires `pubsub_topic`, `subscription`, and the addon's `pubsub_pull` switch on
  (the scope it needs);
- `delivery = auto` requires nothing (it degrades to poll);
- `mark_read` on → refused with the reason above;
- no secret field: the trigger holds none (the push is authenticated by Google's signature), so
  `prepare`/`replace_secret` are the defaults and the hook's `{secret}` path is never used.

## 6. Delivery resolution (`auto`)

```text
base_url set AND topic AND subscription AND service account -> push
topic AND subscription AND pubsub_pull granted               -> pull
otherwise                                                   -> poll
```

Log line names the resolved mode, the trigger slug and nothing else.

## 7. `trigger_source_state` (new table — replaces `trigger_monitor`)

| Column | Type | Notes |
|---|---|---|
| `trigger_id` | TEXT PK | FK, cascade delete. |
| `state` | TEXT (JSON) | Kind-owned: history cursor, watch expiry, resync marker, dedup edge. |
| `next_run_at` | INTEGER NULL | When the next pass is due. |
| `last_run_at` | INTEGER NULL | When the last pass finished. |
| `failures` | INTEGER | Consecutive failures. |
| `failed_at` | INTEGER NULL | Set when the source gave up until a person intervenes (monitor only). |
| `last_error` | TEXT NULL | Fixed short text, never a URL or a body. |

Migration: `INSERT INTO trigger_source_state (trigger_id, state, next_check_at…) SELECT … FROM
trigger_monitor` with `state = '{}'`; the old table is dropped. `MonitorRecord` becomes `SourceRecord`
with the same fields plus `state`.

### State JSON — `google_workspace_gmail`

```json
{
  "history_id": "9876543210",
  "watch_expires_at": 1734000000000,
  "watch_topic": "projects/p/topics/gmail",
  "resync": "history_expired",
  "last_message_at": 1733900000000
}
```

- `history_id` is the only cursor; it is written after the pass' admissions return;
- `watch_expires_at` is cleared when the watch is stopped or the mode is not push;
- `resync` is consumed by the next payload and then removed;
- unknown keys are dropped on save (a kind owns its state).

### The monitor's state

Unchanged in meaning (`last_check_at`, `next_check_at`, `failures`, `last_error`), now stored in the
shared columns with `state = '{}'`.

## 8. Gmail event payload

```text
{
  "account": "person@example.com",
  "message_id": "18c…",
  "thread_id": "18c…",
  "from": "Supplier <sales@acme.test>",
  "to": "person@example.com",
  "subject": "Invoice 4471",
  "date": "2026-12-12T08:31:00Z",
  "labels": ["INBOX", "UNREAD"],
  "snippet": "Please find the invoice…",
  "body": "…",                       // only with include_body, capped at 8 KiB
  "body_truncated": true,            // only when the cap cut it
  "attachments": [ { "name": "invoice.pdf", "size": 48213 } ],
  "resync": "history_expired"        // only on the first batch after a reset
}
```

Rules:
- no attachment bytes, no raw MIME, no `payload` tree, no headers beyond the four;
- the whole object is serialised once and must fit the hook's existing body limit (checked before
  admission; a message that cannot fit is admitted with `body` dropped and `body_truncated = true`);
- the payload is fenced by the existing `accept` path; the source never fences anything itself.

`delivery_id` for each event is `gmail:<message_id>`.

## 9. Entities and their invariants

| Entity | Invariant |
|---|---|
| Integration | One `google_workspace` per agent (`addon_installed`, already enforced). A refresh token exists **only** at the secret path. `account` is empty until a grant exists. |
| OAuth pending | At most one live row per integration (a new start replaces the old one). Never survives a successful exchange. |
| Access token | Never at rest. Never in a response. Dropped with attention. |
| Trigger | Settings hold no secret; the hook has no path secret. `delivery = push` implies every field it needs is non-empty (validated on save). |
| Source state | One row per trigger; written only by the source that owns the trigger's kind; the cursor moves forward only. |
| Event | One per Gmail message id per trigger (enforced by the delivery table, 24 h memory). |

## 10. What is deliberately absent

- No `message_id → run` table: the delivery table already remembers 24 h, and a Gmail id is never
  reused.
- No stored list of processed ids in the state JSON: it would grow without bound and duplicate the
  delivery table.
- No `google_account` table: one account per agent is held in the addon's settings (D1).
- No access-token column: D6.
