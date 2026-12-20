# Contract: `GET /api/v1/search`

Authenticated like every `/api/v1` route (session or API key). All rules below are enforced in `vizier_core::service::search`; the route only parses and shapes.

## Request

| Query parameter | Type | Default | Meaning |
|---|---|---|---|
| `q` | string | required | the words; see `data-model.md` › `SearchQuery` |
| `agent` | string | none | search this agent only; none = every agent the caller can view |
| `kind` | string, repeatable | none | none = grouped across every kind; given = only these kinds, paged |
| `cursor` | string | none | from a previous page of the same `q`, `agent` and `kind` |
| `limit` | integer | 3 grouped, 25 paged | max 50 |

## Responses

### 200

```json
{
  "groups": [
    {
      "kind": "messages",
      "total": 12,
      "results": [
        {
          "kind": "messages",
          "id": "01JF…",
          "title": "Q4 supplier invoices",
          "agent": { "id": "pele", "name": "Pele" },
          "excerpt": "…the two invoices from Hartmann still show the old VAT number…",
          "matches": [[8, 16]],
          "at": "2026-12-20T14:02:11+07:00",
          "target": { "route": "chat", "params": { "agent": "pele", "topic": "q4-supplier-invoices", "at": "01JF…" } }
        }
      ],
      "next": "eyJ…"
    }
  ],
  "indexing": false
}
```

- Grouped: one group per kind that has at least one result, in the order chats, messages, memory, artifacts, skills, functions, schedules, triggers, connections; each with up to `limit` results and its full `total`.
- Paged (`kind` given): one group per kind asked, `limit` results, `next` when there are more.
- A `q` shorter than 2 characters: `{ "groups": [], "indexing": … }`.
- Nothing found: `groups` is empty. The response never says whether something exists that the caller can't open.

### 400

Missing `q`, a malformed `cursor`, an unknown `kind`, `limit` out of range.

### 403

`agent` names an agent the caller cannot view. (Not 404, matching the other agent routes.)

## Rules

- A result is returned only if the caller could open it by hand now:
  - an agent the caller can view (`can_view_agent`);
  - `chats`/`messages`: a conversation the caller's conversation list would show (`may_list`: their own WebUI chats; Discord, Telegram and WhatsApp with `ReadPlatformChats`; their own app chats only where apps are enabled). Consultations are left out, though the list shows them;
  - `memory`, `skills`: `ReadMemory`; `artifacts`: the artifact service's view check; `functions`: `Functions`; `schedules`, `triggers`: `ReadTasks`; `connections`: `Integrations`, from what is effective for the agent.
- `total` and the presence of a group count only such results.
- Secrets, API keys, tool output, script text, file contents, the learning journal and side chats are never searched.
- The query text is never written to logs; spans carry it only under `capture_content()`.
- OpenAPI: documented under tag `search`; `///` docs on the types are user-facing.
