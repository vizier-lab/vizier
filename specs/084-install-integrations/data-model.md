# Data Model: Install-wide Integrations

New tables only; no column is added or changed. SQLite creates them in `init_integration_schema`, PostgreSQL in `0024_install_integrations.sql`. They are copied by `vizier storage migrate` like every ordinary table. Times are stored through `time::stored`.

## 1. `integration_kind_off`

A row means the kind is off for the install.

| Column | Type | Notes |
|---|---|---|
| `kind` | text, primary key | an `IntegrationKind::id()`; `mcp` is "agents' own MCP servers" |
| `turned_off_by` | text | user id |
| `turned_off_at` | text | |

Turning on deletes the row. Turning on what is on, or off what is off, changes nothing and records nothing.

## 2. `global_mcp_server`

| Column | Type | Notes |
|---|---|---|
| `id` | text, primary key | uuid |
| `name` | text, unique | the rules of an agent's own server: `^[a-z0-9][a-z0-9_-]{0,47}$` |
| `description` | text | trimmed, may be empty, at most 200 characters |
| `settings` | text | JSON, the shape of kind `mcp`; `env.*` and `headers.*` encrypted, bound to this table and id |
| `enabled` | integer | 1 when created |
| `created_by` | text | user id |
| `created_at`, `updated_at` | text | |

## 3. `global_mcp_connection`

One agent's use of one server.

| Column | Type | Notes |
|---|---|---|
| `server_id` | text | references `global_mcp_server`, cascades |
| `agent_id` | text | indexed |
| `connected_by` | text | a `Requester` as JSON: a person or the agent itself |
| `created_at` | text | |

Primary key `(server_id, agent_id)`. Deleting an agent deletes its rows, in `delete_agent_integrations`.

## 4. `install_integration_event`

The record of install-wide changes, and the source of the revision.

| Column | Type | Notes |
|---|---|---|
| `seq` | integer, primary key, growing | the newest is the **revision** (0 when empty) |
| `subject` | text | `kind` or `server` |
| `subject_id` | text | the kind id, or the server id |
| `subject_name` | text | as it was then |
| `actor` | text | user id |
| `action` | text | `turned_on`, `turned_off`, `created`, `edited`, `deleted` |
| `fields` | text | JSON list of setting names; never values |
| `at` | text | |

Every write to tables 1 and 2 adds its row in the same transaction, after `lock_key("install_integrations")`. Rows are never deleted.

## 5. Changes to existing types

| Type | Change |
|---|---|
| `IntegrationStatus` | `TurnedOff` (`{"state":"turned_off"}`) |
| `EventAction` | `Connected`, `Disconnected` |
| `IntegrationConflict` | `NameInUse` (`name_in_use`), `NameInUseOnAgents { count }` (`name_in_use_on_agents`) |
| integration `ServiceError` | `TurnedOff { name }` (`turned_off`) |
| `AVAILABLE_PERMISSIONS` | `settings:integrations` |

## 6. Types in memory

```rust
/// What one agent may use right now.
pub struct InUse {
    /// Its own integrations that are on and not turned off for the install, then its
    /// connected global servers that are on, each as an `Integration` of kind `mcp`.
    pub integrations: Vec<Integration>,
    /// Its own integrations, and connected servers, that the install turned off.
    pub turned_off: HashSet<String>,
    pub revision: i64,
}
```

## 7. Storage trait `InstallIntegrationStorage`

| Method | Does |
|---|---|
| `install_revision()` | the newest `seq` |
| `list_kinds_off()` | the kinds that are off |
| `set_kind_on(kind, on, by)` | whether anything changed |
| `list_global_servers()`, `get_global_server(id)` | with their connected agents |
| `save_global_server(server, event)` | create or update; checks names; returns the affected agents |
| `delete_global_server(id, by)` | server, connections, `disconnected` events; returns the agents |
| `connected_servers(agent_id)` | the servers an agent is connected to |
| `set_connection(server_id, agent_id, on, draft)` | checks names; records on the agent |
| `list_install_events(before, limit)` | newest first |

## 8. Rules

**What an agent uses**

| Own integration | Kind | Result |
|---|---|---|
| on | on | used |
| on | off | `turned_off` |
| off | on | `disabled` |
| off | off | `turned_off` |

| Connection | Server | Result |
|---|---|---|
| yes | on | used, with its connection state |
| yes | off | `turned_off`, can be disconnected |
| no | on | offered |
| no | off | not shown on the agent's page |

**Writes while a kind is off**: add, turn on, change → `turned_off`. Turn off, remove → allowed.

**Names**: for one agent, own servers and connected global servers together hold each name once, on or off.

**Who may write**

| | Person with `settings:integrations` | Person managing the agent's integrations | Agent with the `mcp` grant, on itself | Agent acting for a person |
|---|---|---|---|---|
| Switches, global servers | yes | no | no | no |
| Connect, disconnect | only with the next column too | yes | yes | as that person could |
