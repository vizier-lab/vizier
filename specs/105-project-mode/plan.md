# Implementation Plan: Project Mode

**Branch**: `105-project-mode` | **Date**: 2026-12-31 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/105-project-mode/spec.md`

## Summary

A project is a folder on the machine that runs the engine, worked on in chats with one agent. Vizier had this once (specs 040, 041, 054) and removed it in `7e9c4780` (#232) as "experimental and not effective". This plan brings back the parts that were sound (path confinement, file tools, git, worktrees, project skills, mentions) from git history, leaves out the parts that were heavy (language servers, Plan/Build mode), and builds what was missing: a review surface, a permission policy, and specs whose status rests on recorded evidence.

The policy is decided in `vizier-core`, at the one place every tool call of a script passes (`RouterBridge`), by rules and never by a model. Specs stay markdown files in the repository; only evidence is stored in the database.

## Technical Context

**Language/Version**: Rust (workspace edition 2024); TypeScript with React 19 for `webui/` and `design/`

**Primary Dependencies**: those in the tree, plus one new crate: `ignore`, for gitignore-correct walks (research R9). `git` is an optional program on the host.

**Storage**: SQLite and PostgreSQL through `SqlStorage`. The old `project` and `project_worktree` tables are used again; new tables hold trust, grants, approvals, command runs and evidence (`0038_project_mode.sql`). Specs and settings are files in the project.

**Testing**: `cargo test`; `tests/projects_e2e.rs` on dummyplug; vitest and Storybook for the UI; steps in [quickstart.md](quickstart.md)

**Target Platform**: the desktop app on macOS, Linux and Windows; a browser reaches the same projects through web access

**Project Type**: Rust workspace with a web UI and a desktop app

**Performance Goals**: a change made outside shows within 3 seconds; `@` suggestions within 0.5 seconds on 10,000 files; a policy decision adds no noticeable delay and no model call

**Constraints**: missing or broken settings never widen what is allowed; ordinary chats are unchanged; nothing is watched while no project is on screen

**Scale/Scope**: tens of projects, dozens of sessions each, repositories of about 10,000 files; one new screen with three tabs and a side panel

## Constitution Check

| Gate | Result |
|---|---|
| I. Lean | Pass, one new crate justified (R9). No file-watcher, terminal-emulator or shell-parser crate. Old code is restored only where a requirement needs it. |
| II. Traits, no branching on kind | Pass. Project tools are one `TurnToolSource` with a registry; each entry states its action, and the policy reads that. |
| III. Self-contained | Pass. Works without git and without a network. |
| IV. Portability | Pass with a limit: command rules understand POSIX shell lines. On Windows, where the shell is PowerShell, a command not on the person's allow list always asks. |
| V. Errors and logging | Pass. Refusals are data with a `status`; file contents and command output are never logged. |
| Design before UI | [Mockup](mockup-spec-driven.html) reviewed on 2026-12-31. **Still to draw**: the approval card, the trust banner, opening a project, creating a branch or worktree, and the light and dark check. These come before the UI step that needs them. |
| API carries its proto | Planned with each API change, with `api.lock.json`. |
| End to end with dummyplug | [quickstart.md](quickstart.md). Whether an agent proposes a spec at the right moment needs a live model and is marked so. |
| Compatibility tracked | Reusing the old tables and channel changes their entries in #82. |

Checked again after the design: no change.

## Decisions that shape the work

Reasons and alternatives are in [research.md](research.md).

1. **In the engine, not as client tools** (R2). Only the engine can stop an agent's other tools from going around the policy.
2. **Opened on the desktop app only** (R3). Opening a folder on a shared server is left out. A cluster keeps refusing projects.
3. **Tools that reach the host another way are closed in a project chat** (R5): the shell addon's `shell_exec` and `execute_skill_resource`. An MCP server's tools ask.
4. **Settings take effect by content** (R6). A change that widens permissions waits until the person accepts that exact content, however the file was changed.
5. **Proven means a recorded run** (R8) of the check written in the spec, with exit code 0, on files that have not changed since.
6. **Terminal is a command log with an input line** (R10), not a full terminal emulator.
7. **Browser shows the agent's own browser** (R11), the live view that exists, so it is there only in the desktop window.

## Known limit: what the policy cannot promise

FR-021 asks for confirmation of every write outside the project. For Vizier's own file tools this is exact. For a shell command it is not: once `cargo test` or `npm install` is allowed, the code it runs can write anywhere the person can. Rules read the command line, not what the program does.

Keeping that promise needs a sandbox from the operating system: Seatbelt on macOS, Landlock on Linux, nothing equivalent on Windows. It is left out of this plan. Until it exists, the settings documentation and the trust banner say this plainly, and FR-021 should be read as "every write by a file tool, and every command recognised as reaching outside". **The wording of FR-021 needs the author's decision before `/speckit-tasks`.**

## Project Structure

### Documentation (this feature)

```text
specs/105-project-mode/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── mockup-chat-first.html
├── mockup-spec-driven.html
├── contracts/
│   ├── settings.md          # .vizier/settings.json and how an action is decided
│   ├── spec-format.md       # what the Structured view reads, and evidence
│   ├── agent-tools.md
│   └── rest-api.md
└── tasks.md                 # made by /speckit-tasks
```

### Source Code (repository root)

```text
crates/vizier-core/src/
├── projects/                            # restored from 7e9c4780^ unless marked new
│   ├── access.rs, context.rs, path.rs, instructions.rs, ledger.rs
│   ├── mentions.rs, suggest.rs, shell.rs
│   ├── git/{mod,status,worktree}.rs
│   ├── policy/                          # new
│   │   ├── settings.rs                  # read, merge, presets, fail closed
│   │   ├── action.rs                    # what a call would do
│   │   ├── command.rs                   # a shell line into simple commands, or "unclear"
│   │   ├── decide.rs                    # pure: action + settings + grants -> allow | ask | deny
│   │   └── approvals.rs                 # ask, wait, remember
│   ├── specs/{parse,evidence}.rs        # new
│   ├── runs.rs                          # new: recorded commands and their output
│   ├── changes.rs                       # new: looks for outside changes while watched
│   └── tools/                           # the registry, and spec tools (new)
├── agents/tools/python/bridge.rs        # asks the policy before each call
├── agents/tools/mod.rs                  # ToolContext.project; names leave RETIRED_TOOL_NAMES
├── agents/agent/system_prompt/project.rs
├── skill/                               # project scope, and built-in /specify /plan /tasks
├── schema/{project,session}.rs
├── service/projects.rs
├── storage/project.rs, storage/sqlite/project.rs
├── storage/sql/postgres/migrations/0038_project_mode.sql
└── transport/frames.rs                  # approval, run and change frames
crates/vizier-core/tests/projects_e2e.rs
crates/vizier-http/src/api/v1/agents/projects.rs
crates/vizier-grpc/                      # projects service, generated proto
app/src-tauri/src/shell.rs               # folder picker; which folder a window may open
design/src/components/                   # ReviewTabs, SourceView, RequirementRow, ActivityStrip, ApprovalCard; DiffView, FileTree, Composer
webui/app/routes/project.tsx
webui/app/screens/projects/              # workspace, review/, side panel, browser
webui/app/stores/projects.ts
webui/app/lib/{references,projects}.ts   # quotes from files; tabs and activity, pure
docs/                                    # architecture/projects.md, src/configuration/projects.md, feature-map.md
```

**Structure Decision**: the layout Projects had, with `policy/` and `specs/` as modules of their own because they are pure and tested alone. Nothing under `lsp/`, no `propose_plan`, no mode.

## Build order

Each step can be merged and leaves the app working. A project cannot be opened by anyone until step 4, so no step ships an agent with file access and no policy.

1. **Ground**: tables, channel, access, paths, git, and the read tools. No UI.
2. **Policy**: settings, actions, command reading, deciding, trust by content, the closed tools. Tested as a table of cases before any tool that writes exists. (Story 8)
3. **Writing and running**: write, edit and command tools behind the policy; approvals; recorded runs.
4. **Workspace**: opening a project, sessions, Chat, Files, Review with File and Diff, the activity strip. (Stories 1, 2, 4, 11)
5. **Composer**: quotes from files, `@`, project skills, instruction files. (Stories 3, 7, 10)
6. **Git and outside changes**: branch in the header, branches and worktrees, refreshing. (Stories 9, 12)
7. **Specs**: the format, the Structured view, evidence, `/specify`, `/plan`, `/tasks`, the single proposal. (Story 5)
8. **Browser and Terminal tabs.** (Story 6)
9. **Docs, feature map, #82, quickstart.**

**First useful release: steps 1 to 4.** It is worth using on a real repository for a while before step 7, because usefulness is what failed last time.

## Risks

| Risk | What is done |
|---|---|
| It is removed again for being ineffective | The first release is small and used on Vizier itself first. Language servers and modes stay out until someone misses them. |
| A command is read as harmless and is not | Anything not fully understood asks. The table of cases includes chaining, substitution, redirection, `env`, `sh -c`, `git -c` and aliases. |
| An allowed program does harm | Not prevented; see the known limit. Said in the docs and at trust. |
| Another tool goes around the policy | An allow list decides which engine tools a project chat has. A new tool is outside it until someone adds it, and a test holds the list. |
| Approvals become noise | Balanced allows edits and known checks. "Always allow" is offered with the exact rule it adds. |
| Waiting for an approval runs into the tool time limit | The request outlives the call: it stays open, and a later yes starts a turn (R7). |
| Old projects reappear after an update | They are listed as untrusted with the cautious preset, and can be removed. Release notes say so. |
| Evidence goes stale unnoticed | Freshness is worked out on each read from file hashes, never stored as a status. |

## Complexity Tracking

| Violation | Why needed | Simpler alternative rejected because |
|---|---|---|
| New crate `ignore` | Files, search and `@` must follow the project's ignore rules | Nested files, negation and global excludes are hundreds of lines by hand, and `git ls-files` fails without git |
