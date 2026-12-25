# Implementation Plan: Export and import, item by item

**Branch**: `093-export-import-polish` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/093-export-import-polish/spec.md`

## Summary

Export gets a page with four steps where each connection, schedule and trigger is picked. The picks go to a new `POST` on the export path; core builds the file from exactly those items or refuses. A Vizierfile saved by itself names its connections and nothing more, and a `.vz` keeps their ordinary settings when asked to.

Import gets a page that opens as soon as a file is picked. It shows bytes sent, then the check, then Choose, Set up and Review. Core learns to tell which ordinary fields a connection still misses, since a Vizierfile no longer brings them.

The file format, the database and the all-or-nothing import don't change.

## Technical Context

**Language/Version**: Rust (workspace toolchain); TypeScript, React 19, React Router 7, Tailwind 4 in `design/` and `webui/`

**Primary Dependencies**: all in the tree. No new crate or package

**Storage**: none new. Reads through `IntegrationStorage`, `TaskStorage`, `TriggerStorage`

**Testing**: `cargo test --workspace`, the same in `app/`, `just web-check`, design stories in both themes; end-to-end: dummyplug steps in [quickstart.md](quickstart.md) and `tests/dummyplug_e2e.rs`

**Target Platform**: the server binary, the desktop app (macOS, Windows, Linux), browsers

**Project Type**: engine library, web service, CLI, desktop app and web front end in one workspace

**Performance Goals**: import page within 1 s of picking a file; progress at most 2 s old; lists of 100 items per group

**Constraints**: no secret in any file; no setting in a bare Vizierfile; files up to 8 GiB, never held in memory by the web client; older files still import; older and newer CLI and daemon still talk

**Scale/Scope**: one new route, four summary fields, two pages, three new design components, two removed

No open questions remain; see [research.md](research.md).

## Constitution Check

| Rule | Status | How |
|---|---|---|
| I. Lean by default | Pass | No crate, table, flag or stored job. Two components go away. |
| II. Trait-based extensibility | Pass | What a connection needs comes from its kind's `listing`, `missing` and `validate`. Nothing in core branches on a kind. The page picks `ServerForm` by family, as Connections does. |
| III. Self-contained default | Pass | Nothing external. |
| IV. Portability | Pass | The desktop change is one code path on all systems. |
| V. Errors and observability | Pass | `ServiceError` with codes; `tracing` only. |
| Design before UI code | Pass | Export: [mockup](mockup/export.html), shown over several rounds; on 2026-12-25 the maintainer asked to complete everything, which is taken as approval. Import: [mockup](mockup/import.html), redrawn in the export page's look before any of its code. It hasn't had a review of its own, and the pull request says so. |
| End to end through dummyplug | Pass | Quickstart, with an automated case. |
| Feature flags | Not affected | Export and import are core. |
| Lint, comments, commits | Pass | As usual; no `cargo fmt` on the workspace. |
| Authorization in core | Pass | `exportable` guards the summary's items and the new route. |
| Integrations through `integrations/service.rs` | Pass | Import still creates them there. |
| Transport seam | Pass | `XMLHttpRequest` stays in `api/transport/`, and the boundary test now bans it elsewhere. |
| Time, fencing, side chats, reflections | Not affected | |
| Compatibility code (#82) | Pass | None added. Reading bare and full requirements is one path. |

**After design**: unchanged.

## Project Structure

### Documentation (this feature)

```text
specs/093-export-import-polish/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/{http,file-and-cli,webui}.md
├── mockup/
├── checklists/requirements.md
└── tasks.md            # /speckit-tasks
```

### Source Code (repository root)

```text
crates/vizier-core/src/
├── agent_file/mod.rs            # Pick, ExportChoice, file type, ExportItem
├── agent_file/export.rs         # picks, bare requirements, missing items, summary items
├── agent_file/inspect.rs        # what a connection still misses
├── agent_file/import.rs         # typed settings
└── service/agent_file.rs        # summary, export, decide, command-line answers
crates/vizier-http/src/api/v1/agents/{agent_file,mod}.rs   # POST export
crates/vizier-http/src/lib.rs    # API_VERSION; then the lock
crates/vizier-schema/proto/, crates/vizier-grpc/src/services/agents.rs
crates/vizier/src/cli/agent_file.rs   # help text, any field in --integration
app/src-tauri/src/{backend/*,ipc,desktop,shell}.rs   # save_file with a body

design/src/components/
├── FilterTabs/, Shell/{ContextSidebar,AgentMenu,RailAgentMenu}
├── PickSection/, StepBar/, FileProgress/      # new
└── ExportDialog/, ImportFileSection/          # removed

webui/app/
├── api/transport/{common,http,tauri}.ts, boundary.test.ts
├── api/endpoints/agentFile.ts, api/schema.d.ts
├── routes.ts, routes/agent-export.tsx, routes/agent-import.tsx   # new pages
├── routes/agent-config.tsx, routes/agent-new.tsx                 # dialog and import mode out
├── screens/agents/export/, screens/agents/import/                # the steps
├── screens/agents/{openImport.ts,ImportSections.tsx}             # replaced
├── lib/{exportChoice,importDraft,createAgent}.ts
└── layouts/useAppActions.ts

docs/feature-map.md, docs/architecture/agents.md,
docs/src/getting-started/moving-an-agent.md, DESIGN.md (steps as tabs)
```

**Structure Decision**: the split of spec 087 stays: the format in `agent_file/`, who may do what in `service/agent_file.rs`, thin callers around them. Each page is a route plus a folder of steps, and rules about choices are plain functions in `lib/` so they can be tested without a page.

## Order of work

1. **Core export**: `Pick`, the file type, bare requirements, missing items, summary items. Marker tests over every kind come first.
2. **Core import**: what is missing, typed settings, `validate` in `decide()`. This must land with step 1: a bare Vizierfile can't be imported without it.
3. **HTTP, gRPC, CLI**: the `POST`, API version, lock, proto, help text.
4. **Transport**: progress, cancel, `saveFile` with a body, the desktop's side.
5. **Export page**, once its mockup is approved: design components, page, menu entries, dialog removed.
6. **Import page**, once its mockup is approved: Upload first, which alone delivers story 2, then Choose, Set up, Review.
7. **Docs and the full quickstart**, on the web and in the desktop app.

Steps 1 and 2 together, and 4, can go in parallel. Step 5 needs 3 and 4; step 6 needs 2, 4 and the components of 5.

## Risks

| Risk | Handling |
|---|---|
| A key typed into an MCP server's arguments or address travels in a `.vz` with settings (as today) | Research R14: the page says to check; bare Vizierfiles no longer carry it |
| The desktop app needs a server with at least its own API version | Existing rule. After this, an updated app asks an older server to be updated; note it in the release |
| Stricter checks refuse an older file that used to import with an incomplete connection | The page asks for the field, or the connection can be left out; tested with a file from before this feature |
| Removing import mode from Custom breaks Custom | Its existing tests stay; the shared settings fields don't change |

## Complexity Tracking

No violations to justify.
