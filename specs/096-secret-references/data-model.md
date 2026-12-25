# Data Model: Secret References and Global Secrets

## Stored

### `global_secret` (new)

| Column | Type | Rule |
|---|---|---|
| `name` | TEXT, primary key | the agent secret name rule: 1–128 of letters, digits, `-`, `_`, `.` |
| `value` | TEXT | 8–65,536 bytes, encrypted like `agent_secret.value`, bound to `global_secret` and its name |
| `created_at`, `updated_at` | TEXT | written through `time::stored`; `created_at` survives a replacement |
| `updated_by` | TEXT | a user id |

SQLite: the idempotent schema. PostgreSQL: `0034_global_secret.sql` (take the next free number when merging). Converting plain values to encrypted ones covers the new table.

### `install_integration_event` (existing)

New `subject` value `secret`; `subject_id` and `subject_name` are the name. Actions: `created`, `edited` (replaced), `deleted`. Written in the transaction of the change. Never a value.

### Unchanged

`integration.settings` and `global_mcp_server.settings` hold references as text, encrypted as part of their secret fields. `agent_secret` and `agent_secret_event` keep their shape. No data migration.

## In memory

### `SecretRef { scope: Agent | Global, name }`

Parsed from a string: zero or more per value.

| Connection | Allowed scope |
|---|---|
| owned by one agent | `Agent` |
| global MCP server | `Global` |
| linked to several agents (legacy) | none |

### `Integration` (existing), new field

`secret_values`: the values filled in, skipped by serialization, empty for anything read for showing or saving.

### `InUse` (existing), new fields

- `unusable: HashMap<id, reason>`: connections with a missing or unfit secret.
- `secrets_seen: Option<i64>`: the agent's secret event count, read before the values; `None` when nothing refers to a secret.

## A connection's state

```text
enabled, kind on for the install
  ├─ every reference resolves, settings valid ──► used as today
  ├─ a secret is missing or unfit ─────────────► failed, names the secret; not started
  │      └─ secret added or replaced ──────────► used, without an edit
  └─ secrets can't be read ────────────────────► running readers stay, none starts; tried again
```

## Permission

`settings:secrets`, "Global secrets", in the role page's group for running the install. The startup step that gives the system role every permission adds it there and to no other role.
