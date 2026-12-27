# Tasks: Plugin System and Admin Policy

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md) (R1 to R14), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md), [mockup.html](mockup.html)

Paths are from the repository root. `core/` = `crates/vizier-core/src/`, `http/` = `crates/vizier-http/src/`, `grpc/` = `crates/vizier-grpc/src/`, `cli/` = `crates/vizier/src/`, `ui/` = `webui/app/`, `design/` = `design/src/components/`.

Rules for every task:
- `CLAUDE.md` applies: never `cargo fmt` the workspace, clippy at zero in both Cargo workspaces, no spec, research or task ids in comments, people read "Connections" and never "integration".
- A task that adds or changes a route also adds its gRPC handler and commits the regenerated proto files with `field-numbers.lock`.
- A task that adds a table does it for SQLite (`core/storage/migrations/`) and PostgreSQL (`core/storage/sql/postgres/migrations/`), with storage tests for both.
- UI follows the approved mockup: component in `design/` with stories in both themes first, then the screen.
- Every phase leaves the branch building and its tests passing. It is one pull request, so phases follow the plan's build order, not only priority: updating and authoring (P2) come before hooks (P1) because hooks are tested with plugins written and reloaded that way.

The plan's six build phases are here: 1 = Phases 3 and 4, 2 = 5 to 8, 3 = 9 to 11, 4 = 12, 5 = 13, 6 = 14.

[P] = can be done beside the tasks next to it: other files, nothing unfinished needed.

## Phase 1: Setup

- [ ] T001 Have the mockup `specs/103-plugin-system/mockup.html` approved, and record the answers to the three open defaults (replies wait for hooks; channels and own servers can't be required; settings stay after removal) in the Assumptions of `specs/103-plugin-system/spec.md`
- [ ] T002 [P] Spike with rmcp 3.5.1 in `crates/vizier-core/examples/test_plugin.rs`: a stdio server that answers a custom `vizier/hook` request, reads `_meta`, and while answering sends a custom request back on the same connection. Record what doesn't work in `specs/103-plugin-system/research.md` R4 before building on it
- [X] T003 [P] Add `semver` to the root `Cargo.toml` and `crates/vizier-core/Cargo.toml`, at the version already in `Cargo.lock`
- [X] T004 [P] Add `plugins: {enabled, allow_builds}`, both true by default, to `VizierConfig` in `core/config/mod.rs`, with parse tests for a config without the section
- [ ] T005 Open the pull request as a draft with the label `full-ci` and the phase list in its description, once the maintainer asks for the branch to be pushed

## Phase 2: Foundational (no change in behaviour)

- [X] T006 Make the text in `KindListing`, `KindField`, `Contribution.addon` and `IntegrationKind::id` owned or borrowed (`Cow<'static, str>`, `&str`) in `core/integrations/kind.rs`, and fix every kind in `core/integrations/kinds/`; the JSON of `GET /integrations/kinds` is unchanged (snapshot test)
- [X] T007 In `core/integrations/mod.rs`, let `IntegrationKinds` hold a replaceable set of further kinds in an `ArcSwap` beside the fixed ones; `all()` and `by_family()` return a `Vec`, `get()` finds both; test replacing the set while others read
- [X] T008 [P] Move `core/agents/shell/process_tree.rs` to `core/process/tree.rs` (turning `core/process.rs` into `core/process/mod.rs`) and add `core/process/environment.rs`: an empty environment plus the allowed names for each system, with a test that a set `VIZIER_*` variable and a provider key don't pass
- [X] T009 [P] Add `sent_to` to `KindField` and mark it on the address fields of every built-in kind in `core/integrations/kinds/` that sends a secret; a test lists kinds with a secret and no mark, so that a new one is a decision

**Done when**: `cargo test --workspace` and `just web-check` pass with no changed expectation.

## Phase 3: User Story 1 - I set up an addon once for many agents (P1) 🎯 MVP

**Goal**: an administrator turns an addon on for all agents with a shared, locked key.
**Independent test**: quickstart A1 to A3.

- [X] T010 [US1] Add the tables `connection_policy`, `connection_policy_agent`, `connection_policy_setting` and `policy_opt_out` per data-model.md
- [X] T011 [US1] Define the policy types in `core/schema/integration.rs` and write `core/storage/connection_policy.rs` with its SQL: read all in one query set, replace one whole, opt out and in; each write adds its `install_integration_event` in the same transaction (names of settings only)
- [X] T012 [US1] Write `core/integrations/policy.rs`: the pure overlay (chosen over all by field, required wins, locked over own over default, everything locked when a secret is shared and the kind marks no `sent_to`), table-tested for every row of the rules in data-model.md
- [X] T013 [US1] Apply the overlay in `core/integrations/effective.rs::in_use`: synthesize an `Integration` for agents without a row, resolve `${global:secret:…}` for policy values only, and register those values with the redactor in `core/integrations/mod.rs`
- [ ] T014 [US1] Make `VizierAgent::current_tools()` in `core/agents/agent/mod.rs` return an error when the policy can't be read, and end the start of work with a message that can be retried in every caller (chat, prompt, dream, reflect, side chat, check, redactor); test with a storage that fails
- [X] T015 [US1] Write policy reading, checking and setting in `core/service/install_integrations.rs` over `core/integrations/install.rs` with the refusals of contracts/policy.md; only a person with `settings:integrations`; global secrets show where a policy uses them (`core/integrations/references.rs`)
- [X] T016 [US1] In `core/integrations/service.rs`, fill `policy` on what an owner sees, refuse changes to locked fields with `set_by_administrator`, and add the opt-out; no secret name in any owner response
- [X] T017 [US1] Add the routes of contracts/policy.md to `http/api/v1/install_integrations.rs` and `http/api/v1/integrations.rs`, with `grpc/services/install_integrations.rs` and `agent_integrations.rs`
- [ ] T018 [P] [US1] In `design/`, extend `InstallSwitchRow` to four choices, and add `PolicyPick` (all or chosen agents, with the existing agent picker) and `ManagedField`
- [ ] T019 [US1] Extend `ui/api/endpoints/installIntegrations.ts` and `integrations.ts`, and build the addon policy screen in `ui/screens/settings/integrations/` (`InstallPage.tsx`, `KindRow.tsx`, new `PolicyForm.tsx`)
- [ ] T020 [US1] Show managed addons and fields to owners in `ui/screens/integrations/AddonForm.tsx` and `ui/screens/agents/settings/AddonsSection.tsx`, with component tests for locked, default and opted out
- [X] T021 [US1] Create `crates/vizier-core/tests/plugins_e2e.rs` with dummyplug and script quickstart A1 to A3; one test searches every response, event, log and export for the shared secret

**Checkpoint**: useful alone, with no plugin installed.

## Phase 4: User Story 2 - I require an addon or MCP server on agents (P1)

**Goal**: required connections that can't be removed by any way there is.
**Independent test**: quickstart A4 to A6.

- [X] T022 [US2] Extend `core/integrations/policy.rs` and `effective.rs` to global servers: required and default connect agents, opt-out disconnects, an own server with the name is skipped for a default and blocks requiring
- [X] T023 [US2] Write `policy::check_change` and call it from every write in `core/integrations/service.rs` (create, update, delete, connect) and from turning off or deleting in `core/integrations/install.rs`
- [X] T024 [US2] Pass the refusal through unchanged in the `*_integration` tools in `core/agents/tools/`, in `core/metavizier/`, and keep policy values out of exports and refused settings aside in imports in `core/agent_file/`
- [ ] T025 [US2] Write one test for each row of the "Refused under a policy" table in contracts/policy.md, over service, HTTP, gRPC, agent tool, Metavizier and import, in `crates/vizier-core/tests/plugins_e2e.rs` and `crates/vizier-http/tests/`
- [ ] T026 [P] [US2] In `design/`, extend `GlobalServerRow` with the four choices and add the "Required by your administrator" state to the connection rows
- [ ] T027 [US2] Build the server policy in `ui/screens/integrations/GlobalServers.tsx` with the check's result before saving (agents gained, names in the way), and the required state in `ui/screens/integrations/ConnectionsFrame.tsx`
- [X] T028 [US2] Script quickstart A4 to A6 in `crates/vizier-core/tests/plugins_e2e.rs`, including a required server that is down
- [ ] T029 [P] [US2] Write `docs/src/configuration/policy.md`, add it to `docs/src/SUMMARY.md`, link it from `install-integrations.md` and `mcp.md`, and add the overlay to `docs/architecture/integrations.md`

**Checkpoint**: policy is complete.

## Phase 5: User Story 3 - I install a plugin that adds tools (P1)

**Goal**: from a Git URL, archive or folder to a tool an agent can call, with nothing run before approval.
**Independent test**: quickstart B1 to B3 and B5.

- [ ] T030 [US3] Add the permission `settings:plugins` to `AVAILABLE_PERMISSIONS` in `core/storage/user.rs` and `core/access.rs`; the built-in administrator role gets it, other roles don't on upgrade; the Roles page says that it allows running programs on the server (`ui/routes/settings-role.tsx`)
- [ ] T031 [US3] Add the tables `plugin`, `plugin_version`, `plugin_setting`, `plugin_install`, `plugin_node`, `plugin_need`, `plugin_hook_order`, `plugin_event` and `plugin_day` per data-model.md, with types in `core/schema/plugin.rs` and `core/storage/plugin.rs`
- [ ] T032 [P] [US3] Write `core/plugins/manifest.rs` for all of contracts/manifest.md: unknown keys refused, errors name the field and what is expected, files must be inside the package, ids can't be a built-in kind, tool category or host kind; test each refusal and the smallest manifest
- [ ] T033 [P] [US3] Write `core/plugins/package.rs`: copy, guarded unpack (no links or paths that leave, 20,000 files, 500 MB) for tar.gz and zip, fingerprint, blob store in and out; test hostile archives and that all three sources of the same files give one fingerprint
- [ ] T034 [US3] Write `core/plugins/fetch.rs`: system `git` to an exact commit with optional ref, subfolder and a global secret passed outside the command line; archives by URL or upload; folders; credentials in a URL refused
- [ ] T035 [US3] Write `core/plugins/install.rs`: the states of `plugin_install`, the review of contracts/rest-and-cli.md (commands, full text of scripts they call, recognized downloads, shared or for each agent), approval bound to the fingerprint, restart recovery; nothing of the package is executed before approval
- [ ] T036 [US3] Write `core/plugins/build.rs`: commands for the system in `{workspace}/plugins/{id}/{fingerprint}/`, the clean environment, no stdin, time limit, cancel by process tree, output to a capped blob with an offset, `allow_builds`; a failed build leaves the installed version alone
- [ ] T037 [US3] Define `PluginLink` in `core/plugins/link/mod.rs`; write `link/local.rs` (stdio, own process tree, stderr to a capped log with secrets removed, a flood of output can't grow memory) and `link/remote.rs` (streamable HTTP), both with `_meta` as in contracts/protocol.md
- [ ] T038 [US3] Write `core/plugins/host.rs`: keep this node's running plugins in line with storage on start, on the revision and on `IntegrationChanged`; health states; growing pauses from `core/agents/supervisor.rs`; one run for each agent with `isolation: agent` and for each set of settings with `settings: env`; `plugin_node` rows; start and stop it from `core/runtime.rs` on worker and channel nodes only
- [ ] T039 [US3] Write `core/plugins/kind.rs`: `PluginKind` implements `IntegrationKind` from a manifest (form, secrets, contribution, `<id>_<tool>` names, `only` and `hidden`), and the host replaces the set in `IntegrationKinds`; a failing plugin costs the agent only its tools; test that settings of a removed kind decrypt after it returns
- [ ] T040 [US3] Write `core/service/plugins.rs`: list, get, install, approve, cancel, retry, on, off, restart, settings, output; one permission check for all; events for each change; approve and changes only by a person
- [ ] T041 [US3] Add those routes in `http/api/v1/plugins.rs` and `grpc/services/plugins.rs`; test each without the permission, and with a scoped API key
- [ ] T042 [US3] Turn `crates/vizier-core/examples/test_plugin.rs` into the test plugin: echo with the settings it got, sleep, crash, flood, and a mark in a file at start
- [ ] T043 [P] [US3] In `design/`, add `PluginRow`, `PluginReview` (facts, permissions, commands, script text, sandbox warning) and `BuildOutput`; `StepBar` for the steps
- [ ] T044 [US3] Add `ui/api/endpoints/plugins.ts`, `ui/stores/plugins.ts`, the routes `ui/routes/settings-plugins.tsx`, `settings-plugins-add.tsx` and `settings-plugin.tsx`, and the screens in `ui/screens/plugins/` (list, add, review, build, detail), with component tests for review and a changed fingerprint
- [ ] T045 [US3] Show plugin addons with the plugin's name and icon in `ui/screens/integrations/` and in the settings page for addons
- [ ] T046 [US3] Script quickstart B1 to B3, B5 and B7 in `crates/vizier-core/tests/plugins_e2e.rs`, with no start mark before approval, and 50 agents calling the shared plugin at once each getting their own settings back

**Checkpoint**: an MCP server with a manifest works as an addon.

## Phase 6: User Story 4 - I know what a plugin needs before I install it (P1)

**Goal**: missing programs are named before anything is run.
**Independent test**: quickstart B4.

- [ ] T047 [US4] Write `core/plugins/requirements.rs`: presence by looking through the search path only, before approval; version by running the check after it; ranges by `semver`; system and Vizier version support
- [ ] T048 [US4] Use it in the review, in `POST /plugins/installs/{id}/check`, before a build and at each start in `core/plugins/host.rs` (state `unmet`)
- [ ] T049 [P] [US4] In `design/`, add `RequirementRow` (found, missing, not yet checked, optional; instruction to copy) with stories
- [ ] T050 [US4] Show requirements in the review and on the plugin's page in `ui/screens/plugins/`, with "Check again"
- [ ] T051 [US4] Script quickstart B4, and a program removed after installing, in `crates/vizier-core/tests/plugins_e2e.rs`; assert that nothing was run before approval

## Phase 7: User Story 8 - I keep plugins up to date, and remove them (P2)

**Goal**: update, go back, turn off and remove safely, also without the WebUI.
**Independent test**: quickstart B6.

- [ ] T052 [US8] Add checking for and installing updates to `core/plugins/install.rs`, with the differences from the installed version (permissions first); switch only after the new one has started, and keep the previous one prepared
- [ ] T053 [US8] Add going back and removing to `core/service/plugins.rs`: no new build, the plugin's folders deleted, agents' settings kept
- [ ] T054 [US8] Write `core/plugins/confirm.rs`: what a change would do (agents, policies lifted) as a `needs_confirming` answer whose token holds only for those facts; lift the policy in the same transaction
- [ ] T055 [US8] Write `cli/cli/plugin.rs` for all commands of contracts/rest-and-cli.md through the command socket; `list` and `off` work on the storage when Vizier isn't running; `--yes` never passes a blocked review
- [ ] T056 [US8] Add `--no-plugins` and `plugins.enabled: false` to `cli/cli/mod.rs` and `core/runtime.rs`: no plugin program or script starts, and what is required stays known as missing
- [ ] T057 [US8] Build update, go back, turn off and remove in `ui/screens/plugins/`, with a `PluginDifferences` component in `design/`
- [ ] T058 [US8] Script quickstart B6, a failed update and removing then installing again, in `crates/vizier-core/tests/plugins_e2e.rs`; test the command line in `crates/vizier/`

## Phase 8: User Story 9 - I write a plugin (P2)

**Goal**: an author goes from nothing to a working plugin from the guide alone.
**Independent test**: following only the guide, a tool in a language without a kit runs.

- [ ] T059 [US9] Add linked folders to `core/plugins/fetch.rs` and `host.rs`: run in place, compare change times each second, reload when quiet, marked in every listing; allowed for a person with `settings:plugins` only
- [ ] T060 [US9] Write `core/plugins/link/script.rs`: embedded tools over `core/sandbox/`, with a `SandboxBridge` that offers nothing not declared, and the sandbox's limits
- [ ] T061 [US9] Show state, output and recent failures, and manifest mistakes with their field, on the plugin's page in `ui/screens/plugins/`
- [ ] T062 [P] [US9] Write `examples/plugins/server` (Python's standard library, with `install.sh`) and `examples/plugins/words` (embedded tool), each installed by a test in `crates/vizier-core/tests/plugins_e2e.rs`
- [ ] T063 [P] [US9] Write `docs/src/plugins/` (first plugin, manifest reference, messages, trust) and `docs/src/configuration/plugins.md`, `cli.md` and `main-config.md`; add them to `docs/src/SUMMARY.md`; a test parses every manifest in the guide
- [ ] T064 [US9] Write `docs/architecture/plugins.md`, link it from `docs/architecture/README.md`, and add the feature to `docs/feature-map.md`

**Checkpoint**: packages and tools are complete.

## Phase 9: User Story 5 - A plugin guards what agents do (P1)

**Goal**: a guard without gaps that fails closed.
**Independent test**: quickstart C1 to C5.

- [ ] T065 [US5] Write `core/plugins/hooks.rs`: `Gate` with the points of R6, order, tool filter before anything is sent, time limits, `go_on` or `deny`, always `deny` for a required guard (starting, stopped, plugins off, missing on this node), a wait of up to 30 seconds while starting; unit tests with a fake `PluginLink`
- [ ] T066 [US5] In `core/plugins/hooks.rs`, check answers: wrong shape, a schema that doesn't fit, a change after the time; a guard that changes sends the value round the guards once more, and a second change denies
- [ ] T067 [US5] Replace secret values by numbered marks before sending and turn them back after, in `core/plugins/masks.rs`, using the turn's redactor; test a value split by JSON escaping and one the hook removes
- [ ] T068 [US5] Build the gate with the tool snapshot in `core/integrations/mod.rs`, and add it as a required field to `ToolContext` in `core/agents/tools/mod.rs`; every literal says where its gate comes from, and only tests may use an empty one
- [ ] T069 [US5] Call the tool points in the agent loops of `core/agents/agent/mod.rs` (chat, dream) and `reflect.rs`; a denial is the tool's result and the turn goes on
- [ ] T070 [US5] Call the tool points in `RouterBridge::dispatch_to` in `core/agents/tools/python/bridge.rs` for router, client, custom and app tools, in detached scripts too; the report of `execute_python` counts as output
- [ ] T071 [US5] Call the message point before saving in chat, dream, reflection and side chat, in `read_steered`, and on each event in `core/triggers/triage.rs`; the sender is told, and the model never sees a denied message
- [ ] T072 [US5] Move the final reply in `core/agents/agent/mod.rs` so that the reply point runs before `maybe_audio_reply`, saving and sending; run it on narration before `StepRecorder` saves in `core/agents/steps.rs`; thoughts only for hooks that ask; titles and notifications use the passed text
- [ ] T073 [US5] Tell hooks of a handover where `on_handover` is told in `core/agents/agent/mod.rs`, observing only
- [ ] T074 [US5] Write `plugin_event` for changes, denials and failures (no content, none for side chats, 30 days in `core/cleanup/`), and the order in `plugin_hook_order`, with service functions and routes for both in `core/service/plugins.rs`, `http/api/v1/plugins.rs` and `grpc/services/plugins.rs`
- [ ] T075 [US5] Run embedded hooks in `core/plugins/link/script.rs`
- [ ] T076 [US5] Write `examples/plugins/guard` (embedded) and one table-driven test over every kind of work of FR-047 in `crates/vizier-core/tests/plugins_e2e.rs`: message, tool and reply for each where it has them, with the guard running and stopped; matching on the kinds without a wildcard, so that a new one doesn't compile until it has a row
- [ ] T077 [US5] Add `scripts/103-hook-gate-check.sh`, refusing an empty gate outside tests and a tool dispatch outside the gated places, and run it in the `policy` job of `.github/workflows/ci.yml`
- [ ] T078 [P] [US5] In `design/`, add `HookOrder` (move by pointer and keyboard, guards apart) and `PluginEventRow`
- [ ] T079 [US5] Build the hooks page and the plugin's activity in `ui/screens/plugins/`, and show a denied call and a denied message in `ui/screens/chat/Trail.tsx` and `MessageList.tsx`

**Checkpoint**: review this half of the hooks before going on.

## Phase 10: User Story 10 - A plugin improves what a tool gets and gives back (P2)

**Goal**: hooks that rewrite calls and results, visible to people.
**Independent test**: quickstart C6.

- [ ] T080 [US10] Add changing hooks to `core/plugins/hooks.rs`: in order before guards, input checked against the tool's schema, the earlier input kept when a hook fails; permission and approval checks see the changed input
- [ ] T081 [US10] Take `unchanged_by_plugins` out in `core/agents/tools/python/bridge.rs`, skip changing hooks for that call, and refuse a tool whose schema has that name
- [ ] T082 [US10] Add each hook's `tells_agent` line to the tools it applies to when the snapshot is built in `core/integrations/mod.rs`; test that it doesn't move the cached prompt prefix between turns
- [ ] T083 [US10] Record changes on `ToolInvocationRecord` in `core/sandbox/report.rs`, with sizes on `plugin_event`; keep an original as a session file only if the guards passed the call unchanged; old records read as before
- [ ] T084 [US10] Add a "Changed by" part to the tool call in `design/` and show it in `ui/screens/chat/Trail.tsx`: asked, ran, by whom, original
- [ ] T085 [P] [US10] Write `examples/plugins/shorten` (embedded) and `examples/plugins/rtk`, which needs the program `rtk`
- [ ] T086 [US10] Script quickstart C6 in `crates/vizier-core/tests/plugins_e2e.rs`: the guard's judged input is byte for byte what ran, in chat, script and scheduled task

## Phase 11: User Story 11 - A plugin uses the agent's tools and a model (P2)

**Goal**: hooks that call tools and models, within limits.
**Independent test**: quickstart C7, and by hand with a real model.

- [ ] T087 [US11] Write `core/plugins/callback.rs`: call tokens for each request with agent, asker, conversation and chain; refused after the answer; `vizier/tools.call` through `RouterBridge` with declared tools only, not interactive, own hooks skipped, no token for hooks it starts
- [ ] T088 [US11] Add the field type `model` to `core/integrations/kind.rs`, with checks in `core/integrations/service.rs` and policy support; a model that is gone fails the hook and is named on the plugin's page
- [ ] T089 [US11] Add the nullable `plugin` column to usage events and the activity `plugin` in `core/usage/`, `core/schema/` and the usage tables, and show it in `ui/routes/usage.tsx`
- [ ] T090 [US11] Write `core/plugins/model.rs`: `vizier/model.ask` as in `core/triggers/triage.rs`, declared settings only, empty means the chat model; reserve in `plugin_day` with one guarded update before calling; tests for two nodes at the limit and for a model without a price
- [ ] T091 [US11] Add hooks that run afterwards to `core/plugins/hooks.rs`: 4 at once, 64 waiting, dropped ones and ones cut off by a stop recorded and never repeated
- [ ] T092 [US11] Add `vizier/file.read` to `core/plugins/callback.rs`, for files of the message at hand
- [ ] T093 [US11] Give embedded scripts their declared tools and `ask_model` in `core/plugins/link/script.rs`
- [ ] T094 [US11] Add the table `plugin_mark` and `core/plugins/marks.rs`: labels filled in on read as `reaction` is, notes read at a round boundary or in the next turn as `core/agents/delivery.rs` does, never starting one; both pass guards; none kept for side chats
- [ ] T095 [US11] Mark work done by a plugin in the turn's activity and on memory writes with the plugin's name, in `core/agents/steps.rs` and `core/agents/memory_ops.rs`
- [ ] T096 [P] [US11] In `design/`, add `ReplyLabel` and `AgentNote`, and a limit field
- [ ] T097 [US11] Use the existing model pickers for `model` fields in `ui/screens/integrations/AddonForm.tsx`, the policy form and `ui/screens/plugins/`; show labels, notes and plugin activity in `ui/screens/chat/MessageList.tsx` and `Trail.tsx`; limits and spending on the plugin's page
- [ ] T098 [P] [US11] Write `examples/plugins/remember` and `examples/plugins/sure`
- [ ] T099 [US11] Script quickstart C7 in `crates/vizier-core/tests/plugins_e2e.rs`: rights never above the agent's, undeclared tools refused, no loop with two plugins calling into each other, limit held

**Checkpoint**: hooks are complete.

## Phase 12: User Story 12 - A plugin builds on another plugin (P3)

**Goal**: needed plugins with their own review, and no silent breaking.
**Independent test**: quickstart D.

- [ ] T100 [US12] Write `core/plugins/needs.rs` as pure functions over manifests: fits, missing with what those need, circle, versions that can't both be met, who breaks, order; table tests
- [ ] T101 [US12] Use it in `core/plugins/install.rs` (review, `for_install`, approval checked again in its transaction) and `core/plugins/confirm.rs` (update, go back, off, remove)
- [ ] T102 [US12] Add needed addons in `core/integrations/effective.rs`, opt-outs for both or neither, and the names in the policy check and when an owner adds one
- [ ] T103 [US12] Let `vizier/tools.call` reach tools of declared plugins, hidden ones too, in `core/plugins/callback.rs`; send `missing`; `waiting` health in `core/plugins/host.rs`; a required guard that waits counts as stopped
- [ ] T104 [US12] Show needed plugins, "Review and approve", "Needed by" and waiting in `ui/screens/plugins/`, with a `NeededPlugin` component in `design/`
- [ ] T105 [US12] Write `examples/plugins/directory` and `examples/plugins/alerts`, and script quickstart D in `crates/vizier-core/tests/plugins_e2e.rs`

## Phase 13: User Story 6 - I change how the WebUI looks and what it holds (P2)

**Goal**: looks, pages, widgets, overlays and actions, isolated from Vizier's own page.
**Independent test**: quickstart E.

- [ ] T106 [US6] Add the tables `plugin_widget` and `plugin_webui`, with service functions and the routes for WebUI contributions, placement, surface tickets, calls, actions and the brand in `core/service/plugins.rs`, `http/api/v1/plugins.rs` and `grpc/services/plugins.rs`; people get only what they may use
- [ ] T107 [US6] Serve a plugin's WebUI folder through the ticket route in `http/ui_frame.rs`, and in the desktop's handler in `app/src-tauri/src/shell.rs`, with a policy for that folder only; test paths that leave it and another plugin's folder
- [ ] T108 [US6] Send page calls and actions to the plugin: through `core/agents_client.rs` when they concern an agent, else to the holder of the lease `plugin.{id}` over the bus (subject in `crates/vizier-schema/src/`); 1 MB and 60 a minute
- [ ] T109 [US6] Write `ui/lib/plugins/host.ts` for the messages of contracts/webui.md, sharing parsing, limits and the heartbeat with `ui/lib/uiPage/host.ts`; tests for undeclared abilities, wrong shapes and too many messages
- [ ] T110 [US6] Write `ui/lib/plugins/PluginFrame.tsx` over the frame in `ui/screens/chat/client/SandboxedPage.tsx`: theme variables, stopped page and reload
- [ ] T111 [US6] Mock up density, then add its token to `design/src/styles.css` and the components that space rows, with `DESIGN.md` and `ui/lib/themes/roles.ts`
- [ ] T112 [US6] Apply looks in `ui/lib/plugins/look.ts` through `ui/lib/themes/`: roles, corners, density, font, app name, logo; status colors ignored; own light or dark, text size and reduced motion kept; Appearance, approvals, permissions and reviews in Vizier's own colors; default and locked in `ui/routes/settings-appearance.tsx`
- [ ] T113 [US6] Brand sign-in from the public route in `ui/routes/login.tsx`; test that the route gives nothing but the default look
- [ ] T114 [P] [US6] In `design/`, add `PluginWidget` (bar, collapse, hide, drag, keyboard) and `StoppedPage`
- [ ] T115 [US6] Write `ui/screens/shell/PluginLayer.tsx`: overlays and widgets under everything that opens, stacked corners, brought back into a small window, a button on a phone, absent on the screens contracts/webui.md lists; placement saved for each person
- [ ] T116 [US6] Add pages to the rail, agent tabs, Settings, Home and the chat's side panel (`ui/screens/shell/`, `ui/routes.ts`, `ui/screens/home/`, `ui/screens/chat/WorkPanels.tsx`), and result views for the plugin's own tools in `ui/screens/chat/Trail.tsx`
- [ ] T117 [US6] Add actions to messages, the composer and search through `ui/stores/actions.ts`, drawn by Vizier, with the answers `notice`, `open` and `suggest`
- [ ] T118 [US6] Add the modes (default, locked, required) to `ui/screens/plugins/`, and the contrast warning of a look to the review in `core/plugins/install.rs`
- [ ] T119 [P] [US6] Write `examples/plugins/house_style` with one of each contribution and add WebUI contributions to `docs/src/plugins/`
- [ ] T120 [US6] Check section E of `specs/103-plugin-system/quickstart.md` in a browser on a computer and at phone width, in both themes, by keyboard alone, and in the desktop app; confirm by test that turning the plugin off removes all of it (`ui/screens/shell/PluginLayer.test.tsx`)

## Phase 14: User Story 7 - I connect agents to a chat platform Vizier doesn't know (P3)

**Goal**: a channel from a plugin that behaves like a built-in one.
**Independent test**: quickstart F.

- [ ] T121 [US7] Add `Plugin(Arc<str>)` to `ChannelPlatform` in `core/schema/commands.rs`, stored as `plugin:<id>`, and drop `Copy` across its users, as a commit without new behaviour
- [ ] T122 [US7] Add `VizierChannelId::Plugin { platform, chat }` in `core/schema/session.rs` with stored form and round-trip tests; add the value `plugin` and the name field to REST and proto without changing existing numbers
- [ ] T123 [US7] Write `core/plugins/channel.rs`: `PluginReader` implements `VizierChannel` (start, stop, send with splitting by the manifest's limit, working, attachments, fatal errors), and the `<id>_channel` kind with one connection for each platform and agent and a credential used once
- [ ] T124 [US7] Take `vizier/channel.received` in the same file: checked against the running connection, sender only through `core/platform_links/sender.rs`, rate limits on `PlatformPerson::key()`, `/connect` codes; test that a claimed identity changes nothing
- [ ] T125 [US7] Start plugin channels from `core/channels/connections.rs` under its leases and backoff, with their health
- [ ] T126 [US7] Show plugin platforms in `ui/screens/integrations/ChannelSettings.tsx`, `ui/routes/integrations-channels.tsx`, `ui/screens/settings/ConnectedAccounts.tsx` and wherever a platform's name or icon is drawn
- [ ] T127 [US7] Write `examples/plugins/echo_channel`, script quickstart F in `crates/vizier-core/tests/plugins_e2e.rs`, and add channels to `docs/src/plugins/`

## Phase 15: Polish and before merging

- [ ] T128 Test two workers on one database and bus in `crates/vizier-core/tests/plugins_e2e.rs`: a policy and an install reach both, a node that can't build is shown, and work that needs a required guard is refused there
- [ ] T129 [P] Measure in a test or a small benchmark beside `core/plugins/hooks.rs`: under 50 ms of Vizier's own time for each hook, and start and turn time without plugins against master (SC-008); record both in the pull request
- [ ] T130 [P] Run the review with someone who hasn't seen the feature (SC-006) and the guide with an author new to Vizier (SC-010); fix what they trip over in `ui/screens/plugins/` and `docs/src/plugins/`
- [ ] T131 Go through security once more: secrets in output, events and errors; approval against a changed package; tokens after their call; frames; the public brand route; write what a plugin can and can't be stopped from doing in `docs/src/plugins/`
- [ ] T132 Upgrade a copy of an existing database on SQLite and PostgreSQL, and check that agents, roles and connections behave as before (SC-013), with a test beside `core/storage/migrations/`
- [ ] T133 [P] Update `CLAUDE.md` (the gate, `policy::check_change`, `plugins/service`), `docs/architecture/{agents,tools,integrations,webui,runtime,workspace}.md`, `DESIGN.md` and `docs/feature-map.md`
- [ ] T134 Merge master, renumber migrations, and regenerate the proto files with `UPDATE_PROTO=1 cargo test -p vizier-grpc --test proto_in_sync`
- [ ] T135 Run everything: `cargo test --workspace`, clippy in both workspaces, `just web-check`, `just test-scripts`, `just app-test`, each touched role and flag alone, and all of `specs/103-plugin-system/quickstart.md`; mark the pull request ready when the maintainer agrees

## Dependencies

```text
Setup → Foundational → US1 → US2 ─┐
              └──────→ US3 → US4 ─┤
                        ├→ US8 → US9
                        ├→ US5 (needs US2 for required guards) → US10 → US11 → US12
                        ├→ US6
                        └→ US7
All → Polish
```

- US1 and US3 can be worked on side by side after Phase 2. They meet in `effective.rs` and `integrations/mod.rs`.
- US12 needs US11 for calls between plugins, and US8 for confirming.
- US6 and US7 need only US3 and US4. Their order can be swapped.
- Adding the gate to `ToolContext` blocks every later task in Phase 9 that calls it.

## Working side by side

| Story | Together |
|---|---|
| Foundational | process move, `sent_to` |
| US1, US2 | design components beside the engine work; the guide |
| US3 | manifest, package and design components, before install |
| US9 | examples and guide |
| US5 | embedded hooks, events and order, and design, once the gate exists |
| US10, US11 | examples and design components |
| US6 | host messages, looks and layer, once the routes exist |

## Order of delivery

It ships as one pull request. The smallest thing worth trying is **US1** (Phase 3), which needs no plugin. After that, stop and look at each checkpoint: policy (US2), tools from plugins (US3), packages (US9), guards (US5), hooks (US11). A story that turns out badly can then be reworked before others stand on it.
