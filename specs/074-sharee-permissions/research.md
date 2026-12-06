# Research: Sharee Permissions and Simpler Roles

Findings from reading the current code, and the decisions that follow. Every open point in the plan's Technical Context is resolved here.

## R1. Where the decision lives

**Today**: agent access is decided in several places:
- `access.rs` holds `can_view_agent`, `can_edit_agent`, `can_show_platform_chats`, `require` and `Caller::{views, owns, manages}`.
- Six per-domain `access.rs` modules (`artifacts`, `custom_tools`, `integrations`, `secrets`, `triggers`, plus `service/shares.rs`) each define an `ALL`/`OWNED` constant pair and call `manages(agent, all, owned)`.
- `service/agents.rs` checks `all_agents:delete` / `owned_agents:delete` inline.
- `service/setup_state.rs` checks `all_agents:view` inline.
- `vizier-http/src/topic.rs:878` checks `model_override` directly in the HTTP crate.
- The WebUI mirrors each rule in `webui/app/lib/access.ts`.

**Decision**: one function in core, `access::may(caller, agent, AgentAction) -> Result<(), Denied>`:
- `AgentAction` is a closed enum of everything a person can do to an agent.
- Three small tables on `AgentAction` say, for each action, the grant it needs (`Option<ShareGrant>`, `None` = never shareable), the feature limit it needs (`Option<RolePermission>`) and whether it counts as a read for `agents:view_all`.
- `can_view_agent` becomes `may(.., Chat)`. `can_edit_agent` becomes `may(.., EditConfig)`. `manages(all, owned)` and every `ALL`/`OWNED` constant are deleted.
- The `model_override` check in `topic.rs` moves behind a core call, because authorization lives in core.

The order of the decision:
1. The system role is allowed everything.
2. If the action has a feature limit the role lacks, it is refused (`Denied::RoleLacks(limit)`). This applies to owners, admins and sharees alike.
3. The owner, or anyone with `agents:manage_all`, is allowed.
4. With `agents:view_all`, a Collaborator-level read is allowed.
5. A sharee whose share holds the action's grant is allowed.
6. Otherwise the action is refused. A sharee missing a grant gets `Denied::ShareLacks(grant)`. Anyone else gets `Denied::NotVisible`, which keeps today's "not found / access denied" answers unchanged.

Steps 3 to 5 are alternatives, so an admin who is also a sharee gets whichever allows more (spec edge case).

**Rationale**: FR-017 asks for one decision point. The `match` over `AgentAction` is an authorization table over a closed set of actions, not dispatch over pluggable kinds, so Principle II does not apply. It also replaces scattered string pairs, which is the duplication that principle targets.

**Alternatives rejected**:
- Keep `manages` and add a grant argument: this keeps two strings per call site and the per-domain constants.
- A permission trait per domain: one implementation each and no second use (Principle I).

## R2. Where shares are stored

**Today**: `AgentConfig.shared_to: Vec<String>` is serialized inside the agent row on both SQLite and PostgreSQL. It is read on every access check, because the check loads the config anyway.

**Decision**: `shared_to` keeps its name and becomes `Vec<Share>`, where `Share { user_id, grants: BTreeSet<ShareGrant> }`. A lenient deserializer accepts the old bare-string form and reads it as a Chat share. The first save rewrites the agent in the new form, so no data migration is needed and the narrowing to Chat applies from the first start (FR-021). The deserializer is compatibility code and gets a #82 checklist entry.

**Rationale**: there are no schema files to change in either dialect, the config is already loaded at every check, and ownership already lives here. A separate `agent_shares` table would need ordered PostgreSQL migrations, a SQLite equivalent, and a join on every check.

**Alternative rejected**: a new table. Its one advantage is querying "agents shared with me" in SQL, but listing already filters the loaded configs in memory.

## R3. Role permission migration and old names

**Decision**: a temporary startup migration `migrate_role_permissions_v1` in `dependencies.rs`, marked done with a key like `WORKSPACES_DROPPED`. It logs and retries on failure and never blocks startup (FR-022). It rewrites every stored role, including the system role, by these rules:

| Old | New |
|---|---|
| `all_agents:view` | `agents:view_all` |
| `all_agents:edit` | `agents:manage_all` |
| `all_agents:create` | `agents:create` |
| `{all,owned}_agents:secret` | `agents:secrets` |
| `{all,owned}_agents:integrations:manage` | `agents:integrations` |
| `{all,owned}_agents:manage_functions` | `agents:functions` |
| `{all,owned}_agents:public_webhooks` | `agents:public_webhooks` |
| `model_override`, `{all,owned}_agents:model_override` | `agents:model_override` |
| `{all,owned}_agents:share_conversations` | `agents:share_conversations` |
| `agents:shell_config` | `agents:shell` |
| any other `all_agents:*` / `owned_agents:*` | dropped |
| `users:manage`, `roles:manage`, `settings:*` | kept |

The result is de-duplicated and kept in catalogue order.

A role save goes through `check_permissions` in `service/roles.rs`. The table above becomes a `RETIRED_PERMISSIONS` list of `(old, replacement)` pairs:
- An old name with a replacement is refused with "`X` is replaced by `Y`" (FR-002).
- An old name with no replacement is refused with "`X` is now part of owning an agent" or "… of sharing".
- The one exception is `agents:shell_config`, which is accepted and stored as `agents:shell` (FR-003, #82).

The current `model_override` aliases test in `roles.rs` is rewritten to match.

**Rationale**: roles are few and small, so a one-pass rewrite is cheap. Refusing old names with their replacement lets a script that still sends them be fixed in one step.

## R4. How the WebUI learns what the person may do

**Today**: `webui/app/lib/access.ts` re-derives every rule from the role's permission strings and `owner_id`, duplicating core.

**Decision**: agent summary and detail responses gain `access: { level, actions }`, computed in core from `may` for the caller:
- `level` is one of `owner`, `admin`, `viewer` (`agents:view_all` only), `chat`, `collaborator`, `full` or `custom`.
- `actions` lists every `AgentAction` the caller may take.

The WebUI's `canX(agent)` helpers read `agent.access.actions`, and the hand-mirrored rules are deleted. A sharee's level is the preset whose grants equal their share's, or `custom` (FR-019, US5).

**Rationale**: one source of truth, so the UI cannot drift from the server. It also makes FR-019 ("don't offer what they lack") straightforward.

## R5. What `agents:view_all` reads

**Decision**: the reads of Collaborator: `chat`, `memory:read`, `artifacts:read` and `tasks:read`, plus seeing the agent's configuration as owners do, without secrets. It is not `platform_chats`, which stays owner, `manage_all` or a Full share.

**Rationale**: FR-007. Read-only oversight matches the old `all_agents:view`, which never covered platform chats.

## R6. Conversations

**Finding**: WebUI conversations are already private to the person who had them, owners included (`service/conversations.rs` `kind_of` filters on `http__{username}__`). Platform chats are gated per platform, and consultations by `can_edit_agent`.

**Decision**: the spec's `history` grant is dropped (confirmed with the user). Conversation listing changes only in its gates:
- Platform chats: the three per-platform checks become `may(.., PlatformChats)`.
- Consultations: `may(.., EditConfig)`, the same people as before.
- WebUI conversations: unchanged.

## R7. Refusal messages

**Decision**: `Denied` maps to `ServiceError::Forbidden` with a message naming what is missing, e.g. "Your role doesn't include agents:secrets" or "Your share doesn't include memory:write" (FR-018). `NotVisible` keeps today's wording, so a refusal never says whether an agent exists.

## R8. Removing a user's shares

**Today**: `service/users.rs` delete leaves the user id in `shared_to`.

**Decision**: deleting a user removes their share from every agent. Reads also ignore a share whose user no longer exists, so a failed cleanup cannot grant anything (FR-015).

## R9. Tests that pin behaviour

- **Conformance**: `crates/vizier-http/tests/conformance/` sends every route through the network router and the dispatcher as three fixture users, and compares against recorded baselines. The fixture roles are rewritten to the new names, a Chat sharee and a Full sharee fixture are added, and the baselines are re-recorded with `CONFORMANCE_RECORD=1`. Each baseline diff is reviewed as an intended change.
- **Access matrix**: a unit test in `access.rs` checks every `AgentAction` × {system, owner, manage_all, view_all, Chat, Collaborator, Full, stranger} × {feature limit held, missing} against a literal table. This is SC-001.
- **Upgrade**: a migration test seeds old roles and a bare-string `shared_to`, then checks the rewrite rules and the Chat reading.
- **E2E**: `quickstart.md` drives the dummyplug flow for an owner and two sharees (constitution e2e gate).

## R10. The UI

**Decision**: the screens that change are mocked up and reviewed before any UI code:
- the sharing tab: `ShareList` already shows a permission label per person and gains a preset picker;
- the Roles page: 15 permissions in three groups instead of `PERMISSION_GROUPS`' nine;
- the sharee's view of an agent: a level badge and hidden controls.

`design/` changes first: `ShareList` gains a per-person preset menu, built with a story and checked in both themes. `PermissionRow` is reused as is.
