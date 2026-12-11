# Contract: Metavizier Tools

Category `metavizier` (the addon's id). Script-callable like other addon tools. None is in `DREAM_TOOL_NAMES`.

Every call first establishes who is asking (research R3). Refusals, in the order they are checked:

| Case | Message says |
|---|---|
| nobody asking | this only works when a person asks directly in a conversation |
| sender not linked | the person must link this account to their Vizier user first (`/connect`) |
| limited API key | this API key cannot be used for managing agents |
| several people | more than one person wrote in this turn; ask again alone |
| addon off or removed | metavizier is turned off for this agent |
| no permission | the person's role doesn't include `metavizier` |
| target is the calling agent | an agent cannot manage itself; use its own page |
| target unknown or not visible | no agent `x` (the same text for both) |

After that, refusals are the service layer's own.

## Reading

**`metavizier_list_agents`** `{ query? }` → `{ agents: [{ agent_id, name, description, owner, can_edit, can_delete, can_manage_integrations, is_self }] }`

**`metavizier_get_agent`** `{ agent_id }` → the `AgentPatch` fields with their current values, and `access`. Needs `view_config`. No secret values, no legacy shell block.

**`metavizier_list_options`** `{ what: "providers" | "models" | "integrations", provider? }`
- `providers`: connected chat providers.
- `models`: of `provider` (required), with their ids.
- `integrations`: kinds with fields and `can_add` for this person. Metavizier is left out.

## Agents

**`metavizier_create_agent`** `{ agent_id, name, provider, model, …AgentPatch fields }` → `{ agent_id, warnings }`. Owner: the person. Needs `agents:create`.

**`metavizier_update_agent`** `{ agent_id, changes: AgentPatch }` → `{ agent_id, changed: [names], warnings, note }`. `changes` with nothing that differs changes nothing and does not restart the agent. The note says the agent restarted and that running turns resume.

## Deleting

**`metavizier_request_deletion`** `{ agent_ids: 1..10 }` → `{ status: "pending", confirmation_id }`, and **ends the turn**. Refused as a whole, naming each reason, if any agent may not be deleted. Uses the turn's one question set. Vizier writes the card:

> **Delete 2 agents?**
> Research (`research`), Ledger (`ledger`)
> Their conversations, memory, tasks and files are deleted with them. This cannot be undone.
> [Delete] [Keep]

**`metavizier_confirm_deletion`** `{ confirmation_id }` → `{ deleted: [ids], failed: [{ agent_id, reason }] }`. Refused unless this turn carries the asker's own "Delete" for that card.

## Integrations

**`metavizier_list_integrations`** `{ agent_id }` → `{ integrations: [{ id, kind, family, name, enabled, status, settings (redacted), can_edit }] }`. Pairing codes are never included.

**`metavizier_add_integration`** `{ agent_id, kind, name, settings?, enabled? }` → the integration.

**`metavizier_update_integration`** `{ agent_id, id, name?, settings?, enabled? }` → the integration. `settings` holds only what changes; a masked value sent back is kept.

**`metavizier_remove_integration`** `{ agent_id, id }` → `{ removed: id }`.

For all three writes, a kind with `agents_may_install() == false` is refused: "only a person can add or change Metavizier, from the agent's Addons page". An integration linked to several agents (a legacy row) is refused.

## Self-management tools (spec 017), changed

`create_integration`, `update_integration` and `delete_integration` refuse metavizier the same way, with one exception: an agent may still remove or turn off its own. `list_integration_kinds` leaves it out.
