# Research: Install-wide Integrations

Decisions for [plan.md](plan.md). Paths are under `crates/vizier-core/src/` unless they say otherwise.

## R1. A switch belongs to a kind, and a stored row means "off"

**Decision**: table `integration_kind_off`, one row per kind that is turned off (`kind` is the key). No row means on. The MCP switch is the row for the existing kind `mcp`, which is what agents' own servers are.

**Rationale**: channels, addons and own MCP servers are already kinds in one registry (`IntegrationKinds`), so one rule covers all three and nothing branches on a kind id. A new kind, a host's kind (the desktop browser) and an upgraded install are on without a migration or a seed (FR-007). A row for a kind this build lacks has no effect.

**Alternatives**: a JSON document in `global_config` (read-modify-write races between two administrators, no per-switch record of who and when); a family-level switch for MCP (a second mechanism for the same thing); writing `enabled = false` on every agent's row (destroys the agent's own choice, FR-010).

## R2. Global servers get their own tables, and become an `Integration` only in memory

**Decision**: `global_mcp_server` and `global_mcp_connection`. When an agent's tools are built, a connected server that is on becomes an `Integration` value of kind `mcp` (the server's id, name and settings) and goes through the existing `McpKind::contribute`.

**Rationale**: an `integration` row belongs to one agent. One linked to several is *legacy* (016): only all-agents managers may change it, and deleting an agent deletes rows only it uses. A shared server stored there would inherit all of that and show up in every `list_integrations` caller. In memory it needs none of it, and gets validation, masking, the per-agent connection (FR-020), tool naming and contribution reuse unchanged.

**Alternatives**: a `scope` column on `integration` (every reader must remember to filter; reopens what 017 closed); copying the server onto each agent (the keys are copied again, and changing one means changing all).

## R3. One function says what an agent may use

**Decision**: `integrations/effective.rs::in_use(deps, agent_id) -> Result<InUse>`. It reads the agent's own integrations, the switches and the connected servers, and returns the integrations that count, the ones turned off for the install, and the revision read (R4). Every place that asks "does this agent have X" moves to it:

| Caller today | Why it must change |
|---|---|
| `agents/agent/mod.rs` `build_integrations`, `refresh_integrations`, `integration_status` | the agent's tools and status |
| `metavizier/mod.rs::acting` | re-checks that its addon is on at every call |
| `service/triggers.rs::addon_present` | a trigger kind an addon contributes; `triggers/mod.rs::accept` asks too, so an existing trigger takes no event while its addon is off and works again after |
| `apps/requirements.rs::facts` | an app's needs (servers include global ones) |
| `usage/mod.rs` place names | would contact a platform with the bot of a channel that is off |
| `channels/connections.rs::reconcile` | install-wide, so it filters `list_integrations` by the switches directly |

`list_agent_integrations` stays for callers that show or manage what is stored (the agent's pages, self-management, agent deletion). Its doc comment says which of the two to use.

**Rationale**: the switch holds only if every reader agrees. Filtering in `IntegrationTools::build` alone would miss five callers.

**Alternatives**: filtering inside `list_agent_integrations` (the pages must still show what is turned off, and deleting an agent must still find it).

## R4. A revision makes "from the next turn" a guarantee

**Decision**: each write to a switch or a global server adds a row to `install_integration_event` with a growing `seq`, in the same transaction and under one `lock_key`, so `seq` grows in commit order on PostgreSQL too. The newest `seq` is the **revision**.

- **Turns**: `VizierAgent::current_tools()` replaces `self.tools.load_full()` wherever work starts: `chat_turn`, `prompt`, `dream_turn`, side chats, monitor checks and app functions. It reads the revision and, if the tools were built from an older one, refreshes them first.
- **Channels**: `ChannelConnections::watch` also reads the revision every 5 seconds and reconciles when it changed.
- `IntegrationChanged` is still published, with the affected agents and an empty `integration_id` (as grants do), so changes normally apply at once.

**Rationale**: today a change reaches an agent through an event and a background refresh. A turn that starts in between keeps the old tools, and on a cluster the bus is at-most-once, so an event can be lost. That is fine for a convenience and not for a rule an administrator relies on (SC-002, and the 10 seconds of FR-011). The cost is one indexed read per turn and one every 5 seconds per node that runs channels.

**When the revision cannot be read**: a turn runs without integration tools, keeping the built layer for the next one; built-in tools still work. Running bots are left alone and none is started, as `reconcile` already does on a storage error.

**Alternatives**: relying on the event alone (the two gaps above); checking on every tool call (more reads, and it would cut a running turn short, which the spec rules out); a counter row (the event table already gives one).

## R5. Writes have two homes, with one check between them

**Decision**:

- `integrations/install.rs` is the only writer of switches and global servers. It takes an `Actor::Person` with `settings:integrations`; `OnBehalf` and `Agent` are always refused (FR-019). It validates through `McpKind`, saves, and publishes.
- `integrations/service.rs` stays the only writer of an agent's integrations, and gains `set_connection` (an agent and a global server). Its `check_kind` also refuses `KindChange::Extend` while the kind is off, for every actor. `Reduce` stays allowed (FR-012).

A refusal is `409 turned_off`: "Shell is turned off for this install".

**Rationale**: `check_kind` is already the one place every create and update passes through, for the forms, self-management, Metavizier, REST and gRPC. The upgrade seeds (`seed_default`) skip it on purpose: they store rows, which the switch keeps unused anyway.

**A race that is harmless**: an integration added at the very moment its kind is turned off may be stored. It is still not used, because use is decided by R3.

## R6. Names are checked in the storage transaction

**Decision**: `check_mcp_name` also looks at the agent's connected servers, so creating or renaming an own server, connecting, and renaming a global server all refuse a second server of the same name (FR-022), whether or not either one is on. Connecting answers `name_in_use_on_agent`. Renaming a global server answers the new `name_in_use_on_agents` with the number of agents. Global names are unique by index (`name_in_use`).

**Rationale**: it is where 017 put the same rule. Counting servers that are off avoids a clash that would appear only when one is turned back on.

## R7. Agents never see a global server's connection errors as they are

**Decision**: `McpServer` gets a constructor for shared servers, which keeps one of a few fixed reasons: needs authentication, cannot be reached, did not answer in time, closed the connection, could not be started. The fixed reason is what `status()`, a failed call and the warning log use. The original text is kept nowhere, the log included (SC-006: an agent with a shell may be able to read the log).

**Rationale**: `last_error` is shown on the agent's page, returned to the model by a failed tool call, and returned by the agent tools. A transport error can contain the URL, and some servers take their key in the URL (FR-024, SC-006). Cleaning text by pattern would miss cases. What the server itself answers to a tool call is passed on unchanged: it is the server's reply, not ours.

**Known limit, for the docs**: an agent with a shell on the same machine may see the command line of a local server in the process list. A global server that must stay private from such agents should be remote.

## R8. Secrets use the existing protection

**Decision**: `protect_integration_settings` and its decrypt counterpart take the table name, so a global server's `env.*` and `headers.*` are encrypted with `global_mcp_server` in the bound data. Masking and "unchanged" values use `redact` and `merge_secrets` of the kind.

The pass that encrypts older plaintext rows when a key is first configured (`encryption/migrate.rs`) also covers `global_mcp_server`.

**Rationale**: same paths, same cipher, no second implementation. The address is stored readable, as for an agent's own server, and is shown only to people with the permission.

## R9. Who sees what

**Decision**:

- `settings:integrations` joins `AVAILABLE_PERMISSIONS`. `migrate_users` already gives the built-in administrator role every permission it lacks and changes no other role (FR-002). No startup migration is needed.
- The Settings pages list the agents that use something by name, because that is what the count opens. Each entry says whether this person can open that agent. One they cannot open is shown without a link, and nothing else about it is returned.
- On an agent's page, someone who manages its integrations sees every global server that is on or connected. Someone who can only view the agent sees the connected ones.

**Consequence to know**: the permission shows the names of all agents that have an integration. It is an administrator's permission, and the Roles page says so.

## R10. What "in use" counts

**Decision**: agents that have it and have it on. For own MCP servers, agents with at least one that is on. For a global server, connected agents. The same number is used in the row, the filter, the list and the question before turning off.

**Rationale**: the number answers "who is affected if I turn this off". An agent whose owner already turned it off is not.

## R11. Status, records and notifications

- `IntegrationStatus` gains `turned_off`, which wins over the agent's own `disabled`, so every client can tell the two apart (FR-030).
- `EventAction` gains `connected` and `disconnected`, written to the agent's `integration_event` (FR-033). Deleting a server writes `disconnected` for each connected agent. An older node skips actions it does not know.
- Connecting and disconnecting notify as other changes to an agent's integrations do. Install-wide changes notify nobody, as the spec assumes.

## R12. What agents can do with global servers

**Decision**: `list_integrations` and `metavizier_list_integrations` also return `global_servers`. Two new tools change the connection: `connect_global_server` for an agent with the `mcp` grant, and `metavizier_connect_global_server`. Both take the server's name and `connected`. Kinds that are off are left out of `list_integration_kinds` and `metavizier_list_options`.

**Rationale**: connecting is not creating, and overloading `create_integration` would need a second meaning for its arguments. Neither tool is offered to dreams.

## R13. API shape

**Decision**: new routes under `/install-integrations`, and `/agents/{id}/global-servers` for the agent's side. The gRPC API is generated from the OpenAPI document (`UPDATE_PROTO=1`), and each rpc calls the same service function. `KindView` gains `turned_off`, so pickers and the new-agent page leave it out (FR-030).

**Rationale**: `/integrations/{id}` already means one agent's integration, so a fixed word below it would clash with an id.

## R14. UI parts

**Decision**: built in `design/` first, from the reviewed mockup:

| Part | Change |
|---|---|
| `SettingsNav` | an Integrations group, shown with its own flag |
| `InstallSwitchRow` (new) | logo or letter, name, description, usage, switch; built on `ListItem` |
| `UsagePopover` (new) | the count button and its list of agents; closes as every popover must |
| `ServerRow` | a "Turned off" status, a disconnect action, and no address for a global server |
| `Status` | `turned-off` state |

`ServerForm` moves out of `routes/integrations-mcp.tsx` into `screens/integrations/` and both pages use it.

Two faults found on the way are already fixed on this branch, because this feature touches the same lines: `SettingsSidebar` asked for retired permission names, so "My shares" never showed on a wide screen; and the agent's `ServerForm` left out `headers` when saving a remote server, so headers typed there were dropped.

**Alternatives**: one generic table for all three pages (the MCP page has another row and a side panel; the other two share the new row already).
