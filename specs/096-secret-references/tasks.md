# Tasks: Secret References and Global Secrets

**Input**: Design documents from `specs/096-secret-references/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: included. SC-003, SC-004 and SC-005 are claims about *every* path, which only tests can hold, and the constitution requires the dummyplug steps in quickstart.md. Rust test names contain `secret_ref`, so the commands in quickstart.md select them.

**Organization**: by user story. Rn refers to a decision in research.md; like FR and task ids, it never goes into code comments.

**Paths**: `core/` stands for `crates/vizier-core/src/`, `http/` for `crates/vizier-http/`, `grpc/` for `crates/vizier-grpc/`.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1–US5 from spec.md

---

## Phase 1: Setup

- [ ] T001 Run `just install`, then `cargo test -p vizier-core integrations`, `cargo test -p vizier-core secrets` and `just web-check` on the untouched branch, so a later failure is known to be new

---

## Phase 2: Foundational (blocking)

**Purpose**: references are understood, filled in, guarded and scrubbed. With none stored, everything behaves as before.

**⚠️ No story starts, and nothing is merged, before this phase is done: references without T007 would let someone send a secret to their own address.**

- [ ] T002 [P] Create `core/secrets/reference.rs` (export it in `core/secrets/mod.rs`): `SecretRef { scope, name }`, `find(&str)` returning the references in a string, `malformed(&str)` for `${secret:` or `${global:secret:` with a bad name, and `fill(&str, lookup)` in one pass that never looks inside a filled-in value (R2). Test alone, twice in a string, after `Bearer `, `${HOME}`, a bad name, and a value that looks like a reference
- [ ] T003 [P] Add `secret_values: Vec<String>` with `#[serde(skip)]` to `Integration` in `core/schema/integration.rs`, leave its values out of `Debug`, and set it empty wherever an `Integration` is built. Make `save_integration` in `core/storage/sqlite/integration.rs` refuse one that carries values, with a test
- [ ] T004 [P] Let `SecretRedactor` in `core/secrets/redact.rs` start with a list of values (`with_values`) that doesn't count toward `MAX_ARMED_VALUES`. Test that both kinds are scrubbed and that 64 armed values still fit beside them
- [ ] T005 Create `core/integrations/resolve.rs` (depends on T002, T003): `resolve(storage, kinds, integrations)` returning usable integrations with their secret fields filled in and `secret_values` set, and the unusable ones by id with a reason. Secret fields come from the kind's listing (`Secret`, `SecretMap`). Run the kind's `validate` again afterwards and name the field and secret, never the value. Refuse a line break in a value that fills the shell's `env`, by the kind's own rule in `core/integrations/kinds/shell.rs`, not by branching on its id. A storage error is an `Err`, not a missing secret (R7). `Scope::Global` finds nothing until T030
- [ ] T006 [P] Make the default `redact` in `core/integrations/kind.rs` leave a string that holds a valid reference as it is (R9). Test `Secret`, `SecretMap`, a plain value beside a reference, and that sending back what was shown keeps both
- [ ] T007 Create `core/integrations/references.rs` (depends on T002): `check(actor, agent, kind, before, after, target)` with the rules of R5, and call it from `create` and `update` in `core/integrations/service.rs`. Cover scope, non-secret fields, malformed references, legacy connections, and `agents:secrets` for `Person` and `OnBehalf`. An `Actor::Agent` passes for its own secrets. Table test: every kind of change against someone with and without the permission, including removing the reference and changing the URL in one save
- [ ] T008 Return resolved connections from `in_use` in `core/integrations/effective.rs`, with `unusable` and `secrets_seen` in `InUse` (depends on T005). Pass the kinds registry in from its callers in `core/agents/agent/mod.rs`, `core/usage/mod.rs` and `core/integrations/service.rs`. Read `secrets_seen` before the values
- [ ] T009 Resolve in `ChannelConnections::allowed` in `core/channels/connections.rs` (depends on T005), leaving out unusable ones. On a storage error the running readers stay and none starts, as today
- [ ] T010 Carry the values of the connections in use on `IntegrationTools` in `core/integrations/mod.rs`, and build the redactor from them wherever a turn, check, reflection or app function makes its `ToolContext`: `core/agents/process.rs` (two places), `core/agents/agent/mod.rs` and `core/agents/agent/reflect.rs`. Check that `core/agents/detached/mod.rs` and subagents inherit it (depends on T004, T008)
- [ ] T011 [P] Scrub `secret_values` from errors before they are logged or kept as status: in `core/agents/mcp/mod.rs` (`McpServer::new` and `private` take them, from `core/integrations/kinds/mcp.rs`) and in `supervise` in `core/channels/readers.rs` (passed by `ChannelConnections::start`) (depends on T003)

**Checkpoint**: existing tests pass unchanged. A reference saved over the API works and is guarded.

---

## Phase 3: User Story 1 - Use an agent's secret in its connection (P1) 🎯 MVP

**Goal**: choose a stored secret in any secret field of an agent's connection.

**Independent Test**: store a token on an agent, choose it in an MCP server's header; the server gets the token, the saved settings hold the reference.

### Tests

- [ ] T012 [P] [US1] In `core/integrations/resolve.rs`, test every registered kind with a secret field, taken from the registry: `contribute`, `reader` and `conversation_names` never see the text `${`
- [ ] T013 [P] [US1] In `crates/vizier-core/tests/dummyplug_e2e.rs`, add the (T) steps of quickstart §1: an MCP test server that wants a header, the reference made by a person and by the agent through `create_integration`, and the views that must not show the value

### Engine

- [ ] T014 [P] [US1] Update the descriptions of `create_integration` and `update_integration` in `core/agents/tools/self_integrations.rs` and `core/agents/tools/metavizier/integrations.rs` as in contracts/agent-tools.md, with a test that the text names the form

### UI (`design/` first, then `webui/`)

- [ ] T015 [P] [US1] Build `design/src/components/SecretPicker/` on `Floating` and `Menu`: the key button, names, a search past eight, "Add secret", and dismissal as `MoreMenu` does it. Stories: few, many, none, no "Add secret"; both themes. Export it in `design/src/index.ts`
- [ ] T016 [P] [US1] Add `action` to `design/src/components/TextField/TextField.tsx` (a control at the field's end), with a story
- [ ] T017 [US1] Extend `design/src/components/KeyValueEditor/KeyValueEditor.tsx` (depends on T015): per row a control at the value's end, a note under the row, and plain text in place of dots when told the value holds a reference; columns 2:3, and the name above its value on a phone. Stories at 390 px and full width
- [ ] T018 [P] [US1] Create `webui/app/lib/secretRefs.ts` with `secretRefs.test.ts`: find, insert at the cursor, replace an existing reference. Use the same examples as T002
- [ ] T019 [US1] Move `SecretForm` out of `webui/app/routes/secrets.tsx` into `webui/app/screens/secrets/SecretForm.tsx`, and create `webui/app/screens/secrets/SecretInput.tsx`: picker, plain or masked text, the "Uses …" line with the wording in contracts/ui.md, and "Add secret" over the open dialog without losing what was typed (depends on T015, T016, T018)
- [ ] T020 [US1] Use it for the secret fields in `webui/app/screens/integrations/ServerForm.tsx`, `webui/app/screens/integrations/AddonForm.tsx` and the token form in `webui/app/routes/integrations-channels.tsx`, given the agent's secret names only when `canManageSecrets` allows it. An agent that isn't created yet has no picker. A saved reference fills the field instead of being its placeholder. Extend `ServerForm.test.tsx` (depends on T017, T019)

**Checkpoint**: Story 1 works end to end in the WebUI.

---

## Phase 4: User Story 2 - Change a credential in one place (P1)

**Goal**: replacing a secret reaches every connection that uses it, by itself.

**Independent Test**: use one secret in two connections, replace it; both use the new value without an edit or restart.

### Tests

- [ ] T021 [P] [US2] In `core/channels/connections.rs`, test with a fake reader: replacing the token restarts only that reader, also with the event dropped; deleting it stops the reader and adding it starts one; a storage error changes nothing
- [ ] T022 [P] [US2] In `crates/vizier-core/tests/dummyplug_e2e.rs`, add the (T) steps of quickstart §2, including a `slow` turn that isn't stopped and a dropped event

### Implementation

- [ ] T023 [US2] Make `set` and `delete` in `core/secrets/service.rs` take the dependencies and, after the commit, publish `IntegrationChanged` for each family with a connection that refers to the name. Update the callers in `core/agents/tools/secrets.rs` and `core/service/secrets.rs`, and the comment there that says nothing is signalled
- [ ] T024 [US2] Add `agent_secret_revision(agent_id)` (the number of its event rows) to `core/storage/secret.rs` and `core/storage/sqlite/secret.rs`. In `current_tools` in `core/agents/agent/mod.rs`, compare it with `secrets_seen` only when that is set (R3). Test that an agent without references makes no extra read
- [ ] T025 [US2] Remember in `core/channels/connections.rs` whether the last look saw a reference, and if so reconcile on every `INSTALL_POLL` look
- [ ] T026 [US2] Report unusable connections as `Failed` with the reason in `agent_statuses` and `shown_status` in `core/integrations/service.rs`, ahead of what a stopped reader or agent reports but after "off". Check the wording in `webui/app/lib/integrations.ts` and the channel row: "Not working" for a bot, the reason in the row's detail or body, as in the mockup. Compare resolved tokens in `save_integration` in `core/storage/sqlite/integration.rs`, run the same check in `set_agent_secret` in `core/storage/sqlite/secret.rs` when a channel of that agent refers to the name, both under one lock, and return `409 token_in_use` or a refused tool result (R6). Test two agents with the same reference and different tokens, a typed and a referred duplicate, and a duplicate made by replacing

**Checkpoint**: Stories 1 and 2 are a complete, shippable feature for agents.

---

## Phase 5: User Story 3 - Share a credential through global secrets (P2)

**Goal**: an administrator stores a secret once for global MCP servers; no agent can see it.

**Independent Test**: use a global secret in a global server, connect two agents; both use the tools, neither can read the secret.

### Storage and permission

- [ ] T027 [P] [US3] Add `settings:secrets` to `AVAILABLE_PERMISSIONS` in `core/storage/user.rs` and `perm::SETTINGS_SECRETS` in `core/access.rs`, and test in `core/dependencies.rs` that an upgrade gives it to the system role only
- [ ] T028 [US3] Create `global_secret` in `core/storage/sqlite/mod.rs` and in `core/storage/sql/postgres/migrations/0034_global_secret.sql`, registered beside the others. Add `InstallSubject::Secret` in `core/schema/integration.rs`, `protect_global_secret` and `decrypt_global_secret` in `core/encryption/fields.rs`, and the table in `core/encryption/migrate.rs` with its count and tests
- [ ] T029 [US3] Add `GlobalSecretStorage` in `core/storage/global_secret.rs` and `core/storage/sqlite/global_secret.rs`: set, get, list, delete and events. Each write and its `install_integration_event` row share a transaction. Leave subject `secret` out of the existing event list (depends on T028)

### Engine

- [ ] T030 [US3] Look up `Scope::Global` in `core/integrations/resolve.rs`, only for an integration with `global` set. Give agents and their people a fixed reason without the name, among the `Unavailable` reasons in `core/agents/mcp/mod.rs` (depends on T029)
- [ ] T031 [US3] Add `set_secret` and `delete_secret` for global secrets to `core/integrations/install.rs`: `Actor::Person` with `settings:secrets` only, then publish for the agents connected to servers that refer to the name. Call the check of T007 in `create_server` and `update_server`, with `settings:secrets` as the permission (depends on T007, T027, T029)
- [ ] T032 [P] [US3] Refuse a shared snapshot that holds a global secret used by a server the agent is connected to, in `core/service/shares.rs` (depends on T029)

### API

- [ ] T033 [US3] Create `core/service/global_secrets.rs` and `http/src/api/v1/global_secrets.rs` with the four operations of contracts/http-api.md, sharing the agent secrets' listing, and events at `/global-secret-events`. Add `missing_secrets` to `GlobalServerView` in `core/service/install_integrations.rs` (depends on T031)
- [ ] T034 [US3] Bump `API_VERSION` one minor in `http/src/api_version.rs` and run `just api-lock`; regenerate the proto; add `grpc/src/services/global_secrets.rs` and the operations to `GUARDED_OPERATIONS` in `grpc/src/auth.rs`; pass `proto_in_sync` and `every_operation_served` (depends on T033)
- [ ] T035 [P] [US3] Create `http/tests/global_secrets.rs` with the (T) steps of quickstart §3 about people and permissions, and add the agent steps to `crates/vizier-core/tests/dummyplug_e2e.rs` (depends on T033)

### UI

- [ ] T036 [P] [US3] Add "Global secrets" to `design/src/components/SettingsNav/SettingsNav.tsx`, with the Connections group showing only the pages someone may open, and a story for each case
- [ ] T037 [US3] Move the list and dialogs of `webui/app/routes/secrets.tsx` into `webui/app/screens/secrets/SecretList.tsx`, and use them there and in the new `webui/app/routes/settings-secrets.tsx`, with `webui/app/api/endpoints/globalSecrets.ts`. Add the route in `webui/app/routes.ts`, the permission in `webui/app/lib/access.ts` and `webui/app/lib/permissions.ts`, the entry in `webui/app/screens/search/pages.ts`, and the nav flags in `webui/app/screens/settings/SettingsSidebar.tsx` (depends on T033, T036)
- [ ] T038 [US3] Offer global secrets in the server form of `webui/app/routes/settings-mcp.tsx`, and show `missing_secrets` on the server's row and in its dialog (depends on T020, T037)

**Checkpoint**: Story 3 works; agents' own connections are unaffected.

---

## Phase 6: User Story 4 - Keep secrets from being sent elsewhere (P2)

**Goal**: the check of T007 holds on every path, and the forms say so before anyone tries.

**Independent Test**: as someone with connection rights only, try to add a reference and to change a connection that has one; both are refused.

- [ ] T039 [P] [US4] Run the (T) steps of quickstart §4 over HTTP in `http/tests/global_secrets.rs`, over gRPC in the tests of `grpc/`, and through Metavizier in `http/tests/metavizier.rs`: refused with nothing stored, and the allowed ones allowed
- [ ] T040 [US4] Make the settings read-only, with the reason, where a reference is in use and the person may not manage that secret: `webui/app/screens/integrations/ServerForm.tsx`, `webui/app/screens/integrations/AddonForm.tsx` and `webui/app/routes/integrations-channels.tsx`. Leave the name, the switch, deleting, and removing the reference available. Test each form (depends on T020, T038)

---

## Phase 7: User Story 5 - Delete a secret that is in use (P3)

**Goal**: know what stops before deleting, then be able to.

**Independent Test**: delete a secret used by two connections; both are named first and show it as missing afterwards.

- [ ] T041 [US5] Add `used_by` to `SecretItem` in `core/service/secrets.rs` and `GlobalSecretItem` in `core/service/global_secrets.rs`, from the references in stored settings, reading connections once per list. Refresh the API lock and proto in the same commit (depends on T033)
- [ ] T042 [US5] Show "Used by …" or "Not used" in `webui/app/screens/secrets/SecretList.tsx`, and name the connections in the delete confirmation, with agent counts for global servers. Test both pages (depends on T037, T041)

---

## Phase 8: Polish & Cross-Cutting

- [ ] T043 Keep references in export and import (R10): `strip_secrets` in `core/agent_file/strip.rs`, the secret's "needed" mark in `core/agent_file/export.rs`, and on import a reference only for someone who may manage secrets, otherwise the field is asked for, in `core/agent_file/inspect.rs`, `core/agent_file/import.rs` and `core/service/agent_file.rs`. Tests in `crates/vizier-core/tests/agent_file_secrets.rs`; check the wording in `webui/app/screens/agents/import/SetupStep.tsx`
- [ ] T044 [P] Add the test of SC-003 to `crates/vizier-core/tests/dummyplug_e2e.rs`: call a server that repeats its header in an error, then search the reply, history, statuses, log, telemetry and an export for the value
- [ ] T045 [P] Update `docs/src/configuration/secrets.md`, `install-integrations.md`, `mcp.md`, `channels.md`, `encryption.md` and `agents.md` (roles) in the same folder. Say what redaction does not cover, and that a local server's environment can be read by programs running as the same user
- [ ] T046 [P] Update `docs/architecture/integrations.md` (resolved only for use, the reference check, the refresh signals), `docs/architecture/tools.md` (the redactor), `docs/feature-map.md`, and one line in the rules of `CLAUDE.md`: a connection's settings are used only through `effective::in_use`, which fills in secrets
- [ ] T047 Lint hygiene: zero clippy warnings in both Cargo workspaces, `just web-check` with no new token-lint findings, and no spec or task ids in comments. Build `channel-discord`, `channel-telegram`, `channel-whatsapp`, `addon-searxng`, `addon-documents` and `addon-metavizier` each alone, and `role-worker`
- [ ] T048 Run the storage tests on PostgreSQL, and upgrade a database from the previous version: connections unchanged
- [ ] T049 Walk quickstart.md on a running binary with `dummyplug` agents, with the (UI) steps at 1280 and 390 px in both themes against `mockup.html`, and §6 on two nodes, noting how long a replaced bot token takes

---

## Dependencies & Execution Order

```text
Setup ─► Foundational ─► US1 ─► US2          (agents: shippable here)
                    └──► US3 ─► US4 (UI)      (global secrets)
                            └─► US5
                                   └─► Polish
```

- **US1** needs only the foundation. **US2** needs the foundation; its engine tasks can run beside US1's UI.
- **US3** needs the foundation, and T020 for its form.
- **US4** is enforced from T007 (agents) and T031 (global). Its phase proves it on every path and shows it in the forms.
- **US5** needs the shared list from T037 and the service from T033.
- Same file, so in order: `connections.rs` (T009, T021, T025), `agent/mod.rs` (T008, T010, T024), `resolve.rs` (T005, T012, T030), `dummyplug_e2e.rs` (T013, T022, T035, T044).

## Parallel Examples

```text
Foundation:  T002, T003, T004 together; then T005, T006, T007, T011
US1:         T012, T013, T014 beside T015, T016, T018
US3:         T027 beside T028; T036 beside the engine tasks
Polish:      T044, T045, T046
```

## Implementation Strategy

1. **MVP**: foundation and US1. Secrets can be used in connections, safely.
2. **First release**: add US2. Without it a replaced secret waits for the next restart or edit, so US1 should not ship alone.
3. **Then** US3 with US4, and US5. T043 goes with the first release if agents are exported before then: until it lands, exports remove references and ask for the value, which is safe.
