# Data Model: Google Workspace Add-on for Gmail (073)

**Date**: 2026-12-03 · **Plan**: [plan.md](./plan.md) · **Research**: [research.md](./research.md) (F8, D5, D8, D9)

Four tables, one trait (`GoogleStorage`), no new encryption path. The OAuth grant is **not** here: it lives
in `integration.settings.refresh_token`, encrypted at the storage boundary by spec 031 with the record-bound
AAD `vizier:secrets:v1 ␟ integration ␟ <integration id> ␟ settings ␟ refresh_token`.

## Entities

### 1. `google_mailbox` — one connection's mailbox state

Keyed by the integration id, so a connection is exactly one integration row and deleting it deletes this.

| Column | Type | Rules |
|---|---|---|
| `integration_id` | TEXT PRIMARY KEY | FK by convention to `integration(id)`; deleted with it (`delete_agent` cascades through the integration) |
| `agent_id` | TEXT NOT NULL | the owning agent, denormalised for per-agent queries |
| `email` | TEXT NOT NULL | the Google address, lower-cased; the mailbox identity |
| `mode` | TEXT NOT NULL | `panel` \| `ingest` |
| `policy` | TEXT NOT NULL | `notify` \| `draft` (FR-032); `notify` for `panel` mode |
| `watch_state` | TEXT NOT NULL | `idle` \| `watching` \| `passive` \| `needs_authorisation` \| `failed` |
| `watch_expires_at` | INTEGER NULL | epoch ms, from the watch response (authoritative) |
| `watch_renewed_at` | INTEGER NULL | epoch ms of the last successful registration |
| `watch_error` | TEXT NULL | last renewal failure, without token material |
| `history_id` | TEXT NOT NULL DEFAULT '0' | the last position read; a string because Gmail's ids are opaque big integers |
| `history_read_at` | INTEGER NULL | epoch ms |
| `history_kind` | TEXT NULL | `incremental` \| `full` (the last sync's kind) |
| `reconcile_at` | INTEGER NULL | epoch ms of the last reconciliation attempt |
| `recovered_count` | INTEGER NOT NULL DEFAULT 0 | messages recovered by the last full sync |
| `last_error` | TEXT NULL | one line, no content |
| `last_error_at` | INTEGER NULL | epoch ms |
| `created_at` / `updated_at` | INTEGER NOT NULL | epoch ms |

Indexes: `UNIQUE(email)` **partial** `WHERE watch_state IN ('watching','passive','needs_authorisation','failed')`
is *not* used — one mailbox may legitimately have several connections (D9); instead
`UNIQUE INDEX idx_google_mailbox_watcher ON google_mailbox(email) WHERE watch_state = 'watching'` enforces
**one active watch per mailbox** at the database level, and `idx_google_mailbox_agent(agent_id)` serves the
per-agent list.

**Grant metadata** (not a table): `integration.settings` holds `refresh_token` (`Secret`), `email`,
`scopes` (array), `mode`, `client_id` is *not* stored (it is deployment config), and `token_updated_at`.

### 2. `google_mail_event` — one Gmail message Vizier has seen

| Column | Type | Rules |
|---|---|---|
| `id` | INTEGER PK AUTOINCREMENT | |
| `connection_id` | TEXT NOT NULL | the integration id |
| `message_id` | TEXT NOT NULL | Gmail's message id |
| `thread_id` | TEXT NOT NULL | the conversation key |
| `rfc_message_id` | TEXT NULL | `Message-ID:` header, for threading a draft |
| `direction` | TEXT NOT NULL | `inbound` \| `outbound` (the linked person's own mail) |
| `from_addr` / `from_name` | TEXT NULL | display name kept as sent |
| `to_addrs` / `cc_addrs` | TEXT NULL | JSON arrays of `{name,address}` |
| `subject` | TEXT NULL | as sent, no re-encoding |
| `sent_at` | INTEGER NULL | epoch ms from the message headers |
| `labels` | TEXT NULL | JSON array of label ids |
| `snippet` | TEXT NULL | Gmail's snippet, ≤ 200 chars |
| `size_bytes` | INTEGER NULL | |
| `attachments` | TEXT NULL | JSON array `{name, mime, size}` — never bytes (FR-030) |
| `status` | TEXT NOT NULL | `recorded` \| `queued` \| `turned` \| `drafted` \| `ignored` \| `failed` |
| `reason` | TEXT NULL | for `ignored`/`failed`: `self_sent`, `excluded_label`, `draft`, `chat`, `no_body`, `draft_failed`, … |
| `draft_id` | TEXT NULL | the Gmail draft this event produced |
| `run_at` | INTEGER NULL | when the turn started |
| `created_at` | INTEGER NOT NULL | epoch ms |

`UNIQUE(connection_id, message_id)` — the second idempotency guard (FR-022). `INDEX(connection_id, thread_id, created_at)`
serves "recent activity for this thread"; `INDEX(connection_id, status, created_at)` serves the queue and the
day count. Bodies are **not** a column: they are fetched on demand and cached in the conversation's history,
which already has retention and deletion.

### 3. `google_draft` — a draft Vizier wrote

| Column | Type | Rules |
|---|---|---|
| `id` | TEXT PRIMARY KEY | opaque (`gd_…`) |
| `connection_id` | TEXT NOT NULL | |
| `thread_id` | TEXT NOT NULL | |
| `gmail_draft_id` | TEXT NOT NULL | Gmail's draft id |
| `gmail_message_id` | TEXT NULL | the draft message id, for a later update |
| `turn_key` | TEXT NOT NULL | the idempotency key of the turn that asked (request id) |
| `subject` | TEXT NULL | what we wrote, for the status card |
| `created_at` / `updated_at` | INTEGER NOT NULL | |

`UNIQUE(connection_id, turn_key)` — a retried turn updates its own draft instead of adding one (FR-034,
D8). `UNIQUE(connection_id, gmail_draft_id)` — never adopt a draft twice. A draft the person created by hand
is never in this table, which is how FR-037 ("never overwrite a draft we did not create") is enforced: an
update is only attempted when the id is ours.

### 4. `google_push_delivery` — one delivered Pub/Sub message

| Column | Type | Rules |
|---|---|---|
| `id` | INTEGER PK AUTOINCREMENT | |
| `subscription` | TEXT NOT NULL | from the envelope |
| `message_id` | TEXT NOT NULL | Pub/Sub's id |
| `publish_time` | TEXT NULL | as sent |
| `email` | TEXT NULL | decoded `emailAddress`, for diagnosis |
| `outcome` | TEXT NOT NULL | `accepted` \| `duplicate` \| `unknown_mailbox` \| `refused` \| `stale` |
| `received_at` | INTEGER NOT NULL | epoch ms |

`UNIQUE(subscription, message_id)` — the first idempotency guard (FR-021), written before any Gmail call.
Retention: purged after 7 days (longer than Pub/Sub's default retention, so no redelivery can outlive its
record). This table holds no message content.

## The connection state machine

```
             connect (consent + watch ok)
  ┌────────┐ ───────────────────────────────▶ ┌──────────┐
  │  idle  │                                  │ watching │
  └────────┘ ◀─────────────────────────────── └──────────┘
      ▲            disconnect / stop                │  ▲
      │                                             │  │ renew ok
      │                              grant invalid  │  └──────────┐
      │                                             ▼             │
      │                                    ┌────────────────────┐ │
      │                                    │ needs_authorisation│ │
      │                                    └────────────────────┘ │
      │                                             │ reconnect    │
      │                                             └──────────────┘
      │        a second connection to the same email:
      │        ┌─────────┐  (no watch; panel + drafts still work)
      └────────│ passive │
               └─────────┘
```

Rules:

- `watching` is only entered after a successful `watch` whose `expiration` was stored.
- The partial unique index makes a second `watching` row for one email impossible; the code decides *which*
  connection watches (oldest `created_at`, D9) inside the same transaction that demotes the loser to
  `passive`.
- `needs_authorisation` is terminal until a person reconnects; the pump makes no further Gmail calls for it
  (FR-027), and one notification is raised per entry into the state.
- `failed` is for transient exhaustion (repeated 5xx/429 beyond the retry budget): the watchdog keeps
  retrying with backoff and the card shows the error.
- `panel` mode never leaves `idle`.

## Invariants (each pinned by a test)

| # | Invariant | Where enforced |
|---|---|---|
| I1 | One `watching` row per `email` | partial unique index + the demotion transaction |
| I2 | `history_id` never decreases | `UPDATE … WHERE CAST(history_id AS INTEGER) < ?` |
| I3 | One event per `(connection, message)` | unique index, `INSERT … ON CONFLICT DO NOTHING` |
| I4 | One delivery processed per `(subscription, message_id)` | unique index, insert before work |
| I5 | One draft per `(connection, turn_key)` | unique index; update path only for our own draft |
| I6 | A `turned`/`drafted` event has a `run_at`, and `drafted` has a `draft_id` | status write is one statement per transition |
| I7 | No secret in any of these tables | schema review + a test that scans the columns |
| I8 | Deleting an integration deletes its mailbox, events, drafts and deliveries | one transaction in `delete_integration` |

## Validation

- `email` is lower-cased and must parse as an address; the address comes from `users.getProfile`, never
  from a form.
- `mode = ingest` requires the restricted scope to be present in `settings.scopes`; saving without it is
  refused with the scope name.
- `policy = draft` requires `mode = ingest`.
- `history_id` is parsed as `u64` from Gmail's decimal string; a non-numeric value is `invalid_history_id`
  and forces a full sync.
- `watch_expires_at` is stored as received (epoch ms); a value in the past is `expired`.

## Retention

- `google_push_delivery`: 7 days, purged by the daily tick.
- `google_mail_event`: kept while its conversation exists; deleting the conversation deletes the events of
  that thread (`ON DELETE` by an explicit statement, since the conversation is not a table of its own).
- `google_draft`: kept for the life of the connection; deleting the connection deletes the rows but not the
  Gmail drafts (a draft is the person's mail).
- `google_mailbox`: deleted with the integration.
