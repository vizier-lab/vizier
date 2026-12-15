# Contract: HTTP API

Every answer uses the existing `APIResponse` envelope, and errors carry `data.error` with the code. The gRPC API is generated from these operations.

## Install-wide (tag `install_integrations`)

All need `settings:integrations`. Without it: `403`, `data.required: ["settings:integrations"]`.

### `GET /install-integrations/kinds` · `list_install_kinds`

Every kind this build offers, by name.

```json
[{
  "id": "shell", "family": "addon", "name": "Shell",
  "description": "Run commands on the machine running Vizier", "icon": "shell",
  "on": true,
  "agents": [{ "agent_id": "atlas", "name": "Atlas", "can_open": true }],
  "turned_off_by": null, "turned_off_at": null
}]
```

- `agents`: those that have it and have it on (research R10), by name.
- The entry with id `mcp` is the switch for agents' own servers.

### `PUT /install-integrations/kinds/{kind}` · `set_install_kind`

Body `{ "on": false }`. Answers the entry above. Setting it to what it already is succeeds and records nothing. `404` for an unknown kind.

### `GET /install-integrations/servers` · `list_global_servers`

```json
[{
  "id": "5b0c…", "name": "github", "description": "Issues, pull requests and code",
  "enabled": true,
  "settings": { "transport": "http", "uri": "https://…", "headers": { "Authorization": "••••a91c" } },
  "agents": [{ "agent_id": "atlas", "name": "Atlas", "can_open": true }]
}]
```

### `POST /install-integrations/servers` · `create_global_server`

Body `{ "name", "description", "settings", "enabled" }`; `enabled` defaults to true. `201` with the server.

### `PUT /install-integrations/servers/{id}` · `update_global_server`

Any of `name`, `description`, `settings`, `enabled`. A secret left out or sent back masked is kept; `null` clears it.

### `DELETE /install-integrations/servers/{id}` · `delete_global_server`

With connected agents and no `?confirm=true`: `409 attached`, with the count. Otherwise `{ "affected_agents": 3 }`.

### `GET /install-integrations/events?before=&limit=` · `list_install_integration_events`

Newest first: `{ "items": [{ "seq", "subject", "subject_name", "action", "fields", "actor_name", "at" }], "next" }`.

## An agent's global servers (tag `agent_integrations`)

### `GET /agents/{agent_id}/global-servers` · `list_agent_global_servers`

For anyone who can view the agent.

```json
{
  "can_manage": true,
  "own_servers_on": true,
  "items": [{
    "id": "5b0c…", "name": "github", "description": "Issues, pull requests and code",
    "connected": true, "status": { "state": "running", "tools": 38 },
    "name_taken": false
  }]
}
```

- Someone who manages the agent's integrations gets every server that is on, and the connected ones that are off. Anyone else gets the connected ones.
- `status` is left out when not connected. A server that is off and connected is `turned_off`.
- `last_error` in a status is one of the fixed reasons (research R7). No address, command, setting or other agent is ever in this answer.
- `name_taken`: the agent has a server of its own by this name, so connecting is refused.

### `PUT /agents/{agent_id}/global-servers/{server_id}` · `set_agent_global_server`

Body `{ "connected": true }`. Needs to manage the agent's integrations. Answers the item. Connecting to a server that is off: `409 turned_off`; a name clash: `409 name_in_use_on_agent`. Disconnecting always succeeds.

## Changes to existing operations

| Operation | Change |
|---|---|
| `GET /integrations/kinds` | each kind gains `turned_off` |
| `GET /agents/{id}/integrations` | `status.state` may be `turned_off` |
| `POST /agents/{id}/integrations`, `PUT /integrations/{id}` | `409 turned_off` while the kind is off, unless it only turns the integration off |
| `GET /agents/{id}/integrations/events` | `action` may be `connected` or `disconnected` |

## Errors

| Code | Status | Message |
|---|---|---|
| `turned_off` | 409 | "Shell is turned off for this install" |
| `name_in_use` | 409 | "there is already a global server named 'github'" |
| `name_in_use_on_agent` | 409 | "the agent already has an MCP server named 'github'" |
| `name_in_use_on_agents` | 409 | "3 connected agents already have a server named 'github'" |
| `invalid` | 422 | the kind's own message |
