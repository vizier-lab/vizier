# Implementation Plan: Project Mode

**Branch**: `105-project-mode` | **Date**: 2026-12-31 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/105-project-mode/spec.md`

## Summary

Project Mode is a **client-side, desktop-app-only** feature (`app/src-tauri/src/projects/`), following the exact same architecture as **Apps** (`docs/architecture/apps.md`), the **Desktop Browser**, and **Companion Mode**:

- **The engine (`vizier-core`) knows nothing about projects.** No new server tables and no Fleet cluster conflicts. Auto adds one route, which reviews an action of any client tool and does not mention projects ([contract](contracts/action-review.md)).
- **Everything runs locally in the desktop app** (`app/src-tauri/src/projects/`): local folder access, file tree & diffs, git/worktrees, `.vizier/settings.json` deterministic policy enforcement, approvals, recorded command runs, spec parsing & evidence, and external edit sync.
- **Agents reach a project only through client tools** (`project_*`, category `project`), declared by the desktop window and marked `device: { label, remote: true }` so **This computer**, **server accounts**, and **Remote Mode** (borrowing this computer's project tools from another device) all work identically.
- **Conversations** use the existing WebUI side-channel convention (`vizier-webui-project-<id>`), reusing Vizier's existing chat history, streaming, quote-reply (`replying_to`), and notifications without engine changes.

## Technical Context

**Language/Version**: Rust (Tauri desktop workspace `app/src-tauri`, edition 2024); TypeScript with React 19 for `webui/` and `design/`

**Primary Dependencies**: Those already in `app/src-tauri/Cargo.toml` (`rusqlite` bundled, `tokio`, `serde`, `sha2`, `similar`), plus one new crate in `app/src-tauri`: `ignore` for gitignore-correct walks (research R9). `git` is an optional program on the host.

**Storage**: Desktop app local SQLite (`{data dir}/projects/{account key}/projects.sqlite`), mirroring `app/src-tauri/src/apps/`. Holds opened projects, worktrees, trust snapshots, approvals, command runs, and requirement evidence. Specs and `.vizier/settings.json` stay as files in the project folder.

**Testing**: `just app-test` (`cargo test` in `app/src-tauri`), `just web-check` (vitest + token lint + typecheck), Storybook for `design/`, and end-to-end `dummyplug` agent tests in `app/src-tauri/tests/projects.rs` (same pattern as `app/src-tauri/tests/apps.rs`) following [quickstart.md](quickstart.md).

**Target Platform**: Desktop app (macOS, Linux, Windows). Compatible with **Remote Mode** so a person's other devices can chat with an agent that borrows this computer's project tools while the desktop window hosts the conversation.

**Project Type**: Tauri desktop app (`app/src-tauri/`) + embedded WebUI (`webui/`, `design/`).

**Performance Goals**: External file/git changes reflected within 3 seconds; `@` suggestions within 0.5 seconds on 10,000 files; deterministic policy evaluation adds no noticeable delay and zero model calls; a review under `auto` ends within 20 seconds or asks the person.

**Constraints**: Missing or invalid `.vizier/settings.json` fails closed to `cautious`; ordinary chats and server-only builds are untouched; nothing is watched while no project is open; all project client tools honour Remote Mode's `borrower` and `revoke` guarantees.

**Scale/Scope**: Tens of projects per account, dozens of sessions each, repositories of ~10,000 files; one new workspace screen with three tabs (`Chat | Review | Browser`) and a right side panel (`Spec | Files | Terminal`).

## Constitution Check

| Gate | Result |
|---|---|
| I. Lean | Pass. One new crate (`ignore`) in `app/src-tauri` justified (R9). Auto adds one service function in `vizier-core` with its route in `vizier-http` and `vizier-grpc`; the rest changes none of them. |
| II. Traits, no branching on kind | Pass. Project client tools are registered in one table in `app/src-tauri/src/projects/tools/` where each entry declares its policy action; the policy engine reads that table, never branching on tool names. |
| III. Self-contained | Pass. Works without git and without external services; local SQLite in the desktop app. |
| IV. Portability | Pass with a limit: shell command rules parse POSIX shell lines; on Windows (PowerShell), commands not matching `commands.test` or an exact `shell` rule always ask. |
| V. Errors and logging | Pass. Tool refusals return structured `status` JSON, never uncaught errors; file contents and command outputs are never logged. |
| Design before UI | Pass. Single source-of-truth [Mockup](mockup.html) covers the workspace, approval card, settings card, answers above the composer, open-project dialog, and branch/worktree dialog in light and dark themes. |
| API carries its proto | Applies to `action-review` only: proto, field numbers and gRPC handler in the same commit. Project routes are local desktop IPC (`/projects/…` answered by `app/src-tauri/src/shell.rs`, same as `/apps/…`). |
| End to end with dummyplug | [quickstart.md](quickstart.md) and `app/src-tauri/tests/projects.rs` (a `dummyplug` agent driving local project client tools, including Remote Mode lending). |
| Apps & Remote Mode rules | Pass. Lives in `app/src-tauri/src/projects/`, never in `vizier-core`; tools carry `device: { label, remote: true }` and obey `borrower` / `revoke`. |

## Decisions that shape the work

Reasons and alternatives are in [research.md](research.md).

1. **Client-side & desktop-app-only, compatible with Remote Mode** (R2). Lives in `app/src-tauri/src/projects/` like `apps/`, `browser/`, and `companion/`. Works identically for This computer and server accounts, and lends cleanly over Remote Mode (`device.remote: true`).
2. **Deterministic policy engine in the desktop app** (R4). Every `project_*` client tool call passes through `app/src-tauri/src/projects/policy/` before touching disk or spawning a process. Under `auto`, what it would ask goes to a reviewer model first (R15); in every other preset no model is involved.
3. **Settings take effect by content** (R6). A change to `.vizier/settings.json` that widens permissions waits until the person accepts that exact SHA-256, whether changed by git pull, another editor, or the agent.
4. **Proven means a recorded run** (R8) of the check written in the spec, with exit code 0, on files unchanged since (or explicit user confirmation for non-command checks).
5. **Terminal is a command log with an input line** (R10), not a full PTY emulator.
6. **Browser tab reuses the desktop app's agent browser** (R11) (`app/src-tauri/src/browser/`) with live screencast, input replay, and DevTools selection quoting.
7. **Auto reviews only what the rules leave open** (R15). The engine makes the call and reads the person's words itself; the app decides what is reviewed. No answer means the person is asked. Auto is not a sandbox, and the workspace says so where it is chosen.

## Known limit: what the policy cannot promise

FR-021 asks for confirmation of every write outside the project. For `project_write_file` and `project_edit_file` this is exact (path canonicalization). For `project_run_command` it is not: once `cargo test` or `npm install` is allowed, the program it runs can write anywhere the OS user can. Rules inspect the command line, not OS syscalls. Until an OS sandbox (Seatbelt/Landlock) is added, the settings card and docs state this plainly.

## Project Structure

### Documentation (this feature)

```text
specs/105-project-mode/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── mockup.html
├── contracts/
│   ├── action-review.md     # Auto: what the reviewer sees and answers
│   ├── settings.md          # .vizier/settings.json and deterministic policy rules
│   ├── spec-format.md       # Structured view parser and evidence rules
│   ├── agent-tools.md       # project_* client tools & Remote Mode lending
│   └── rest-api.md          # Local desktop IPC routes (/projects/…) & events
└── tasks.md                 # made by /speckit-tasks
```

### Source Code (repository root)

```text
app/src-tauri/src/
├── projects/                            # new: client-side project host (same pattern as apps/)
│   ├── mod.rs, store.rs, routes.rs      # local SQLite store & /projects/* IPC routes
│   ├── path.rs, instructions.rs, ledger.rs, skills.rs
│   ├── mentions.rs, suggest.rs, runs.rs, changes.rs
│   ├── git/{mod,status,worktree}.rs     # adapted from 7e9c4780^
│   ├── policy/                          # deterministic policy engine
│   │   ├── settings.rs                  # parse, merge, presets, fail-closed, trust-by-SHA256
│   │   ├── action.rs, command.rs, decide.rs, approvals.rs
│   ├── specs/{parse,evidence}.rs        # markdown spec parser & hash-checked provenance
│   └── tools/                           # project_* client tool declarations & dispatch
├── shell.rs                             # route /projects/* locally (like /apps/*), folder picker
└── tests/projects.rs                    # dummyplug e2e (local + Remote Mode lending)
design/src/components/                   # ReviewTabs, SourceView, RequirementRow, ActivityStrip, AnswerDock, ApprovalCard, SettingsCard; DiffView, FileTree, Composer
webui/app/
├── routes/project.tsx
├── lib/clientTools/project.ts           # registers project_* with device: { label, remote: true }
├── lib/{references,projects}.ts         # file/browser quotes, tabs, activity strip
├── stores/projects.ts
└── screens/projects/                    # Workspace, Review/, SidePanel (Spec/Files/Terminal), Browser, Dialogs
docs/                                    # architecture/projects.md, src/configuration/projects.md, feature-map.md
```

**Structure Decision**: Mirrors `app/src-tauri/src/apps/` so the engine stays clean, server accounts work out of the box, and Remote Mode lends project tools automatically via `device.remote: true`.

## Build order

Each step can be merged and leaves the app working.

1. **Local store & path/git foundation** in `app/src-tauri/src/projects/` (SQLite, path confinement, `ignore` walker, git status/diff/branches/worktrees).
2. **Deterministic policy engine** (`policy/`: settings, presets, command parser, trust-by-SHA256, approvals) with full table-driven tests before any write/command tool is wired. (Story 8)
3. **Client tools & Remote Mode** (`project_*` tools declared with `device: { label, remote: true }`, recorded runs, `client_context` injection for branch/preset/instructions/skills).
4. **Workspace UI** (`design/` components with stories first, then `webui/`: open project, sessions, `Chat | Review | Browser`, `Files`, `File | Diff`, live activity strip + Dismiss, approval and settings cards, answered from any tab). (Stories 1, 2, 4, 11)
5. **Composer** (quote-reply from Review/Browser, `@` mentions, `/` project skills + built-in `/specify`, `/plan`, `/tasks`, active `AGENTS.md`). (Stories 3, 7, 10)
6. **Git & external edit sync** (branch header, branch/worktree dialog, live refresh). (Stories 9, 12)
7. **Specs & provenance** (parser, `Structured | Markdown`, evidence attachment & staleness, single spec proposal). (Story 5)
8. **Browser & Terminal tabs** (reuse desktop agent browser + command log/runner). (Story 6)
9. **Docs, feature map, quickstart & dummyplug e2e.**
10. **Auto** (Story 13): the engine's review call, `review` in the policy, then the workspace. Can be merged on its own; the other presets do not change.

## Complexity Tracking

| Violation | Why needed | Simpler alternative rejected because |
|---|---|---|
| New crate `ignore` in `app/src-tauri` | Files, search, and `@` suggestions must follow `.gitignore` rules | Hand-rolling nested `.gitignore`/negation/global excludes is error-prone, and `git ls-files` fails outside git repos |
