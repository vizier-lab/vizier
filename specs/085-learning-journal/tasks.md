# Tasks: Learning Journal and Single-stage Dreaming

**Input**: Design documents from `specs/085-learning-journal/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md), [mockup](../../design/mockups/learning-page.html)

**Tests**: included. SC-003 and SC-004 are claims about *every* step and *every* case, which only tests can hold, and the constitution requires the dummyplug steps in quickstart.md. Test names contain `learning`, so the commands in quickstart.md select them.

**Organization**: by user story. Rn refers to a decision in research.md; like FR and task ids, it never goes into code comments.

**Order**: Stories 4 and 2 come before Story 1. They are small, need no foundation, and the instructions of the other stories name `memory_edit`.

**Paths**: `core/` stands for `crates/vizier-core/src/`, `http/` for `crates/vizier-http/`, `grpc/` for `crates/vizier-grpc/`.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1–US5 from spec.md

---

## Phase 1: Setup

- [X] T001 Create the branch `085-learning-journal` in `dummyplug/` and `landing/` with `just checkout 085-learning-journal`. Uncommitted work in either stays where it is
- [X] T002 Build and test the untouched branch once (`cargo test -p vizier-core memory`, `cargo test -p vizier-core dream`, `just web-check`), so a later failure is known to be new. Check free space on C: first when building in WSL

---

## Phase 2: User Story 4 - The agent changes one line of a memory (P2)

**Goal**: `memory_edit` replaces one piece of text and leaves the rest.

**Independent test**: change one fact in a long memory; only that text differs in its history. Change the text from elsewhere first; the edit is refused.

- [X] T003 [US4] In `core/storage/memory_bundle.rs`, let `write_memory_inner` take either a whole body or an edit (`old_text`, `new_text`), and resolve the edit inside its transaction, after the document is loaded under the agent lock. Title and tags stay. Give each refusal its own error: no such memory, empty text, not found, found n times. Expose it as `edit_memory` beside `write_memory`, also through `core/storage/memory.rs` (R8) (FR-026, FR-027, FR-029)
- [X] T004 [US4] Tests for T003 in `core/storage/memory_bundle.rs`: text that occurs once; each refusal leaves document, version, links and passages as they were; the size limit; links added and removed by an edit; a body changed by someone else between reading and editing; `core/soul` may be edited
- [X] T005 [US4] Add the `memory_edit` tool in `core/agents/tools/vector_memory/mod.rs` with the inputs and messages of [contracts/agent-tools.md](contracts/agent-tools.md), category `Memory`. Register it in `BaseTools::new()`, add it to `DREAM_TOOL_NAMES` and to the `every_tool_is_in_its_category` table in `core/agents/tools/mod.rs` (FR-028)
- [X] T006 [P] [US4] Handle `memory_edit` wherever `memory_write` is known by name: `core/custom_tools/calls.rs`, `core/custom_tools/run.rs`, `core/utils/mod.rs`, `core/agents/agent/system_prompt/identity.rs`, `webui/app/lib/toolCategories.ts` and the wording of activity rows in `webui/app/lib/trail.ts`, with their tests
- [X] T007 [P] [US4] Add the dummyplug steps of quickstart.md §1 to `crates/vizier-core/tests/dummyplug_e2e.rs`

**Checkpoint**: an agent can edit one line of any of its memories.

---

## Phase 3: User Story 2 - A correction sticks at once (P1)

**Goal**: the agent saves corrections and "remember this" before its turn ends.

**Independent test**: with reflection and dreaming off, correct an agent and ask it to remember something; a new chat knows both.

- [X] T008 [US2] In `core/agents/agent/system_prompt/boot.rs`, add the four instructions of [contracts/agent-tools.md](contracts/agent-tools.md) ("In every chat") to the Memory section, without repeating what "Where things go" already says. Update the prompt tests (FR-001, FR-002)
- [ ] T009 [US2] Run the three (M) steps of quickstart.md §2 against a live model and adjust the wording of T008 until they hold. Record the model and the outcome in `specs/085-learning-journal/quickstart.md`

**Checkpoint**: Stories 4 and 2 work, and could ship on their own.

---

## Phase 4: Foundational for learning (blocks Stories 1, 3 and 5)

**Purpose**: types, tables, storage and settings. Nothing reflects yet, and nothing changes for anyone.

- [X] T010 Add `VizierChannelId::Reflection(Box<VizierSession>)` with the slug `REFLECTION__{chat slug}` in `core/schema/session.rs`, and go through every place that names `Dream`: `is_non_user_channel` in `core/storage/history.rs`, `SlugKind` and links in `core/usage/mod.rs`, `core/consultations/access.rs`, `core/agents/tools/sessions/access.rs`, `core/agents/subagents.rs`, `core/agents/detached/mod.rs`, `core/agents/tools/triggers/mod.rs`, `core/artifacts/mod.rs`, `core/agents/agent/system_prompt/scheduled_run.rs`. Add `VizierChannelId::reflects()`, true only for WebUI, app, Discord, Telegram and WhatsApp (R10). Tests: the slug round-trips, a reflection appears in no conversation list, and `reflects()` is checked for every variant
- [X] T011 [P] Append `UsageActivity::Reflection` ("Reflection") in `core/schema/usage.rs` and map the new channel to it. Update the count and the tests in `core/usage/mod.rs` and `core/storage/sqlite/usage.rs` (FR-033)
- [X] T012 [P] Add `RevisionTrigger::Reflection` and `RevisionOrigin.reflection` in `core/schema/revision.rs`, set by `from_session` from the new channel and its topic. Add `CustomToolActor::Reflection { reflection_id }` in `core/storage/custom_tool.rs`, stored in the existing actor columns by `core/storage/sqlite/custom_tool.rs`. Round-trip tests (FR-018)
- [X] T013 [P] Create `core/schema/learning.rs`: `LearningEntry`, `LearningChange`, `LearningProgress`, `ChangeKind`, `ChangeAction` (data-model.md)
- [X] T014 Create the three tables and their indexes: `init_learning_schema` in `core/storage/sqlite/mod.rs`, and `core/storage/sql/postgres/migrations/0025_learning_journal.sql` registered in `core/storage/sql/postgres/migrate.rs`. Update the tests that name the newest migration
- [X] T015 Declare `LearningStorage` in `core/storage/learning.rs` and delegate it from `VizierStorage`: next due time, due chats (longest waiting first), make due, claim, finish (entry and progress in one transaction), fail, release, release all left running, record a change, changes of a reflection, entries (page, one, unreviewed before a time, count unreviewed), mark reviewed, entry of a version
- [X] T016 Implement it once over `Dialect` in `core/storage/sqlite/learning.rs`. Claim, finish, fail and release call `check_fence` on the agent; mark reviewed calls it on `control`. Finishing keeps a `due_at` that a turn set meanwhile, and sets it to now when part of the chat is left. Tests for every row of the table in R2 and every arrow of the diagram in data-model.md (FR-007, FR-008)
- [X] T017 One test per fenced write of T016 in `core/storage/sqlite/fence_tests.rs` (FR-009)
- [X] T018 Let `finish_turn` in `core/storage/turn.rs` and `core/storage/sqlite/turn.rs` take an optional due time, and write it in its transaction. Pass `None` from every caller for now. Test that both are written or neither
- [X] T019 Delete a chat's progress row in `delete_session` in `core/storage/sqlite/session.rs`, keeping its entries, and all rows and `learning_since` of an agent in `delete_agent_data` in `core/storage/sqlite/agent.rs`. Tests for both (FR-019)
- [X] T020 [P] Add `AgentConfig.reflection_enabled: Option<bool>` in `core/schema/agent.rs` with `reflects()` that falls back to `dream_enabled`. Carry it through create (on when left out), update, patch and get in `core/service/agents.rs` and `core/service/agent_patch.rs`, and through `core/agents/tools/metavizier/agents.rs`. A save stores the resolved value. Fix the literals the compiler reports. Tests: each way of creating, and turning dreams off keeps reflection on (FR-030, FR-031)
- [X] T021 [P] Add `ReflectionConfig { max_per_agent: 1, max_per_node: 10 }` in `core/config/mod.rs`, refuse a value below 1, and add both to `RunOverrides`. Read `VIZIER_REFLECTION_MAX_PER_AGENT` and `VIZIER_REFLECTION_MAX_PER_NODE` in `crates/vizier/src/cli/run.rs`, where an empty one counts as not given and a wrong one is named in the error. Set both to 1 in `app/src-tauri/src/engine.rs`. Tests for the default, the file, the variable over the file, wrong values, and the app's config (FR-008a)
- [X] T022 Rename `DREAM_TOOL_NAMES` to `LEARNING_TOOL_NAMES` and `dream_may_call` to `learning_may_call` in `core/agents/tools/mod.rs`. Add `ToolContext::in_learning()` (a dream or a reflection) and use it where `in_dream()` stands for the limited tools. Test that a script in a reflection reaches exactly the list (R5, FR-013)

**Checkpoint**: `cargo test -p vizier-core` passes, and no behavior changed.

---

## Phase 5: User Story 1 - The agent learns from a chat soon after it ends (P1) 🎯 MVP

**Goal**: a background reflection after a quiet chat or a checkpoint, saved at once, with a journal entry.

**Independent test**: with dreaming off, teach an agent something and leave the chat alone; the memory and an entry exist, a new chat uses it, and the first chat has no checkpoint.

### Tests

- [X] T023 [P] [US1] In `dummyplug/src/protocol.mjs`, answer a reflection or a dream with the newest fenced `on_reflection` or `on_dream` block, or with `Nothing to record.` ([contract](contracts/agent-tools.md#dummyplug-addition)), with tests in `dummyplug/test/`. Add the section to `specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`. Every existing script must behave as before
- [X] T024 [US1] Add the Story 1 steps marked (T) in quickstart.md §3 to `crates/vizier-core/tests/dummyplug_e2e.rs`, with a short quiet period. Include the one that compares the context of a chat with and without a reflection (SC-004) and the one that stops at each step of a reflection (SC-003) (FR-005)

### What to reflect on

- [X] T025 [P] [US1] Create `core/learning/mod.rs`: the constants (3 minutes, 30 seconds, 10 seconds, retry delays, 3 attempts), and the pure rules of R2 for the next due time after each outcome. Make the quiet period changeable for tests only. Unit tests
- [X] T026 [US1] In `core/learning/mod.rs`, choose the stretch (R3): rows after `reflected_seq` or `learning_since`, up to the first checkpoint or the newest row, with the conversation since the checkpoint before it and its handover. Nothing to do when the agent did not take part (FR-014). Add the query by `seq` to `core/storage/history.rs` and `core/storage/sqlite/history.rs`. Tests: first reflection, second one, one and two checkpoints inside the stretch, two rows in one millisecond, only silently read messages
- [X] T027 [P] [US1] Create `core/learning/prompt.rs`: the instruction of [contracts/agent-tools.md](contracts/agent-tools.md) ("Reflection") with the marker and, on a retry, what was already changed; and the reader of the two closing lists. Tests for replies with both lists, one, none, other headings and text around them (FR-007a, FR-010 to FR-012)
- [X] T028 [US1] Create `core/learning/changes.rs` and record each change under its reflection id: memories in the transaction of `core/storage/memory_bundle.rs`, functions in that of `core/storage/sqlite/custom_tool.rs`, skills and tasks right after their save in `core/agents/tools/skill/` and `core/agents/tools/scheduler/`. Outside a reflection nothing is recorded. Tests for each kind and for delete (FR-016)

### Running it

- [X] T029 [US1] In `core/agents/agent/mod.rs`, split the dream's tool loop (`dream_prompt`) so a reflection can use it, and add `reflect(stretch, instruction)`: system prompts, tool definitions, pruning and history exactly as the chat's next turn (share the code of `core/agents/agent/side_chat.rs`), then the instruction, with the agent's chat model. Test that the prompt up to the instruction equals the one a side chat of that chat would send (R4)
- [X] T030 [US1] In `core/agents/process.rs`, pass the due time to `finish_turn` when a turn the agent took part in ends in a chat that `reflects()` and reflection is on, and make the chat due now after every saved checkpoint: the automatic one in `core/agents/agent/mod.rs`, `/checkpoint` and `/lobotomy`. Silent reads, side chats and commands do not count. Tests for each (FR-003, FR-004)
- [X] T031 [US1] In the loop of `core/agents/process.rs`, add the wake-up: one `next_due`, read at startup, moved earlier on a save, read again after each check. Add a `reflections` JoinSet beside `side_chats`, the limits per agent and per node (a semaphore in `core/dependencies.rs`), and the check of R2 in its order. Tests with a paused clock: an idle agent makes no query, a busy chat waits, background work waits, an unanswered question does not, the limits hold, the longest waiting goes first (FR-006, FR-008a)
- [X] T032 [US1] Write the task itself in `core/learning/mod.rs`: claim, build, run, read the lists, save the entry and the progress together. No entry without a change or a statement (FR-015). Tell a rate limit from other failures through `core/llm/`. Pass values through the secret redactor before they reach an entry. Tests for every row of the table in R6, three failures, four rate limits, and a crash between the memory and the entry
- [X] T033 [US1] Release reflections left running when the agent starts, in `core/recovery.rs`, and on a drain or stop, in `core/agents/process.rs`. A drain does not wait for them. Tests for a restart and a move to another node (FR-008)
- [X] T034 [US1] Set `learning_since` in `core/dependencies.rs` at the first start: the agent's last dream, or now; and make chats active since then due. Set it to now whenever reflection is turned on, in `core/service/agents.rs`. A failure is logged and tried again at the next start, and never blocks it. Tests with the three agents of quickstart.md §6 (FR-035)
- [X] T035 [P] [US1] Log when a chat has waited longer than 10 minutes, with how many wait and the name of the setting, at most once an hour, in `core/learning/mod.rs`. Add a span for a reflection whose content stays behind `capture_content()`
- [ ] T036 [US1] Run the (M) step of quickstart.md §3 against a live model and adjust the instruction of T027. Measure how long a reflection takes and how much of its prompt came from the cache, and replace the assumed 30 seconds in `specs/085-learning-journal/research.md`

**Checkpoint**: agents learn after each chat. Not to be released without Phase 6, since today's dream would extract the same chats again.

---

## Phase 6: User Story 3 - A dream tidies up what was learned (P2)

**Goal**: one stage that starts from unreviewed entries.

**Independent test**: two overlapping memories from reflections, one changed by hand; after a dream one correct memory remains with the manual change, and the entries are reviewed.

### Tests

- [X] T037 [P] [US3] Add the Story 3 steps marked (T) in quickstart.md §4 to `crates/vizier-core/tests/dummyplug_e2e.rs`, and update the dream tests already there

### Implementation

- [X] T038 [US3] Add `DreamStage::Review`, `DreamStatus::Reviewing` and `DreamJournalEntry.failed` in `core/schema/session.rs` and `core/schema/dream_journal.rs`. Let `cycle_state` and `assemble_cycles` read old and new cycles. Tests with stored entries of both kinds (FR-034)
- [X] T039 [P] [US3] Write the dream's instruction in `core/scheduler/dream/prompts.rs` ([contract](contracts/agent-tools.md), "Dream") and remove the two old ones (FR-021, FR-022)
- [X] T040 [US3] Rewrite the cycle in `core/scheduler/dream/mod.rs` (R7): entries written before it began, in batches of 40 entries or 24,000 characters, oldest first; mark a batch reviewed when its turn answers; stop at the first failure and save a failed journal entry. With nothing unreviewed, move the schedule's anchor and end without a model call. Remove `pre_check_sessions`, `extraction_source`, `dream_since` and what only they used. Tests for each rule (FR-020 to FR-024)
- [X] T041 [US3] Simplify `dream_chat` in `core/agents/agent/mod.rs` and the dream turns in `core/agents/process.rs` to the one stage. `save_dream_entry` records the model the dream really used
- [X] T042 [US3] Replace `core/agents/tools/dream_journal/` with `read_learning_journal`, offered only in dreams, and put the two old names in `RETIRED_TOOL_NAMES` in `core/agents/tools/mod.rs`
- [X] T043 [US3] "Dream now" and `/dream` answer "There is nothing new to review" without starting: `core/service/dream.rs`, the command in `core/agents/process.rs`, and the notification in `core/notifications/`. Tests for both ways (FR-025)

**Checkpoint**: Stories 1 to 4 work without any UI change. Reflection and dreams can be released together.

---

## Phase 7: User Story 5 - I can see what my agent learned (P3)

**Goal**: the Learning page, the two settings, and the links between memories and entries.

**Independent test**: after some reflections and a dream, open the page, follow its links, and reach the same entry from a memory's history. Turn each setting off and check that only that part stops.

### API

- [X] T044 [US5] Write `core/service/learning.rs`: reflections and dreams in one page with a time cursor, one entry, the cost of each. Reading needs `AgentAction::EditConfig`. For each entry, ask the existing topic rules whether the reader may open the chat, and send `chat: null` if not or if it is gone. Tests for an owner, a manager, a Chat-preset person, a hidden chat and a deleted one that look the same (FR-032)
- [X] T045 [P] [US5] Change the dream status and add `unreviewed` in `core/service/dream.rs`, and take `last_dream` from the newest journal entry. Update `core/service/overview.rs`
- [X] T046 [P] [US5] Add `learning_entry_id` and the trigger `reflection` to memory history in `core/service/memory.rs` and function history in `core/service/custom_tools.rs` (FR-032b)
- [X] T047 [US5] Add `GET /learning` and `/learning/{entry_id}` in `http/src/api/v1/agents/learning.rs` with OpenAPI types, and update `http/src/api/v1/agents/dream.rs`. Tests in `http/tests/learning.rs` and the conformance group in `http/tests/conformance/groups/tasks.rs`
- [X] T048 [US5] Add the same operations to gRPC in `grpc/src/services/`, and regenerate with `UPDATE_PROTO=1 cargo test -p vizier-grpc --test proto_in_sync`. Regenerate `webui/app/api/schema.d.ts`

### Design parts

- [X] T049 [P] [US5] Build `JournalEntryRow` in `design/src/components/JournalEntryRow/` as in the mockup: lesson up to two lines, chat or moon below, opens in place; stories for a lesson, several lessons, only noticed, a dream, running, failed and no chat, in both themes. Export it from `design/src/index.ts`
- [X] T050 [P] [US5] Put Learning in the place of Dreams in `design/src/components/Shell/ContextSidebar.tsx`, with the `notebook-pen` icon. Write the two-line exception into `DESIGN.md`

### Pages

- [X] T051 [US5] Write `webui/app/api/endpoints/learning.ts` and `webui/app/lib/learning.ts` (days, the line about waiting entries, day summaries, change words "New", "Updated" and "Removed") with tests (FR-017)
- [X] T052 [US5] Write `webui/app/routes/agent-learning.tsx` as in the mockup: every state in its bar, "Show all" over 12 entries, "Show older", following a running dream, `?entry=` and `?cycle=`. Replace `agent-dream.tsx` in `webui/app/routes.ts` with a redirect that keeps `cycle`. Update `webui/app/screens/shell/pages.ts`, `AgentSidebar.tsx`, `webui/app/lib/access.ts`, the desktop route list in `app/src-tauri/src/desktop.rs`, and the links in `core/notifications/text.rs` and `core/usage/mod.rs` (FR-032a)
- [X] T053 [P] [US5] Split the dream row in `webui/app/screens/agents/settings/Abilities.tsx` into "Learn from each chat" and "Tidy its memory in dreams", with the note when only dreams are on. Carry the field through `webui/app/lib/{agentForm,agentDraft,agentChanges,guidedAbilities}.ts` and `webui/app/screens/agents/guided/ModelPage.tsx`, with tests
- [X] T054 [P] [US5] Show "After a chat" and "See what it learned" in the history of a memory and a function: `webui/app/lib/revisions.ts`, `webui/app/screens/memory/MemoryDocument.tsx`, `webui/app/lib/functions.ts`, `webui/app/routes/function.tsx`, with tests
- [X] T055 [P] [US5] Show Reflection as an activity of its own in `webui/app/lib/usage.ts` and `webui/app/lib/overview.ts`, with tests
- [X] T056 [US5] Remove `NightStrip` and `DreamJournalEntry` from `design/src/components/` and what only they used in `webui/app/lib/dreams.ts`. `just web-check` passes with no new `lint:tokens` finding
- [X] T057 [US5] Compare the page and the settings with the mockup at 1280, 1000 and 375 px, light and dark, and do the (H) steps of quickstart.md §5

**Checkpoint**: all five stories work.

---

## Phase 8: Docs and the runs by hand

- [X] T058 [P] Update the user docs: `docs/src/configuration/{agents,memory,usage,main-config}.md`, `docs/src/fleet/guide.md` (the two variables, no total for a cluster, upgrade every node before dreams are due) and `docs/src/api-integration/rest-api.md`. Update the copies in `landing/` the way that repository does
- [X] T059 [P] Update `docs/architecture/{agents,scheduler,tools,storage}.md` and the rules in `CLAUDE.md` that name `DREAM_TOOL_NAMES`
- [ ] T060 Add four entries to the checklist of issue #82: the `reflection_enabled` fallback, the first `learning_since`, the old dream stages, the `/dream` redirect. Ask before writing to GitHub
- [ ] T061 Do quickstart.md §6: the upgrade on SQLite and on PostgreSQL, and the two-node cluster. Include PostgreSQL runs of the storage tests
- [X] T062 Clippy without warnings in both Cargo workspaces, `cargo test --workspace`, `cargo test -p vizier --no-default-features --features role-worker`, `cargo test -p vizier-core --no-default-features`, `just web-check`. No `cargo fmt`
- [X] T063 Read the whole diff once for spec ids in comments, dead code left from the old dream, and text that people read

---

## Dependencies

```text
Phase 1 ──> Phase 2 (US4) ──> Phase 3 (US2)
                  └─────────> Phase 4 ──> Phase 5 (US1) ──> Phase 6 (US3) ──> Phase 7 (US5) ──> Phase 8
```

- **US2** needs `memory_edit` only because its instructions name it.
- **US3** needs entries to review, so it needs US1. They are released together.
- **US5**: the design parts (T049, T050) and the settings (T053) can start once Phase 4 is done. The rest needs US1 and US3.
- Within Phase 4: T014 → T015 → T016 → T017; T018 and T019 need T014; T022 needs T010.
- Within Phase 5: T025 → T026, T027 → T032; T028 and T029 → T032; T030 and T031 need T025; T033 and T034 need T031.

## Parallel examples

```text
Phase 4: T011, T012, T013, T020, T021 together, after T010
Phase 5: T023, T025 and T027 together; T035 beside T033 and T034
Phase 7: T045, T046, T049, T050 together; then T053, T054 and T055 together
```

Two tasks that touch `core/agents/process.rs`, `core/agents/agent/mod.rs` or `core/agents/tools/mod.rs` never run at once.

## Implementation strategy

1. **Phases 2 and 3**: small, and useful on their own.
2. **Phases 4 to 6**: the new way of learning. This is the smallest release that replaces today's dreams.
3. **Phase 7**: seeing it.
4. **Phase 8** before the pull request.

Each phase builds and passes its tests before the next one starts.
