# Quickstart: verify 074 end to end

## Setup

- **Agent**: `Research`, an offline `dummyplug` agent (no keys) owned by **alice**.
- **People**:
  - alice: role `Member` = `agents:create`, `settings:password`, `agents:secrets`;
  - bob, carol and dave: role `Plain` = `settings:password`;
  - erin: role `Overseer` = `agents:view_all`;
  - root: the system role.
- **Driving the steps**: `{…}` is a dummyplug §3 request and its reply the §4 echo (`specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`). `HTTP` rows are REST calls as the named person, through both the network router and the desktop dispatcher.
- **Automated runs**: (T) = `cargo test -p vizier-core access` (the access matrix), `cargo test -p vizier-core --test dummyplug_e2e sharing`, and `cargo test -p vizier-http --test conformance` with re-recorded baselines. (UI) = `just run` with `dev.vizier.yaml` in the built-in browser, or `just app-dev`.

## 1. Upgrade (Story 4)

| Step | Do | Expect |
|---|---|---|
| (T) | seed a workspace with the old roles: `Member` = `all_agents:create`, `owned_agents:edit`, `owned_agents:secret`, `agents:shell_config`, `model_override`; `Admin` = `all_agents:view`, `all_agents:edit`, `all_agents:view_artifacts`; `Narrow` = `all_agents:view_artifacts`. Store `Research` with `"shared_to": ["u_bob"]` as bare strings. Start the runtime. | `Member` = `agents:create`, `agents:secrets`, `agents:shell`, `agents:model_override`. `Admin` = `agents:view_all`, `agents:manage_all`. `Narrow` = `[]`. Marker `migration.role_permissions_v1` set. |
| (T) | `HTTP GET /agents/research/sharing` as alice | `shares = [{user_id: u_bob, preset: "chat", grants: ["chat"]}]` |
| (T) | make the migration step fail once (storage error injected), start | startup completes, an error is logged, the marker is unset; next start → rewritten |
| (T) | restart again | roles unchanged (runs once) |

## 2. Owner does everything, within feature limits (Story 2)

| Step | Do | Expect |
|---|---|---|
| (T) | as alice: edit Research's config, write a memory document, create a task, promote an artifact, read Discord conversations, delete a test agent she owns | all succeed |
| (T) | as alice: `HTTP PUT` a public trigger | `403 Your role doesn't include agents:public_webhooks` |
| (T) | as alice: open Research's secrets | succeeds (`agents:secrets`) |
| (T) | root removes `agents:secrets` from `Member`; alice opens secrets again, with no new sign-in | `403 Your role doesn't include agents:secrets`; the agent still answers with its secret-backed tools |

## 3. Presets (Story 1)

| Step | Do | Expect |
|---|---|---|
| (T) | as alice: `HTTP PATCH /agents/research/sharing {"set":[{"user_id":"u_bob","preset":"chat"},{"user_id":"u_carol","preset":"collaborator"},{"user_id":"u_dave","preset":"full"}]}` | `shares` lists the three presets. dave's `unavailable` = `["share_conversations","model_override"]` (his role lacks both). |
| (T) | as bob: chat in Research, sending `{"tool":"write_memory","arguments":{"title":"note","content":"x"}}` | the agent's tool runs (grants govern people, not the agent's tools); the reply echoes success |
| (T) | as bob: `HTTP GET` memory list, CORE, skills, artifacts, tasks, triggers, Discord conversations | each `403 Your share doesn't include …` (memory:read, artifacts:read, tasks:read, platform_chats) |
| (T) | as bob: `HTTP GET /agents/research` | `access.level = "chat"`, `access.actions = ["chat"]` |
| (T) | as carol: the same reads | all succeed. Writing a memory document → `403 … memory:write`. Creating a task → `403 … tasks:manage`. |
| (T) | as dave: write memory, manage an artifact, create a task, read Discord conversations | all succeed. Picking a model → `403 Your role doesn't include agents:model_override`. |
| (T) | as each of bob, carol and dave: edit config, delete, `PATCH …/sharing`, open secrets, integrations management, functions management, shell | each refused |
| (T) | as alice: `PATCH … {"set":[{"user_id":"u_bob","preset":"collaborator"}]}`; bob reads memory with the same session | succeeds |
| (T) | as alice: `PATCH … {"remove":["u_carol"]}`; carol sends a chat message on her open socket | refused; a turn already running before the removal finishes |
| (T) | as alice: `PATCH … {"add":["u_alice"]}` / `{"set":[{"user_id":"u_nobody","preset":"chat"}]}` / `{"set":[{"user_id":"u_bob","preset":"admin"}]}` | `400` each |
| (T) | root deletes dave | Research's `shares` no longer lists dave |

## 4. Admin reach (FR-007)

| Step | Do | Expect |
|---|---|---|
| (T) | as erin (`agents:view_all`), with no share on Research: read memory, artifacts, tasks and config | succeed; `access.level = "viewer"`; config without secrets |
| (T) | as erin: write memory, read Discord conversations, edit config | refused |
| (T) | alice shares Research with erin as Full; erin writes memory | succeeds (whichever path allows more) |

## 5. Roles (Story 3)

| Step | Do | Expect |
|---|---|---|
| (T) | as root: `GET /auth/roles/available-permissions` | exactly the 15 permissions in catalogue order |
| (T) | as root: create a role with `all_agents:secret` / `owned_agents:edit` / `agents:shell_config` | `400 … is replaced by agents:secrets` / `400 … is now part of owning an agent` / created, stored as `agents:shell` |

## 6. UI (Stories 1, 3, 5) — after the mockups are approved

| Step | Do | Expect |
|---|---|---|
| (UI) | alice opens Research › Sharing, adds bob, picks Collaborator | the list shows "bob · Collaborator" with its one-line description; it takes under 30 s from the agent page (SC-003) |
| (UI) | a Full sharee whose role lacks `agents:model_override` | that part of Full is marked as not available for them |
| (UI) | bob opens Research | his level and its description show; no memory, artifacts, tasks or settings controls appear |
| (UI) | root opens Settings › Roles › new role | 15 permissions in three groups (Admin, Basics, Feature limits), each with a description |
| (UI) | both themes | matches the approved mockups |
