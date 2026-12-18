# Implementation Plan: Learning Journal and Single-stage Dreaming

**Branch**: `085-learning-journal` | **Date**: 2026-12-17 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/085-learning-journal/spec.md`

## Summary

An agent reflects on a chat three minutes after it goes quiet, or at a checkpoint. It saves what it learned and writes a learning journal entry. Dreams become one stage that reviews those entries.

Reflection runs inside the agent's own process, as a background task beside its turns: one at a time in the app, configurable on a server (R1). A stored row per chat says how far it was reflected on and when it is next due, so restarts and several nodes are safe. The agent sleeps until the next one is due (R2). The model gets the chat's own prompt plus one instruction, so the provider can reuse its cache (R4), and the limited tools dreams have today (R5). The engine writes the journal entry, with links from the changes it recorded itself (R6). A dream reviews unreviewed entries in batches and marks a batch only when it succeeds (R7). `memory_edit` goes through the existing memory write path (R8).

## Technical Context

**Language/Version**: Rust 2024 edition; TypeScript and React 19 in `webui/` and `design/`; JavaScript in `dummyplug/`.

**Primary Dependencies**: none added.

**Storage**: three new tables, in SQLite's idempotent schema and PostgreSQL migration `0025_learning_journal`. No existing column changes and no data migration.

**Testing**: `cargo test` with the scripted model (storage, fences, agent process, dream, API); vitest and Storybook; end to end through dummyplug, see [quickstart.md](quickstart.md); a few sample conversations with a live model for the instructions.

**Target Platform**: every current server and desktop target; no platform-specific code.

**Project Type**: Rust workspace (engine library, gateways, binary, desktop app) with a WebUI.

**Performance Goals**: a lesson is usable within 10 minutes of a chat going quiet (SC-001); one more statement in the transaction that finishes a turn; no queries from an idle agent; about 120 chats an hour per agent by default, more if the server allows more at once (R1).

**Constraints**: a reflection never delays a turn or a checkpoint and never writes to the chat; no more reflections at once than the limits in R1; nothing runs for an agent that has reflection off.

**Scale/Scope**: 5 stories, 39 requirements; 3 tables, 2 new endpoints, 2 new tools, 2 retired tools, 1 page replaced.

## Constitution Check

*GATE: passed before research, checked again after design: still passing.*

| Principle / gate | Status | How |
|---|---|---|
| I. Lean by default | Pass | No dependency, flag or crate. One new setting on the agent, and two in the server's config file. The dream's extraction stage, its checkpoints and two prompts are removed. |
| II. Trait-based extensibility | Pass | One new storage trait, implemented once over both databases. Tools register as usual. |
| III. Self-contained default | Pass | Works on the default SQLite install. |
| IV. Portability | Pass | No platform code. |
| V. Errors and observability | Pass | `VizierError`, `tracing`; spans never hold content outside `capture_content()`. |
| Optional capabilities behind flags | Pass | Core behavior with a setting, as dreaming is. |
| Roles independent | Pass | Reflection runs where the agent runs; dreams keep their place on the control role. They share only storage. |
| Design before UI code | Pass | [Mockup](../../design/mockups/learning-page.html) approved on 2026-12-17; parts are built in `design/` with stories, then used. |
| E2E through dummyplug | Pass | [quickstart.md](quickstart.md), with one addition to the protocol (R12). |
| Compatibility code tracked in #82 | Planned | Four entries: the `reflection_enabled` fallback, the first `learning_since`, the old dream stages, the `/dream` redirect. |
| Submodule branches | Planned | `dummyplug` and `landing` get this branch name before implementation. |
| Lint, comments, commits | Pass | As the repository requires; no workspace `cargo fmt`. |

## Project Structure

### Documentation (this feature)

```text
specs/085-learning-journal/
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
├── learning/                             # NEW
│   ├── mod.rs                            # when a chat is due, quiet or finished (R2, R3)
│   ├── prompt.rs                         # the instruction, the marker, reading the two lists
│   └── changes.rs                        # recording what a reflection changed (R6)
├── agents/
│   ├── process.rs                        # the wake-up, the tasks beside turns, due after turns and checkpoints
│   ├── agent/{mod,side_chat}.rs          # shared prompt prefix; the dream's tool loop, also for reflection
│   ├── agent/system_prompt/boot.rs       # save corrections in the turn; prefer memory_edit
│   └── tools/
│       ├── mod.rs                        # LEARNING_TOOL_NAMES, in_learning, retired names
│       ├── vector_memory/mod.rs          # memory_edit
│       └── dream_journal.rs              # becomes read_learning_journal
├── scheduler/dream/{mod,prompts}.rs      # one stage over unreviewed entries (R7)
├── service/{learning (NEW), dream, agents, agent_patch, overview}.rs
├── schema/{learning (NEW), session, revision, usage, dream_journal, agent, custom_tool}.rs
├── storage/
│   ├── learning.rs                       # NEW: trait
│   ├── sqlite/learning.rs                # NEW: the one implementation, with tests
│   ├── sqlite/{session,agent,turn,fence_tests}.rs  # finish_turn also saves when a chat is due
│   ├── memory_bundle.rs                  # whole body or edit, in one write path (R8)
│   └── sql/postgres/migrations/0025_learning_journal.sql
├── config/mod.rs                         # ReflectionConfig and its overrides (R1)
├── usage/mod.rs, notifications/text.rs, dependencies.rs
crates/vizier/src/cli/run.rs              # the two environment variables
app/src-tauri/src/engine.rs               # one at a time
crates/vizier-http/src/api/v1/agents/{learning (NEW), dream}.rs
crates/vizier-grpc/, crates/vizier-schema/proto/vizier/v1/    # new operations; UPDATE_PROTO=1
dummyplug/src/protocol.mjs                                    # on_reflection, on_dream

design/mockups/learning-page.html                             # NEW, approved
design/src/components/JournalEntryRow/                        # NEW, with stories
design/src/components/{NightStrip,DreamJournalEntry}/         # removed, nothing uses them any more
DESIGN.md                                                     # rows that may take two lines

webui/app/
├── routes/agent-learning.tsx                                 # replaces agent-dream.tsx; redirect
├── lib/{learning (NEW), dreams, revisions, usage, agentForm, access, toolCategories}.ts
├── api/endpoints/learning.ts                                 # NEW
└── screens/agents/settings/Abilities.tsx, screens/shell/{AgentSidebar.tsx,pages.ts}

docs/src/configuration/{agents,memory,usage,main-config}.md, docs/src/fleet/guide.md, docs/src/api-integration/rest-api.md
docs/architecture/{agents,scheduler,tools,storage}.md, CLAUDE.md
```

**Structure Decision**: what decides when and what to reflect on lives in a module of its own, `learning`, free of the agent loop so it can be tested alone. `process.rs` only calls it.

## Delivery

One branch and one pull request, in steps that each build and pass on their own:

1. **Memory editing** (Story 4): `memory_edit`. Useful alone.
2. **Corrections in the chat** (Story 2): the instructions in `boot.rs`.
3. **Reflection** (Story 1): tables, channel, progress, the task, the journal entry, change links, the setting, the upgrade.
4. **Dreaming** (Story 3): one stage, the retired tools, status and cycle states.
5. **The Learning page and the setting** (Story 5): API, design parts, page, the two settings, history links, redirect.
6. **Docs**, the dummyplug addition and end-to-end tests, and the runs by hand.

Steps 3 and 4 must ship together: without reflection, the new dream has nothing to review.

## Risks

| Risk | Handling |
|---|---|
| Cost: every chat with something new costs one more run | off for existing agents that never dreamed; the prompt cache; shown apart in usage |
| More chats go quiet than the limits allow | the longest waiting goes first and nothing is lost; the log says how many wait and which setting to raise |
| Reflections use up the provider's rate limit that chats need | the limit per node; a refused reflection waits 5 minutes |
| A model saves too much | search first, edit before create, the list of what to leave out; sample conversations; dreams tidy up |
| Agents that dream today lose learning if reflection is turned off | the settings say so (Story 5, scenario 5) |
| A reflection and a turn of the same chat change one memory at once | each write is one locked transaction, and an edit whose text changed is refused |
| An agent that only runs tasks or triggers no longer dreams, so it learns nothing from their results (R7) | accepted for the first version and said in the docs |
| A new channel kind is missed in a place that lists them | exhaustive matches, and a test that a reflection appears in no conversation list |
| A rolling upgrade of a cluster: an old node cannot read the new channel or stage | the docs say to upgrade every node before dreams are due |
| `GET /dream/status` changes shape | marked as breaking in the changelog; the only known reader is the WebUI |
