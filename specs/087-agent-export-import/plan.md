# Implementation Plan: Export and Import Agents

**Branch**: `087-agent-export-import` | **Date**: 2026-12-19 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/087-agent-export-import/spec.md`

## Summary

An agent is saved to a **Vizierfile** (YAML: its definition and the names of what it needs) or a **`.vz`** (a zip of a Vizierfile, a checksummed manifest and the chosen parts: memories, learning journal, artifacts, chat history). Keys never travel: integration settings go through the kind's own `Secret` field listing, the one that encryption and redaction already use.

Import is the existing Custom page, opened from the rail's + dialog and filled in from the file by a server-side **inspect** call. Create sends the file again with the person's choices. Core then:

1. stages every per-agent row under the new ID while no agent of that ID exists, with schedules and triggers off;
2. creates the agent through `AgentsClient::create`, which builds before it persists, so a refused key fails cleanly;
3. turns on what the person kept on.

On any failure it purges through the existing delete path. Nothing is kept on the server between the two calls.

One service module (`service/agent_file.rs`) does every check. The HTTP routes, the CLI and the desktop app all go through it.

## Technical Context

**Language/Version**: Rust (edition and toolchain as the workspace), TypeScript/React for `design/` and `webui/`

**Primary Dependencies**: all already in the tree: `zip` (deflate), `serde_yaml`, `sha2`, `tempfile`, `axum` multipart (`vizier-http`), `tauri-plugin-dialog`, `tauri-plugin-single-instance`. No new crate.

**Storage**: no new table. One new channel kind, `Imported`, holds brought-in conversations. Staging writes through the existing storage traits: `MemoryStorage`, `IntegrationStorage` via `integrations/service.rs`, `SecretStorage`, `TaskStorage`, `TriggerStorage`, artifact storage and blobs, `HistoryStorage`/`SessionStorage`, and learning. Two storage calls are new:

- a `BundleMemoryStore` method that writes every bundle of an agent that doesn't exist yet, `core` included, with `RevisionTrigger::Import` and without passages;
- a call that turns on a set of tasks and triggers.

Both backends go through the `Dialect` boundary.

**Testing**: `cargo test --workspace`, and `cargo test -p vizier-core --no-default-features` with the flags the code touches. Vitest for `design/` and `webui/` (`just web-check`). End to end: the dummyplug steps in [quickstart.md](quickstart.md), and `agent_file_*` tests in `tests/dummyplug_e2e.rs`.

**Target Platform**: the server binary (Linux, macOS, Windows, musl), the desktop app (Windows, macOS, Linux), and the WebUI in browsers

**Project Type**: engine library, web service, CLI, desktop app and web front end, in one workspace

**Performance Goals**: a damaged file is refused within 5 s for 100 MB (SC-006), by hashing each zip entry as a stream with no unpacking to disk. Export streams, so the response starts before the archive is complete.

**Constraints**:

- No key, token or secret value in any file (SC-003).
- All or nothing (SC-004).
- An export never pauses the agent.
- No server state between inspect and create.
- Zip-bomb and path-traversal guards when reading.
- The import body limit is 8 GiB, spooled to a temp file and never held in memory whole.

**Scale/Scope**: agents with thousands of memories and a few GB of artifacts. Four HTTP routes, two CLI subcommands, one Config section, one dialog, one rail row, an import mode for the Custom page, and five new design components.

## Constitution Check

*GATE: must pass before Phase 0 research. Checked again after Phase 1 design.*

| Rule | Status | How |
|---|---|---|
| I. Lean by default | Pass | No new crate, table, flag or trait: one module for the format and one service module. The server holds nothing between calls. Encrypted secrets, server-side staging and export jobs are left out. |
| II. Trait-based extensibility | Pass | Nothing branches on integration kind. Secret stripping and the set-up forms come from each kind's own field listing. Parts are one enum, with one writer and one reader per part held in a table, not in scattered `match`es. A new kind needs no change here. |
| III. Self-contained default | Pass | Works on SQLite and local blobs. PostgreSQL and S3 work through the same storage traits. Nothing is fetched from the network. |
| IV. Portability | Pass | Zip entry names always use `/`. Paths are checked for `..`, `\`, drive letters and absolute names. The desktop file association is one code path on all three operating systems. |
| V. Unified errors and observability | Pass | `crate::Result`/`ServiceError`, `tracing` only. The CLI's terminal output is user-facing. |
| Design before UI code | Pass | The mockup is approved: `design/mockups/agent-export-import.html`. Components go in `design/` with stories before `webui/` uses them. |
| E2E through dummyplug | Pass | [quickstart.md](quickstart.md) scripts every story, and `tests/dummyplug_e2e.rs` holds the automated versions. |
| Feature flags | Pass | Not needed: export and import are core. The `subapp` feature isn't touched, and apps aren't exported. |
| Lint hygiene, comments, conventional commits | Pass | As usual. No `cargo fmt` on the workspace. |
| CLAUDE.md: agent seam | Pass | The service reaches agents only through `AgentsClient` (create, delete) and storage, never a running agent's memory. |
| CLAUDE.md: authorization in core | Pass | Every check is in `service/agent_file.rs`, through `access.rs`. Handlers only parse. |
| CLAUDE.md: integrations through `integrations/service.rs` | Pass | Imported integrations are created through it. What a kind allows is asked through `integrations/effective.rs`. |
| CLAUDE.md: time | Pass | `written_at` is written through `time::stored`. No `Utc::now`. |
| CLAUDE.md: side chats leave no trace, scheduled framing | Not affected | No change to `agent_process` or to how scheduled runs are framed. |
| CLAUDE.md: reflections | Pass | Imported conversations are written as read to the end, so importing them starts no wave of reflections. An imported journal entry counts as reviewed only if it was reviewed on the old install. |
| CLAUDE.md: WebUI transport seam, dismissal, tokens | Pass | New calls only in `api/transport/`. `ExportDialog` is built on `Dialog`. No new color token. |
| Compatibility code (#82) | Pass | No migration. Reading older formats will be noted in #82 once a second format exists. |

**Post-design check**: still passing. The one gap worth recording is under Complexity Tracking.

## Project Structure

### Documentation (this feature)

```text
specs/087-agent-export-import/
├── spec.md
├── plan.md              # this file
├── research.md          # R1–R12
├── data-model.md
├── quickstart.md        # dummyplug checks per story
├── contracts/
│   ├── file-format.md   # Vizierfile + .vz, format 1
│   ├── http.md          # four routes
│   ├── cli.md           # vizier agent export / import
│   └── webui.md         # components and what each reuses
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/vizier-core/src/
├── agent_file/                 # new: the format, no service or access logic
│   ├── mod.rs                  # Part, ExportRequest, ImportPlan, ImportChoices
│   ├── vizierfile.rs           # Vizierfile types, lenient reading, unknown-key collection
│   ├── manifest.rs             # Manifest, checksums
│   ├── archive.rs              # zip/folder reader and writer, path and size guards
│   ├── strip.rs                # settings minus the kind's Secret paths
│   ├── export.rs               # agent → Vizierfile + parts (consistent snapshot)
│   ├── inspect.rs              # file → ImportPlan (requirements, left out, notes)
│   └── import.rs               # stage → create → activate, purge on failure
├── service/agent_file.rs       # new: access checks, reservation, entry points
├── storage/memory_bundle.rs    # + import_agent_documents (all bundles, no passages)
├── storage/{task,trigger}.rs   # + activate_imported
├── schema/…                    # + VizierChannelId::Imported, retention Whole
└── schema/commands.rs          # + CommandRequest::AgentExport / AgentImport

crates/vizier-http/src/api/v1/agent_file.rs   # new: four routes, multipart, streaming
crates/vizier/src/cli/agent.rs                # + export / import subcommands
app/src-tauri/                                # fileAssociations, open-file → WebUI event
design/src/components/
├── Shell/RailCreateDialog.tsx                # + Import agent row
└── Agents/{ExportDialog,ImportFileSection,RequirementRow,LeftOutNote}.tsx  (+ stories)
webui/app/
├── api/transport/                            # export/import calls
├── lib/importDraft.ts                        # new
├── lib/createAgent.ts                        # import variant of useCreate
├── screens/shell/ShellRail.tsx               # onImport
├── screens/agents/NewAgent.tsx, routes/agent-new.tsx   # import mode
└── routes/agent-config.tsx                   # Export section
tests/dummyplug_e2e.rs                        # agent_file_* cases
tests/agent_file_secrets.rs                   # no marker leaks, every kind
docs/architecture/agents.md                   # a short "Export and import" note
docs/src/                                     # user page: moving an agent
```

**Structure decision**: The format lives in `vizier-core/src/agent_file/`, with no access logic, so it can be tested on bytes alone. Who may do what lives in `service/agent_file.rs`, beside `service/agents.rs`, and reuses the checks that `create` there makes. HTTP, CLI and desktop are thin callers. UI pieces are built in `design/` first, per DESIGN.md and the constitution.

## Order of work

1. **Format** (`agent_file/` without import): types, reader and writer, guards and stripping, with unit tests on bytes. The secret-marker test across every kind lands here.
2. **Export**: the service, the two GET routes and `vizier agent export`. Quickstart 1–3.
3. **Inspect**: the service, the route and `vizier agent import --dry-run`. Quickstart 4.
4. **Import**: the storage additions, staging, create, activation and purge, the route, and the CLI for real. Quickstart 5–8. This is the riskiest step, so it gets purge tests for each kind of failure: during staging, at build, and at activation.
5. **design/**: the five components, with stories in both themes.
6. **webui/**: the transport calls, the rail row, import mode on Custom, the Config section, and `useCreate`.
7. **Desktop**: the file association and the open-file event. Quickstart 10 on all three operating systems.
8. **Docs**: the architecture note and the user page, then the round trip (quickstart 9).

## Complexity Tracking

| Gap | Why accepted | Simpler alternative rejected because |
|---|---|---|
| The ID reservation during an import is in-process only. If two gateways of one Fleet import under the same ID at the same moment, both stage, the second create is refused, and its purge can remove rows the first one staged. | The window is one staging pass, and it needs two people choosing the same new ID at the same moment. `handle_create` still refuses the second agent row. Purge deletes by agent ID, so the first import then fails visibly with "wasn't imported" instead of being corrupted silently. | A storage reservation row with expiry adds a table and a cleanup rule for a race that a single-node install (the default, and the desktop) can't have. Revisit if Fleet gateways become common. |
| The file is uploaded twice (inspect, then create). | It keeps the server stateless between the two calls (R4). | Server-side staging needs storage, expiry and cleanup. |
