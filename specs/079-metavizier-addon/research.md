# Research: Metavizier Addon

Each entry is a decision, why, and what was rejected. Paths are under `crates/vizier-core/src/` unless they say otherwise.

## R1. How a tool knows who is asking

**Decision**: a new server-only field on `VizierRequest`, `sender: Option<RequestSender { user_id, limited }>`, set only by the code that authenticated the person and cleared from client input on receipt:

| Where | Sets |
|---|---|
| WebSocket (`vizier-http/src/topic.rs`), after `stamp_on_receipt` and again after `answer_turn` | the socket's `Principal` |
| REST chat (`service/agents.rs::chat`) | the `Principal` |
| Live voice (`live_voice/session.rs`) | the session owner's id, and `limited` from the key that opened the call |
| Discord, Telegram (`platform_links::sender::stamp`) | the linked user's id; nothing when unlinked |

`limited` is true for a scoped API key. The field is journaled with the request, so a turn resumed after a restart keeps its sender. It is never part of the prompt.

**Rationale**: the existing `VizierRequest.user` is a label, not an identity. Every unlinked platform person shares one, engine-made requests put names of their own in it, and a username can change. The server now sets it on every web message (commit `9c953314`), but access must hang on a user id.

**Rejected**: reading the user from the session's channel (`HTTP(username, …)`): groups and live voice do not carry it, and it names the conversation's owner, not the sender. Looking a username up at call time: it would accept any request that carries a name, whoever put it there.

## R2. When there is one person asking

**Decision**: `ToolContext` gains `asker: Asker`, a shared handle filled by the turn from its opening request and from every message read mid-turn (`read_steered`). `Asker::person()` returns the user id only when all of these hold, otherwise a typed reason:

- the opening request is `Chat`, `AudioChat` or `QuestionAnswer` (a whitelist, matched exhaustively, like `is_interactive_turn`);
- it has a `sender`, not `limited`, and no `app_origin` (an app page can send by itself, so its messages are not the person's own words);
- every person's message read mid-turn has the same sender.

`Asker::default()` is "nobody". Every other `ToolContext` (dreams, tasks, checkpoints, app calls, tests) uses it, and a detached script's context is reset to it. Subagent and consultation turns have no `sender`, so they are refused without a special case.

**Rationale**: safe by default. A new kind of turn is refused until someone decides otherwise. `ToolContext.interactive` is not enough: it is true for a finished script's delivery turn and for page events.

**Rejected**: hiding the tools through `VizierTool::available`. An unlinked Discord user would then be told the agent cannot do it, not that they must link their account. The tools stay listed and refuse with a reason. They are not in `DREAM_TOOL_NAMES`, so dreams never see them.

## R3. Acting as the person

**Decision**: every call starts with one function, `metavizier::acting(ctx) -> Result<Principal>`:

1. `ctx.asker.person()`;
2. the calling agent still has an enabled `metavizier` integration, read from storage;
3. `Services::resolve(user_id, AuthMethod::OnBehalf { agent_id })`, which reads the role and permissions afresh;
4. the person may still reach the calling agent;
5. `access::require(who, "metavizier")`.

Then it calls the same `service::agents` and `service::integrations` functions the HTTP handlers call, with that `Principal`.

**Rationale**: FR-006, FR-007 and FR-008 in one place. There is no second rule to drift. Step 2 is needed because a turn keeps the tool snapshot it started with.

**Rejected**: checking access in the tools; a permission cached when the turn starts.

## R4. Stopping the capability from spreading

**Decision**: enforced in `integrations/service.rs`, below every caller, not in the tools. `IntegrationKind` gets two default methods:

| Method | Default | Metavizier | Shell |
|---|---|---|---|
| `required_permission()` | `None` | `metavizier` | `agents:shell` |
| `agents_may_install()` | `true` | `false` | `true` |

`Actor` gets a third variant, `OnBehalf { caller, agent_id, session }`, built by `service::integrations` from a `Principal` whose method is `OnBehalf`. Then, for create and for an update that does anything besides turning the integration off:

- `Person` and `OnBehalf` need `required_permission()`;
- `Agent` and `OnBehalf` are refused when `agents_may_install()` is false;
- for `OnBehalf`, deleting or turning off such an integration is refused too, and so is `set_grants`.

**Rationale**: an agent has two ways to reach integrations, its own self-management tools (spec 017) and metavizier. Both go through this module, so one check covers both and any later path. Nothing branches on a kind id.

**Shell is included because metavizier would otherwise be a way around it.** `agents:shell` guards the Shell addon only in the WebUI (`needsPermission` in `integrations-addons.tsx`); the server never checks it. A metavizier agent does not go through that page, so FR-007 fails unless the server checks. The WebUI's hard-coded check is replaced by the kind's `required_permission`.

**Left as it is**: an agent allowed to manage its own addons can still give itself Shell, as today. That is an existing choice outside this feature.

## R5. Changing one setting without touching the rest

**Decision**: `service::agents::patch(s, who, agent_id, AgentPatch)`. It loads the stored config, applies only the fields present, and shares the checks and the save with `update()` through one helper.

**Rationale**: `update()` takes a whole form body, and `into_config` fills anything missing with defaults. It would also reset settings the form does not show (memory limits, retry, chunking). FR-018 forbids both.

**Rejected**: the tool reading the config, rebuilding a form body and calling `update()`.

The save itself already does what the spec needs: `AgentHost` builds before it persists or swaps, refuses while another change is in flight, and resumes interrupted turns.

## R6. Confirming a deletion

**Decision**: two tools over the existing question sets.

1. `metavizier_request_deletion { agent_ids }` checks each agent, then presents a question set **written by Vizier** (one `confirm`, naming every agent with its id), stores what it is for under `metavizier_deletion__{set_id}` in `StateStorage`, and ends the turn.
2. The answer arrives as the person's next message. `metavizier_confirm_deletion { confirmation_id }` deletes only when the stored request exists for this agent and conversation, the set was answered yes, the answer is part of the **current turn**, and its sender is the person who asked. Access is checked again for each agent, and the stored request is removed.

`Asker` records the question sets answered in the turn and by whom. Posting the set is factored out of `AskQuestion::call` into `questions::present`, used by both.

**Rationale**: the wording is the system's, so an agent cannot ask "shall I continue?" and use the yes to delete something. Only sets with a stored request count. Requiring the answer in the current turn gives the answerer's proven id without changing the question tables. It works wherever a person can be identified: WebUI, desktop, Discord and Telegram. WhatsApp has no linked accounts, so metavizier is refused there anyway.

**Rejected**: a `confirm: true` argument (the model would set it); deleting inside `questions::submit` (puts a feature's action in shared code); one tool for both steps (`ends_turn` is fixed per tool).

## R7. The change record

**Decision**: one table, `agent_change`, on both backends, written by the metavizier module for every successful creation, change and deletion of an agent or its integrations. Each row keeps the owner at the time. A row is visible to the owner it names, the person who asked, and holders of `agents:manage_all`. `delete_agent` does not remove rows.

The change and its row run in a spawned task that the tool awaits, so a tool call cut off by its timeout still leaves a record. If the row cannot be written, the change stands, the failure is logged and the result carries a warning.

**Rationale**: `integration_event` cannot say both who asked and which agent acted, only covers integrations, and is deleted with the agent. Keeping the owner on the row answers "former owner", and stops someone who later reuses a deleted agent's id from seeing its history.

**Rejected**: extending `integration_event`; a general audit log for changes made by hand (not asked for).

## R8. Telling the owner

**Decision**: a new notification category, `agent_changed`, addressed to the owner (`audience_user_id`), only when the person asking is not the owner. It follows `app_driver_lost` for being shown although its agent is gone. The usual `integration_event` notification is not sent for an `OnBehalf` actor, so nobody is told twice, and nobody is told about their own request. The `integration_event` row is still written, so the Addons page's Activity stays complete.

## R9. Getting the engine's services into the addon's tools

**Decision**: `AgentToolContext` gains `deps: VizierDependencies`, as `IntegrationKind::reader` already receives.

**Rationale**: `contribute` only gets storage, health and files today. The alternative, composing the tools in the agent layer as self-management does, would branch on the kind's id.

## R10. Where the record is shown

**Decision**: one page, Settings › Agent changes, with an optional `?agent=` filter that notifications link to. Deleted agents have no page of their own, so a per-agent place could not show them. Mockup: [mockups/metavizier.html](mockups/metavizier.html).

**The warning**: the kind's listing gets an optional `warning`; the WebUI asks for confirmation before adding a kind that has one. The text comes from the server, so the API documents it too.

## R11. Feature flag

**Decision**: `addon-metavizier` in `vizier-core`, in `full` (which the binary uses; the engine's own default stays empty), with entries in CI's `changes` job and `build-flavours.md`. It gates the kind and its tools. The permission, the request field, the record table and its route exist in every build, because a flag may not change the shape of the API.

## R12. Choosing models

**Decision**: `metavizier_list_options` reads `service::catalogue::list_providers(connected)` and `list_models`, and the integration kinds with their fields. Creating or changing a model validates the pair against the same lists, so a wrong name is refused before a build.

## Found on the way, fixed separately

Commit `9c953314` on this branch: a WebSocket client could choose the `user` name of its message, and every API key shared one blank username, so two people's keys shared conversations. `stamp_on_receipt` now takes the signed-in person's name, a key carries its owner's, and a key limited to live voice has conversations of its own.
