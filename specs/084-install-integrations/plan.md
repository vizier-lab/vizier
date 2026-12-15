# Implementation Plan: Install-wide Integrations

**Branch**: `084-install-integrations` | **Date**: 2026-12-15 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/084-install-integrations/spec.md`

## Summary

Add a layer above the agents' own integrations. An administrator turns any channel, any addon, or agents' own MCP servers off for the install, and sets up global MCP servers that agents connect to.

A switch is a stored row per integration kind, and no row means on (R1). Agents' own servers are the existing kind `mcp`, so one rule covers channels, addons and MCP. Global servers get their own tables and turn into an ordinary `mcp` integration only in memory, when an agent's tools are built (R2). One function decides what an agent may use, and every reader asks it (R3). A revision read at the start of each turn makes "from the next turn" a guarantee even when an event is late or lost (R4).

Refusals sit in the one check every integration write already passes (R5). Connection errors of a global server are reduced to fixed reasons, so its address and keys never reach an agent or its owner (R7). The Settings pages follow the reviewed mockup, built in `design/` first (R14).

## Technical Context

**Language/Version**: Rust 2024 edition; TypeScript and React 19 in `webui/` and `design/`.

**Primary Dependencies**: none added.

**Storage**: four new tables, in SQLite's idempotent schema and PostgreSQL migration `0024_install_integrations`. No existing column changes and no data migration.

**Testing**: `cargo test` (storage, service, effective use, API), vitest and Storybook; end-to-end: the dummyplug steps in [quickstart.md](quickstart.md), automated in `tests/dummyplug_e2e.rs`, then by hand on SQLite, PostgreSQL and a two-node cluster.

**Target Platform**: every current server and desktop target; no platform-specific code.

**Project Type**: Rust workspace (engine library, gateways, binary, desktop app) with a WebUI.

**Performance Goals**: one indexed read per turn; a switch applies to 100 agents without a restart, to bots within 10 seconds (FR-011); the Addons page is usable with 50 addons and 100 agents (SC-008).

**Constraints**: a running turn keeps its tools; a storage failure never counts as on and never disconnects a bot; a global server's address, command and secrets reach only people with the permission.

**Scale/Scope**: 5 stories, 33 requirements; 4 tables, 9 new operations, 2 new agent tools, 3 new Settings pages and changes to 3 agent pages.

## Constitution Check

*GATE: passed before research, checked again after design: still passing.*

| Principle / gate | Status | How |
|---|---|---|
| I. Lean by default | Pass | No dependency, flag, crate or setting. The existing kind, its validation, masking and encryption are reused. The revision is the newest row of a table that is needed anyway. |
| II. Trait-based extensibility | Pass | Switches are keyed by kind id and nothing branches on one; a new kind gets its switch, page entry and refusals by being registered. One new storage trait, implemented once over both databases. |
| III. Self-contained default | Pass | Works on the default SQLite install, with no new service. |
| IV. Portability | Pass | No platform code. |
| V. Errors and observability | Pass | `VizierError`, `tracing`; a global server's connection error is logged as its fixed reason, never as the raw text. |
| Optional capabilities behind flags | Pass | Not optional: it governs the capabilities present. A build without a kind simply has no switch for it. |
| Roles independent | Pass | Nodes share only storage and the existing `integration_changed` event. |
| Design before UI code | Pass | [Mockup](../../design/mockups/settings-integrations.html) reviewed; parts are built in `design/` with stories, then used. |
| E2E through dummyplug | Pass | [quickstart.md](quickstart.md). |
| Compatibility code tracked in #82 | Pass, none added | New tables and additive API fields only. |
| Lint, comments, commits | Pass | As the repository requires; no workspace `cargo fmt`. |

## Project Structure

### Documentation (this feature)

```text
specs/084-install-integrations/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── http-api.md
│   └── agent-tools.md
├── checklists/requirements.md
└── tasks.md                     # /speckit-tasks
```

### Source Code (repository root)

```text
crates/vizier-core/src/
├── integrations/
│   ├── effective.rs                  # NEW: in_use(), what an agent may use (R3)
│   ├── install.rs                    # NEW: the only writer of switches and global servers (R5)
│   ├── service.rs                    # check_kind refuses while off; set_connection
│   ├── mod.rs                        # agent_status knows turned_off
│   └── kinds/mcp.rs                  # contributes a shared server for a global one
├── agents/
│   ├── mcp/mod.rs                    # shared servers keep fixed reasons (R7)
│   ├── agent/mod.rs, side_chat.rs    # current_tools() at every start of work (R4)
│   └── tools/{self_integrations,metavizier/*}.rs, tools/mod.rs
├── channels/connections.rs           # switches in reconcile; revision check
├── apps/{requirements,functions}.rs, metavizier/mod.rs, usage/mod.rs
├── service/
│   ├── install_integrations.rs       # NEW: views and permission for the Settings pages
│   ├── integrations.rs, triggers.rs  # agent's global servers; turned_off
├── schema/integration.rs
├── storage/
│   ├── install_integration.rs        # NEW: trait
│   ├── sqlite/install_integration.rs # NEW: the one implementation, with tests
│   ├── sqlite/integration.rs         # names across own and global; agent deletion
│   ├── sql/postgres/migrations/0024_install_integrations.sql
│   └── user.rs                       # the permission
├── access.rs, encryption/{fields,migrate}.rs, notifications/text.rs
crates/vizier-http/src/api/v1/{install_integrations,agents/global_servers}.rs   # NEW
crates/vizier-http/tests/install_integrations.rs                                # NEW
crates/vizier-grpc/src/{auth.rs,services/}                                      # the generated operations
crates/vizier-schema/proto/vizier/v1/                                           # UPDATE_PROTO=1

design/src/components/{SettingsNav,ServerRow,Status}/                           # changed
design/src/components/{InstallSwitchRow,UsagePopover}/                          # NEW, with stories

webui/app/
├── routes/settings-{channels,addons,mcp}.tsx                                   # NEW
├── screens/integrations/ServerForm.tsx                                         # moved out of the route, shared
├── screens/settings/SettingsSidebar.tsx, layouts/{SettingsLayout,AppShell}.tsx
├── routes/integrations-{channels,addons,mcp}.tsx                               # turned off, global servers
├── screens/agents/NewAgent.tsx, lib/{access,agentDraft,guidedAbilities,integrations,permissions}.ts
└── api/endpoints/installIntegrations.ts                                        # NEW

docs/src/configuration/{mcp,channels,agents}.md, docs/src/configuration/install-integrations.md (NEW)
docs/src/api-integration/rest-api.md, docs/architecture/{integrations,storage,webui}.md, CLAUDE.md
```

**Structure Decision**: the engine rules go beside the existing integration rules in `vizier-core`; gateways stay thin. Install-wide writes get a file of their own because who may write, and what is recorded, differ from an agent's integrations.

## Delivery

One branch and one pull request, in steps that each build and pass on their own:

1. **Foundation**: tables, storage trait, permission, `in_use`, the revision and `current_tools()`. With no row stored, nothing changes for anyone.
2. **Switches** (Stories 1 and 3): `install.rs`, refusals, channel readers, every caller in R3, API and gRPC.
3. **Global servers** (Story 2): connections, names, fixed reasons, agent tools, API and gRPC.
4. **Design parts**: the changed and new components with stories, checked against the mockup in both themes.
5. **Settings pages** (Stories 1, 2 and 5), then **the agent's pages** and new-agent flow (Story 4).
6. **Docs**, the dummyplug end-to-end tests, and the runs by hand in quickstart section 6.

Step 4 can run beside 2 and 3.

## Risks

| Risk | Handling |
|---|---|
| A reader of an agent's integrations is missed, now or later | the table in R3, a test per caller, and a doc comment on `list_agent_integrations` that points to `in_use` |
| A place where work starts still takes the old tools | `tools` is read only through `current_tools()` or the status and refresh code; quickstart section 1 runs every kind of start |
| A rolling upgrade of a cluster: a node on the old version ignores the switches | the docs say to turn things off once every node is upgraded |
| `UPDATE_PROTO` renumbers fields | the lock file keeps numbers; `proto_in_sync` checks it |

## Complexity Tracking

No violations.
