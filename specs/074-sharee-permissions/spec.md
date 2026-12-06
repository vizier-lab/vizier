# Feature Specification: Sharee Permissions and Simpler Roles

**Feature Branch**: `074-sharee-permissions`

**Created**: 2026-12-06

**Status**: Draft

**Input**: User description: "Related to #110, I want to change/simplify how permission works in general. Currently a role has overcomplicated permissions to be assigned. Instead, per-agent permission should move into the per-sharee permission, thus the role permission only has more general system-wide permissions." Refined in discussion: existing shares become Chat on upgrade; the audit trail is out of scope; a role keeps 15 install-wide permissions in three groups (admin, basics, feature limits); the `all_agents:` / `owned_agents:` pairs go away; an owner may do everything on their own agent within their role's feature limits; each share carries its own set of grants, offered as three presets (Chat, Collaborator, Full); write grants are in scope, but only Full turns them on; `platform_chats`, `share_conversations` and `model_override` are Full-only; feature-limit permissions are named under `agents:` (`agents:secrets`, …); `agents:shell_config` is renamed `agents:shell`.

## Context

Today, what a person may do to an agent comes from three places at once:

- **Their role**, which carries 34 agent permissions in pairs: an `all_agents:X` form for every agent and an `owned_agents:X` form for agents they own. The owned form gates what a person may do to an agent they created. An owner whose role lacks `owned_agents:manage_triggers` cannot manage triggers on their own agent, and an admin building a role has to reason about 38 strings.
- **Ownership**, which only counts when the matching `owned_agents:` permission is in the role.
- **Sharing**, which is a flat list of people. Being on the list unlocks every read the agent offers: chatting, its conversations, memory and CORE, skills, tasks, triggers and artifacts. The owner cannot narrow it. An owner who wants a colleague to *talk* to an agent has no way to keep them out of its memory.

This feature gives each question one home:

| Question | Answered by |
|---|---|
| What may this person do in this install? | their **role** |
| What may this person do to their own agent? | **ownership**: everything, within the role's feature limits |
| What may this person do to someone else's agent? | the **share grants** the owner gave them, within the role's feature limits |

The role keeps only install-wide permissions. Per-agent control moves to the share, where the owner decides it for each person.

This changes the sharing UI (the agent's sharing list gains a preset per person), the role editor (fewer, regrouped permissions) and what a sharee sees on a shared agent. Per the constitution, those screens are mocked up and reviewed before any UI code is written.

## Permission Vocabulary

### Role permissions (15)

**Admin**

| Permission | Allows | Replaces |
|---|---|---|
| `users:manage` | add, edit and remove users | same |
| `roles:manage` | create and edit roles | same |
| `settings:providers` | configure model providers | same |
| `agents:view_all` | see every agent read-only, as with the Collaborator preset | `all_agents:view` |
| `agents:manage_all` | act as the owner of every agent | `all_agents:edit` and the other `all_agents:*` management permissions |

**Basics**

| Permission | Allows | Replaces |
|---|---|---|
| `agents:create` | create agents | `all_agents:create` |
| `settings:api_keys` | create one's own API keys | same |
| `settings:password` | change one's own password | same |

**Feature limits.** These cap owners and sharees alike. Without the permission, nobody holding that role can do the action on any agent, including their own.

| Permission | Allows | Replaces |
|---|---|---|
| `agents:secrets` | use an agent's secret store | `*_agents:secret` |
| `agents:integrations` | connect outside accounts to an agent | `*_agents:integrations:manage` |
| `agents:functions` | add custom functions (code) to an agent | `*_agents:manage_functions` |
| `agents:public_webhooks` | open unauthenticated trigger addresses | `*_agents:public_webhooks` |
| `agents:shell` | configure an agent's shell | `agents:shell_config` |
| `agents:model_override` | pick a model for a conversation | `model_override`, `*_agents:model_override` |
| `agents:share_conversations` | share conversation snapshots with other people | `*_agents:share_conversations` |

### Share grants (11)

| Grant | The sharee may | Also needs in the sharee's role |
|---|---|---|
| `chat` | talk to the agent and see their own conversations (always on) | — |
| `history` | read conversations started by the owner and by other sharees, and their topics | — |
| `memory:read` | read memory documents, CORE and skills | — |
| `memory:write` | create, edit and delete memory documents, CORE and skills | — |
| `artifacts:read` | open the agent's artifacts | — |
| `artifacts:manage` | create, edit and delete artifacts | — |
| `tasks:read` | see the agent's scheduled tasks and triggers | — |
| `tasks:manage` | create, edit and delete scheduled tasks and triggers | `agents:public_webhooks` for a public trigger |
| `platform_chats` | see the agent's Discord, Telegram and WhatsApp conversations | — |
| `share_conversations` | share conversation snapshots | `agents:share_conversations` |
| `model_override` | pick a model for a conversation | `agents:model_override` |

**Never shareable**: editing the agent's configuration, deleting it, managing its sharing, its secrets, integrations, custom functions, public webhooks and shell. Only the owner, or someone with `agents:manage_all`, may do these, and only with the matching feature limit in their role.

### Presets

| Grant | Chat | Collaborator | Full |
|---|:-:|:-:|:-:|
| `chat` | ✓ | ✓ | ✓ |
| `history` | | ✓ | ✓ |
| `memory:read` | | ✓ | ✓ |
| `artifacts:read` | | ✓ | ✓ |
| `tasks:read` | | ✓ | ✓ |
| `platform_chats` | | | ✓ |
| `share_conversations` | | | ✓ |
| `model_override` | | | ✓ |
| `memory:write` | | | ✓ |
| `artifacts:manage` | | | ✓ |
| `tasks:manage` | | | ✓ |

Chat and Collaborator are read-only. Only Full writes.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - An owner shares an agent with a chosen level (Priority: P1)

Alice owns a "Research" agent. She shares it with Bob so he can ask it questions, and picks **Chat**. Bob sees the agent in his list and can talk to it. He sees only his own conversations, and memory, CORE, skills, tasks and artifacts are not offered to him. Later Alice moves Bob to **Collaborator**: on his next visit Bob can read the agent's memory and the team's conversations, but still cannot change anything. She shares it with Carol as **Full**, and Carol can also edit memory and manage tasks. Neither of them can edit the agent's configuration, see its secrets or share it further.

**Why this priority**: This is what #110 asks for: owners decide what each sharee may do. Every other story builds on the grants this one introduces.

**Independent Test**: Share an agent with three people, one per preset. For each person, try every agent action (chat, read others' conversations, read and write memory, read and manage artifacts and tasks, view platform chats, edit config, delete, manage sharing, read secrets). Each succeeds exactly when the preset tables above say so, through both the web interface and the API.

**Acceptance Scenarios**:

1. **Given** an agent shared with Bob as Chat, **When** Bob opens it, **Then** he can chat and read his own conversations, and every read or write of conversations he did not start, memory, CORE, skills, artifacts, tasks, triggers and platform chats is refused.
2. **Given** Bob is a Collaborator, **When** he reads memory, CORE, skills, artifacts, tasks, triggers and others' conversations, **Then** each read succeeds; **When** he tries to change any of them, **Then** it is refused.
3. **Given** Carol has Full, **When** she edits memory, manages artifacts or creates a task, **Then** it succeeds; **When** she tries to edit the configuration, delete the agent, change who it is shared with, or open its secrets, integrations, functions or shell, **Then** it is refused.
4. **Given** Alice changes Bob's preset or removes his share, **When** Bob makes his next request, **Then** the new level applies without Bob signing in again.
5. **Given** Alice is sharing an agent, **When** she picks a person, **Then** she picks one of the three presets, each described in one plain sentence, and the sharing list shows each person's current preset.

---

### User Story 2 - Owners can do everything on their own agents (Priority: P1)

Dana's role has the basics and a few feature limits but none of the old `owned_agents:` permissions. She creates an agent and can edit it, delete it, share it, manage its artifacts, tasks and triggers, and see its platform chats, with nothing extra in her role. Her role lacks `agents:public_webhooks`, so she cannot open a public trigger address on any agent, her own included.

**Why this priority**: Removing the owned-agent half of every permission pair is the simplification the user asked for. Without it, sharing alone would not make roles simpler.

**Independent Test**: Give a role only `agents:create`. As a person with that role, create an agent and run every owner action. Everything that is not a feature limit succeeds, and every feature-limit action is refused until that limit is added to the role.

**Acceptance Scenarios**:

1. **Given** a person with `agents:create` and no feature limits, **When** they create an agent, **Then** they can edit, delete and share it and manage its memory, artifacts, tasks and triggers.
2. **Given** the same person, **When** they try to set secrets, connect an integration, add a custom function, open a public webhook, configure the shell, override the model or share a conversation snapshot, **Then** each is refused, with a message naming the missing role permission.
3. **Given** an admin adds `agents:secrets` to that role, **When** the person next opens their agent's secrets, **Then** it succeeds.

---

### User Story 3 - An admin builds a role from a short list (Priority: P2)

An admin opens the role editor to make a "Member" role. Instead of 38 permissions in `all_agents:` / `owned_agents:` pairs, they see 15 in three labelled groups (Admin, Basics, Feature limits), each with a one-line description. They tick `agents:create`, `settings:password`, `settings:api_keys` and `agents:secrets`, and save.

**Why this priority**: Admins feel the simpler model here, but the enforcement in Stories 1 and 2 is what makes it true.

**Independent Test**: Open the role editor. It lists exactly the 15 role permissions in the three groups. Save a role with a chosen subset, reopen it, and the same subset is ticked.

**Acceptance Scenarios**:

1. **Given** the role editor, **When** it opens, **Then** it lists exactly the 15 role permissions grouped as Admin, Basics and Feature limits, each with a description.
2. **Given** a client that saves a role with an old `all_agents:` or `owned_agents:` permission, **When** the request arrives, **Then** it is refused with a message naming the permission that replaces it.
3. **Given** a client that saves a role with `agents:shell_config`, **When** the request arrives, **Then** it is stored as `agents:shell`.

---

### User Story 4 - Existing installs keep working after the upgrade (Priority: P2)

An install upgrades with existing roles, owners and shares. Nobody loses access to an agent they own. Admins keep their reach over every agent. Every existing sharee becomes a Chat sharee, the safest level, and roles are rewritten to the new names.

**Why this priority**: An upgrade that locks people out of their agents or silently widens what sharees can do is a regression. It has to be right, but it comes after the model it migrates to.

**Independent Test**: Start from a database with roles holding old permission pairs, agents with owners and shared lists. Upgrade. Every role holds only new permissions mapped by the rules below, every owner still manages their agents, and every former sharee holds a Chat share.

**Acceptance Scenarios**:

1. **Given** a role with `all_agents:view`, **When** the install upgrades, **Then** the role holds `agents:view_all`.
2. **Given** a role with `all_agents:edit`, **When** the install upgrades, **Then** the role holds `agents:manage_all`. Other `all_agents:` management permissions held without `all_agents:edit` are dropped.
3. **Given** a role with either the `all_agents:` or `owned_agents:` form of a feature limit (secret, integrations, functions, public webhooks, model override, share conversations), or `agents:shell_config` or `model_override`, **When** the install upgrades, **Then** the role holds the matching `agents:` feature limit.
4. **Given** a role with `owned_agents:` permissions that are not feature limits (view, edit, delete, artifacts, triggers, platform chats), **When** the install upgrades, **Then** they are dropped, because owners now have these by ownership.
5. **Given** an agent shared with a list of people, **When** the install upgrades, **Then** each person holds a Chat share. Reads they had before (memory, CORE, skills, others' conversations, tasks, triggers, artifacts) stop until the owner raises them to Collaborator or Full.
6. **Given** the upgrade step fails, **When** the install starts, **Then** startup continues, the failure is logged, and the step is retried on the next start.

---

### User Story 5 - A sharee knows what they may do (Priority: P3)

Bob opens a shared agent and sees that it is shared with him as Collaborator, with a short line saying what that allows. Actions he lacks are not offered, rather than offered and then refused.

**Why this priority**: This improves clarity, but the access rules work without it.

**Independent Test**: As a sharee at each preset, open the agent. The level is shown, and no control for an action outside it appears.

**Acceptance Scenarios**:

1. **Given** a sharee opens a shared agent, **When** the page loads, **Then** it shows their preset name and its one-line description.
2. **Given** a sharee lacks a grant, **When** they look at the agent's screens, **Then** controls for that grant are hidden or disabled.

---

### Edge Cases

- **A grant the sharee's role does not allow.** Carol has Full, but her role lacks `agents:model_override`. She cannot pick a model, and the sharing UI shows the owner that this part of Full does not apply to Carol.
- **A feature limit removed from a role.** An owner whose role loses `agents:secrets` can no longer open their agents' secrets from their next request. The secrets stay stored and the agent keeps using them.
- **An admin who is also a sharee.** A person with `agents:view_all` or `agents:manage_all` who is also a sharee gets whichever allows more.
- **Sharing with oneself or the owner.** Refused.
- **An agent with no owner.** Only someone with `agents:manage_all` (or the system role) may manage it or share it.
- **A user is deleted.** Their shares on other people's agents are removed.
- **Access narrowed during a live session.** A sharee with an open chat whose preset is lowered or removed is refused on their next action. A turn already running finishes.
- **Tasks made by a sharee who is later narrowed.** Scheduled tasks and triggers a Full sharee created stay on the agent, visible to the owner, who may remove them.
- **The agent's own actions.** Grants govern what a person may do directly. They do not restrict the tools the agent uses during a turn. A Chat sharee can still talk to an agent that writes its own memory. Limiting the agent's tools per requester is a separate improvement (#228).
- **Scoped API keys.** A key with a narrower scope list still reaches only those surfaces, on top of the holder's role and share grants.

## Requirements *(mandatory)*

### Functional Requirements

**Roles**

- **FR-001**: Roles MUST offer exactly the 15 role permissions listed under Role permissions, and no `all_agents:` or `owned_agents:` permission.
- **FR-002**: Saving a role with a retired `all_agents:`, `owned_agents:` or bare `model_override` permission MUST be refused with a message naming its replacement.
- **FR-003**: `agents:shell_config` MUST be accepted as an old name for `agents:shell` and stored as `agents:shell`. This alias is compatibility code tracked for removal in #82.
- **FR-004**: The system role MUST keep bypassing every permission and grant.

**Owners and feature limits**

- **FR-005**: An agent's owner MUST be allowed every action on that agent, including the never-shareable ones, except where a feature limit applies.
- **FR-006**: A feature-limit action MUST be allowed only when the actor's role holds that feature limit, whether the actor is the owner, a sharee or an `agents:manage_all` holder.
- **FR-007**: `agents:view_all` MUST give read access to every agent equal to the Collaborator preset. `agents:manage_all` MUST give owner-level access to every agent, within the actor's feature limits.

**Shares**

- **FR-008**: Each share MUST record the person it is for and the set of grants they hold on that agent.
- **FR-009**: `chat` MUST be part of every share.
- **FR-010**: Each grant MUST allow exactly the actions listed for it under Share grants, and nothing more.
- **FR-011**: A grant that names a role permission in "Also needs" MUST have no effect when the sharee's role lacks that permission.
- **FR-012**: The never-shareable actions MUST be refused to sharees whatever their grants.
- **FR-013**: The sharing UI MUST offer the three presets (Chat, Collaborator, Full), each with a one-line description, and MUST show each sharee's current preset.
- **FR-014**: Only the owner or an `agents:manage_all` holder MUST be able to add, change or remove a share.
- **FR-015**: Sharing with the owner or with oneself MUST be refused. Deleting a user MUST remove their shares.
- **FR-016**: A change to a share or to a role MUST apply from the affected person's next request, without signing in again.

**Enforcement**

- **FR-017**: Every check of what a person may do on an agent MUST go through one decision point in the engine, used by the API, the WebSocket and the desktop app alike. Web handlers MUST NOT decide access themselves.
- **FR-018**: A refusal MUST say which grant or role permission is missing.
- **FR-019**: A sharee's view of an agent MUST show their preset and MUST NOT offer controls for grants they lack.

**Upgrade**

- **FR-020**: On upgrade, stored roles MUST be rewritten by the rules in User Story 4, scenarios 1–4.
- **FR-021**: On upgrade, every person in an agent's existing shared list MUST receive a Chat share.
- **FR-022**: The upgrade step MUST NOT block startup. On failure it logs and retries on the next start, and it is tracked for removal in #82.


### Key Entities

- **Role**: a named set of role permissions held by users. It now holds only install-wide permissions and feature limits.
- **Share**: one person's access to one agent: the agent, the person, and the set of grants they hold. It replaces the agent's flat shared list.
- **Grant**: one item from the share-grant vocabulary.
- **Preset**: a named set of grants (Chat, Collaborator, Full). The UI offers presets, and a share stores the grants themselves.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For every grant and every never-shareable action, a sharee is allowed or refused exactly as the tables say, through both the web interface and the API. Zero mismatches across the full grant × preset × surface matrix.
- **SC-002**: An admin building a role chooses from 15 permissions instead of 38.
- **SC-003**: An owner can share an agent with a person at a chosen level in under 30 seconds, from the agent's page.
- **SC-004**: After upgrade, 100% of agents remain manageable by their owner and by every holder of a former `all_agents:edit`, and no former sharee holds more access than they had before the upgrade.
- **SC-005**: A sharee can tell their level and what it allows from the agent's page, without asking the owner.

## Assumptions

- The UI offers presets only. Grants are stored one by one so a later per-grant editor needs no data change, but that editor is out of scope.
- Sharing stays per person. Sharing with a role or group is out of scope.
- An audit trail of who granted or revoked a share is out of scope for this version; it can be its own issue.
- Existing shares narrow to Chat at upgrade on purpose: today's sharing exposes every read, and owners widen access deliberately afterwards.
- Sharees cannot re-share. Only the owner and `agents:manage_all` holders manage sharing.
- Skills fall under the memory grants, and conversation topics under `history`.
- Apps are a person's own and are not covered by agent sharing.
- Conversation snapshot links (`agents:share_conversations`) keep their current behaviour, including the secret check before a snapshot is shared.
- Scoped API keys keep narrowing what a key can reach, on top of role and share grants.
- What the agent's own tools may do during a turn, per requester, is out of scope (#228).
- The share dialog, the role editor and the sharee's view are mocked up and reviewed before UI code, starting from the current sharing list and role editor in both themes.
