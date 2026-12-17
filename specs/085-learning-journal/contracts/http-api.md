# Contract: HTTP API

All paths are under `/api/v1/agents/{agent_id}`. Reading the journal needs what reading dreams needs today: permission to edit the agent (`AgentAction::EditConfig`). The rules live in `vizier_core::service::learning`.

## New

### `GET /learning?before=<time>&limit=<n>`

Reflections and dreams, newest first. `limit` is 1 to 50, default 20.

```json
{
  "items": [
    {
      "type": "reflection",
      "id": "0f3c…",
      "at": "2026-12-17T14:05:00+07:00",
      "chat": { "title": "Release prep", "channel": "http", "href": "/atlas/chat/…" },
      "learned": ["Releases are tagged from develop after the changelog is generated."],
      "noticed": ["Ran the changelog steps again."],
      "changes": [
        { "kind": "memory", "action": "updated", "bundle": "vizier", "name": "releasing", "seq": 4, "exists": true }
      ],
      "reviewed": { "cycle_id": "c81…", "at": "2026-12-18T03:00:12+07:00" },
      "cost_usd": 0.004
    },
    {
      "type": "dream",
      "cycle_id": "c81…",
      "started_at": "2026-12-18T03:00:00+07:00",
      "state": "complete",
      "reviewed_entries": 4,
      "duration_ms": 120000,
      "report": "Two memories about running tests said almost the same thing…",
      "changes": [],
      "cost_usd": 0.02
    }
  ],
  "next": "2026-12-16T09:12:00+07:00"
}
```

- `chat` is `null` when the reader may not open it or it was deleted. The two cases look the same.
- `reviewed` is `null` until a dream reviewed the entry.
- A `dream` item has `cycle_id`, `started_at`, `ended_at`, `state`, `sessions_read`, `reviewed_entries`, `duration_ms`, `report` (the dream's closing text, or why it stopped), `changes`, `more`, `model` and `cost_usd`. Its `changes` have the same shape as a reflection's, functions included.
- `changes` holds one line per thing, however often it was written. `exists` is false for one that is gone.
- `next` goes in `before` for the next page, and is `null` at the end.

### `GET /learning/{entry_id}`

One `reflection` item. `404` when it does not exist or belongs to another agent.

No endpoint edits or deletes an entry.

## Changed

| Endpoint | Change |
|---|---|
| `POST /dream/trigger` | `400` "There is nothing new to review" when no entry is unreviewed |
| `GET /dream/status` | `status` is `idle` or `reviewing`. `total_entries` and `reviewed_entries` replace `total_sessions` and `completed_sessions`. `+ unreviewed`, the number of entries waiting. **Breaking** |
| `GET /dream/cycles`, `/dream/nights` | Same shape. Cycles from before the upgrade still appear |
| `GET /dream/journal`, `/dream/journal/{id}` | Unchanged. New entries have the stage `review` |
| Memory and function history | `trigger.type` may be `reflection`. `+ learning_entry_id`, absent when no entry belongs to the version. A memory version also has `dream_cycle_id` when a dream wrote it |
| Agent create, update, patch, get | `+ reflection_enabled`. Left out on create: on. Left out on update or patch: unchanged. Always present on get |
| Usage | `+ reflection` as an activity |

## WebUI routes

| Route | Behavior |
|---|---|
| `/:agentId/learning` | The Learning page. `?entry=<id>` or `?cycle=<id>` scrolls to an item |
| `/:agentId/dream` | Redirects to it and keeps `cycle` (old notifications and bookmarks) |
