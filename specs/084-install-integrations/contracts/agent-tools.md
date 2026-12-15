# Contract: agent tools

No tool changes a switch or a global server, for any agent or person.

## `connect_global_server` (category `integrations`)

Offered only to an agent with the `mcp` grant. Not offered to dreams.

| Input | |
|---|---|
| `name` | the global server's name, from `list_integrations` |
| `connected` | `true` to connect, `false` to disconnect |

Returns `{ "name", "connected", "note": "available from your next turn" }`. The grant is read again on every call.

## `metavizier_connect_global_server` (category `metavizier`)

The same for another agent, with `agent_id`. It acts for the person asking, through `acting` and `target`, and writes an `agent_change` row (`integration_added` or `integration_removed`) like the other integration tools.

## Changes to existing tools

| Tool | Change |
|---|---|
| `list_integrations` (families with `mcp`), `metavizier_list_integrations` | also return `global_servers`: name, description, connected, status |
| `list_integrations`, `metavizier_list_integrations` | a status may be `turned_off` |
| `list_integration_kinds`, `metavizier_list_options` | leave out kinds that are off |
| `create_integration`, `update_integration`, `metavizier_add_integration`, `metavizier_update_integration` | refused with "… is turned off for this install"; the two of an agent's own also give "(code: turned_off)" |

`global_servers` never holds an address, command or setting.

## A call to a server that is down

A global server's failed call says `MCP server 'github' is unavailable: ` and one of:

- it needs authentication
- it cannot be reached
- it did not answer in time
- it closed the connection
- it could not be started

An agent's own servers keep their detailed message.

## A tool that is gone

A tool of something turned off is simply not in the agent's tools from its next turn. A saved function or app that calls it gets the existing "no such tool" error.
