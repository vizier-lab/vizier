# Research: Secret References and Global Secrets

## R1. Where a reference becomes a value

**Decision**: In the two places that already decide what may be *used*: `integrations/effective.rs::in_use` (agents' tools, usage name lookups) and `ChannelConnections::allowed` (bot readers). Both call one function, `integrations/resolve.rs::resolve`, and return integrations whose settings hold real values. Everything read for showing, editing or exporting (`list_agent_integrations`, `get_integration`, `list_global_servers`) keeps the reference.

**Rationale**: No kind reads its settings from anywhere else, so `contribute`, `reader` and `conversation_names` work unchanged, and a new kind is covered by being registered. "Used" and "stored" are already separate paths, so a value can't be saved back by accident.

**Alternatives**: resolving inside each kind (every new kind must remember it); in the storage layer (values would reach views and exports); copying the value when saving (rotation would not work).

## R2. The form of a reference

**Decision**: `${secret:NAME}` and `${global:secret:NAME}`, NAME by the existing secret name rule. One pass, never looked up again inside a value. A parser of a few lines in `secrets/reference.rs`. `${secret:` or `${global:secret:` with a bad name is refused when saved; any other `${…}` is plain text.

**Rationale**: Settings stay strings, so validation, encryption, masking and the API keep their shape, and `Bearer ${secret:X}` works. An object such as `{"secret": "X"}` would change every kind and every client.

## R3. A changed secret takes effect

**Decision**: Three signals, from fast to certain.

1. After a write commits, `IntegrationChanged` is published for the agents and families that refer to the name.
2. **Agents**: `current_tools()` already compares the install revision before work starts. A global secret's change is recorded in `install_integration_event`, so it raises that revision with no new code. For an agent's own secrets, an agent whose connections hold references also compares the number of its `agent_secret_event` rows. That log is only appended to and indexed by agent.
3. **Bots**: the watcher already looks every 5 seconds. If its last look saw a reference, it reconciles on each look instead of only when the revision moved.

What was built is reused only if its *resolved* settings are unchanged. The existing fingerprint and the reader comparison both use the settings they are given, so exactly the affected connections are rebuilt.

**Rationale**: An event can be lost on a cluster. 5 seconds plus a reconnect meets the 10 second goal. Agents with no references pay nothing.

**Alternatives**: recording agent secrets in the install log (every agent would recompose whenever any script stores a token); a new counter table (the log is already one).

## R4. Global secrets

**Decision**: One table, `global_secret`, encrypted like agent secrets under its own binding. Changes are rows in `install_integration_event` with a new subject `secret`. The existing event list keeps showing kinds and servers only; global secrets have their own list. Writes go through `integrations/install.rs`, which already refuses every agent, including one acting for a person.

**Rationale**: The record of changes and the cluster-safe signal (R3) come with the existing table. No tool, prompt or agent view reads the new table.

**Alternatives**: `agent_secret` rows with an empty agent id (a missed filter would hand global values to an agent).

## R5. Who may do what

**Decision**: One check, `integrations/references.rs::check`, called by `service::create`/`update` and `install::create_server`/`update_server`, comparing settings before and after:

- a reference outside a secret field, of the wrong scope, or on a connection linked to several agents: refused for everyone;
- no reference before or after, or only turning on or off, or renaming: nothing more to ask;
- the only change is that fields holding a reference lost it, or no reference is left: nothing more to ask;
- anything else: needs `agents:secrets` on that agent, or `settings:secrets` for a global server.

An agent acting for itself passes the last rule for its own secrets. One acting for a person uses that person's permissions.

**Rationale**: Guarding every setting, not a list of "addresses", keeps kinds added later safe without a flag someone must remember. The cost is that someone without the permission can't change, say, safe search on a Brave addon whose key is a reference. The spec's FR-016 was reworded to say this.

**Alternatives**: marking address fields per kind (forgetting one leaks a value).

## R6. One bot token, once

**Decision**: The check stays in the storage transaction but compares resolved tokens. Setting an agent secret runs the same check when a channel of that agent refers to it. Both take the same lock on PostgreSQL. A clash is `409 token_in_use` for people and a refused result for `set_secret`.

**Rationale**: Comparing stored text would both refuse two agents using `${secret:BOT}` for different bots and miss a real duplicate.

## R7. A missing or unusable secret

**Decision**: `resolve` returns such integrations separately with the reason, and they are not started. The status is the existing `failed` with a message naming the secret, computed by the gateway like `turned_off`, so it is right for bots and for agents that aren't running. After resolving, the kind's own `validate` runs again: a line break in a header is caught here, and the message names the field and secret, not the value. The shell's environment is one text of `KEY=value` lines, so a value with a line break is refused there too; it would otherwise add variables.

A failure to *read* secrets is an error, not a missing secret: readers stay as they are and a turn runs without connection tools, as today when storage doesn't answer.

**Rationale**: No new status value, so older clients keep working.

For a global server, agents and their people see a fixed reason without the secret's name. The Settings page gets the names.

## R8. Keeping values out of sight

**Decision**: Resolved values travel with the in-memory `Integration` in a field that is never serialized.

- Every turn, check and app function starts with a redactor that already holds the values of the connections it can use. It already scrubs script reports, tool call records, detached scripts and telemetry.
- `McpServer` and the bot supervisor scrub their own errors with it before they are logged or kept as status.
- `POST /shares` also refuses a snapshot that holds a global secret used by a server the agent is connected to.

**Rationale**: One mechanism for every kind. The limits stay as documented for agent secrets: exact text only, so an encoded copy is not found. A local MCP server's environment is visible to a program running as the same system user, as it is today for typed values.

## R9. Showing references

**Decision**: `IntegrationKind::redact`, a default method no kind overrides, leaves a string with a valid reference as it is and masks the rest as today. `merge_secrets` needs no change: only masked strings mean "keep".

## R10. Export and import

**Decision**: `strip_secrets` keeps strings that hold a reference and nothing typed around it except an authorization scheme (`Bearer `, `Basic `, `Token `); others are removed as today and asked for. A kept reference marks its secret as needed by that connection, even when the person left out secrets. On import a reference is kept only for someone who may manage secrets; otherwise the field is asked for.

**Rationale**: The text around a reference could be a typed secret, and an export must not carry one.

## R11. Surfaces that change with the API

A minor `API_VERSION` bump with `just api-lock`, the regenerated proto with handlers for the new operations, and `GUARDED_OPERATIONS` in `vizier-grpc`. The WebUI finds references with a small parser of its own, tested on the same examples as the Rust one.
