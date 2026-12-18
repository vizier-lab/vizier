# Data Model: Automatic Cleanup

No new tables. Two `state` keys, one `global_config` variant, one config section.

## CleanupSettings (value type, `schema/cleanup.rs`)

| Field | Type | Meaning |
|---|---|---|
| `conversations` | `Option<u16>` days, 1–3650 | Delete whole conversations, and trim stream conversations, quiet longer than this. `None` = off |
| `files` | `Option<u16>` days, 1–3650 | Clear files of conversations quiet longer than this, and sweep orphan uploads. `None` = off |

- Default: both `None`.
- Server: YAML `vizier.cleanup` (see contracts/config.md).
- Desktop: `global_config` row, key `cleanup`, value `GlobalConfigValue::Cleanup(CleanupSettings)`.
- Source: `CleanupSource::{ConfigFile, Stored}` on `RuntimeOptions` (host-chosen, not serialized).

## CleanupSchedule (state key `cleanup.schedule`)

```json
{
  "conversations": { "after_days": 90, "armed_at": "2026-12-18T10:00:00+07:00", "next_due": "2027-03-18T10:00:00+07:00" },
  "files":         { "after_days": 30, "armed_at": "...", "next_due": "..." }
}
```

State transitions per kind, evaluated at startup and every scheduler check:

| Stored | Effective setting | Result |
|---|---|---|
| none | `Some(d)` | arm: `armed_at = now`, `next_due = now + d` |
| `after_days = d` | `Some(d)` | keep |
| `after_days = d` | `Some(e)`, `e ≠ d` | re-arm with `e` from now |
| any | `None` | remove the kind's entry |
| `next_due <= now` | `Some(d)` | run; then `next_due = max(next_due + d, now + d)` if every missed period should run once |

Timestamps are written through `time::stored` (text sorted as text).

## Backlog flag (state key `cleanup.backlog`)

`{ "conversations": bool, "files": bool }`. Set when a run stops at its time budget with candidates left; the next tick continues those kinds without waiting for `next_due`; cleared when a run finds nothing left.

## CleanupRun (state key `cleanup.last_run`, latest only)

| Field | Type |
|---|---|
| `trigger` | `automatic` \| `webui` \| `cli` |
| `started_by` | `Option<String>` username (WebUI only) |
| `started_at`, `finished_at` | timestamp |
| `kinds` | which kinds ran: `conversations`, `files` |
| `conversations_deleted` | count |
| `messages_trimmed` | count |
| `conversations_files_cleared` | count |
| `files_removed` | count (session files + orphans + reply audio) |
| `bytes_freed` | u64 |
| `skipped` | list of `{ reason: turn_active \| learning_pending \| worker_running, count }` |
| `errors` | count, plus the first 10 messages |
| `complete` | bool: false when the time budget stopped it |

## CleanupPreview (computed, not stored)

Same counts as `CleanupRun` minus timing/skips, computed with the current settings by read-only queries: `conversations_to_delete`, `messages_to_trim`, `conversations_files_to_clear`, `files_to_remove`, `bytes_to_free`. Bytes come from `session_file.size` and blob `size`.

## Retention (enum on `VizierChannelId`)

`Whole | Stream | WithParent`, exhaustive `match` beside `reflects()`; mapping in research R4.

## Role permission

`settings:cleanup` appended to `AVAILABLE_PERMISSIONS`; granted to the system role by `migrate_users`; label in `webui/app/lib/permissions.ts` ("Clean up old conversations and files", detail "Deletes everyone's conversations").

## Rows a run removes

- **Whole conversation**: whatever `delete_conversation_fully` removes (session_detail, history and its cascades, session_file + unreferenced blobs, detached scripts, UI pages, workers and their conversations, notifications, client tool calls, questions, scratch files, turns, learning_progress, artifact references, share links), plus `task_run` rows whose run conversation it was.
- **Stream trim**: history rows before the cutoff (and up to `reflected_seq` when learning is on), their reactions, platform links, reply audio (row + wav), and session_file rows tied to them (+ unreferenced blobs).
- **Never**: artifacts, memory, app files, learning_entry/learning_change, usage_event, agent_change.
