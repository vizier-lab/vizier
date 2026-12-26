# Tasks: Passing files to subagents and consulted agents

**Input**: Design documents from `/specs/098-delegation-file-sharing/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/delegation-files.md, quickstart.md

**Tests**: Included. The constitution requires dummyplug end-to-end checks for agent-observable
changes, and the ownership rule requires fence tests.

**Organization**: Tasks are grouped by user story. `core/` below means `crates/vizier-core/src/`.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: The user story the task serves

---

## Phase 1: Setup

- [X] T001 Create the matching submodule branches with `just checkout 098-delegation-file-sharing`, then run `just install` from the repository root (the `dummyplug/` and `landing/` submodules are not initialised in this worktree)
- [X] T002 Record a baseline: `cargo test -p vizier-core` and `cargo test -p vizier-core --test dummyplug_e2e` pass and are not skipped (`crates/vizier-core/tests/dummyplug_e2e.rs`)

---

## Phase 2: Foundational (blocks every story)

**Purpose**: The outcome's files on the row, and recording them atomically.

- [X] T003 Add `OutcomeFiles { files, missing }`, `OutcomeFile { filename, mime_type, size }`, `MissingFile { filename, reason }` and `MAX_DELEGATED_FILES = 10` to `core/schema/subagent.rs`; add `outcome_files` to `Subagent` (serde default), and `files`/`files_missing` to `SubagentSummary` (omitted when empty), filled by `summary()` only while `asking` or `answered`; export them from `core/schema/mod.rs` and unit-test which states show them
- [X] T004 [P] Add the SQLite column with `add_column_if_missing(conn, "subagent", "outcome_files", "TEXT")` in `core/storage/sqlite/mod.rs`
- [X] T005 [P] Add `core/storage/sql/postgres/migrations/0035_subagent_files.sql` and register it in `core/storage/sql/postgres/migrate.rs` (check that 0035 is still free)
- [X] T006 [P] In `core/storage/sqlite/session_file.rs`, extract the free-name loop of `add_session_file` into a function that runs on an open transaction under the same `lock_key`; add a variant that keeps and returns an existing record of the conversation with the same `file_id`; leave `add_session_file` behaving as before, and test both
- [X] T007 In `core/storage/subagent.rs`, define the prepared file (`filename`, `mime_type`, `size`, `file_id`) and let `Settled::Answered` and `ask_subagent` carry prepared files plus missing ones (depends on T003)
- [X] T008 In `core/storage/sqlite/subagent.rs`, read and write `outcome_files` (`COLUMNS`, `from_row` treating unreadable JSON as empty, `open_subagents`); in `settle_subagent` and `ask_subagent`, insert the hiring conversation's `session_file` rows and store their final names in the same fenced transaction, only when the state change matched, with the helper's agent as `sender`; broadcast on `session_files` after the commit (depends on T004, T005, T006, T007)
- [X] T009 Update the existing callers and test literals to compile with no files: `core/agents/subagents.rs`, `core/agents/subagents/tests.rs`, `core/recovery_tests.rs`, `core/storage/sqlite/fence_tests.rs` (depends on T008)
- [X] T010 Add storage tests in `core/storage/sqlite/subagent.rs`: a settle with files writes rows and names together; a name clash gives `name (2).ext`; a file already held is kept untouched; a settle that loses to a stop or time-out writes no file; a second settle adds nothing; an ask records its files (depends on T008)
- [X] T011 Extend `core/storage/sqlite/fence_tests.rs`: a stale owner's settle or ask with files is refused and leaves no `session_file` row, for a worker and for a consultation (depends on T009)

**Checkpoint**: Storage can hand files over. Behaviour without files is unchanged.

---

## Phase 3: User Story 1 - Hand files to a helper (Priority: P1) 🎯 MVP

**Goal**: An agent names files when hiring, consulting, replying or following up, and the helper can open them.

**Independent Test**: Hire two workers and name a file for one. That worker lists and reads it, the other lists nothing. Repeat with a consultation.

### Tests for User Story 1

- [X] T012 [P] [US1] Add failing end-to-end tests to `crates/vizier-core/tests/dummyplug_e2e.rs` for quickstart 1 to 3: only the named worker gets the file; a consulted agent gets it with the asking agent as `sender` and the original `file_id`; an unknown name in the second task starts nobody; eleven names are `invalid_input`; `unknown_agent` wins over a file problem

### Implementation for User Story 1

- [X] T013 [US1] Create `core/agents/subagents/files.rs`, declared in `core/agents/subagents.rs`: `resolve(storage, session, names)` drops repeated names, enforces `MAX_DELEGATED_FILES` and reports every unknown name; `record(storage, session, files)` calls `add_session_file` on the helper's conversation and returns the `VizierAttachment`s (`Local("/api/v1/files/<file_id>")`) for the request
- [X] T014 [US1] Add `Refusal::UnknownFiles` with status `unknown_file` and the names in `files` to `core/agents/subagents.rs`, as in `contracts/delegation-files.md`; more than 10 files is `invalid_input`
- [X] T015 [US1] Carry resolved files through `Target`, `spawn`, `consult` and `open_group` in `core/agents/subagents.rs`: after `open_subagents`, record each row's files in `worker_session()` and set the attachments on `first_request`; a failed record settles that row as `Failed` with the reason (depends on T013)
- [X] T016 [US1] Do the same in `reply`, `reply_consultation` and `reply_in` in `core/agents/subagents.rs`: check the state, resolve, change state, record, send (depends on T015)
- [X] T017 [P] [US1] Add optional `files` to `SpawnTask` and `ReplyArgs` in `core/agents/tools/subagents.rs`, resolving every task's names before starting any; say in the descriptions that a worker sees only the files named (depends on T014, T016)
- [X] T018 [P] [US1] Add optional `files` to `ConsultEntry` and `ReplyArgs` in `core/agents/tools/consultations.rs`, checking access before files on consult and on reply; say in the descriptions that people who may read the consulted agent's consultations can see the files (depends on T014, T016)
- [X] T019 [US1] Add engine tests to `core/agents/subagents/tests.rs`: a reply and a follow-up carry files; a reply in the wrong state records nothing; a file cleared by the sender afterwards is still held by the helper; the same file goes to several helpers (depends on T016)
- [X] T020 [US1] Make T012 pass, and confirm in the same tests that the helper's request ends with the `# Attached Files` block and its history shows the attachment (`crates/vizier-core/tests/dummyplug_e2e.rs`)

**Checkpoint**: Story 1 works alone and can ship.

---

## Phase 4: User Story 2 - Get files back with the answer (Priority: P1)

**Goal**: Files a helper attaches to its answer arrive in the delegator's conversation and are named in the result.

**Independent Test**: A helper creates a file and attaches it. The delegator's wait names it, and the delegator can attach it to its own reply.

### Tests for User Story 2

- [X] T021 [P] [US2] Add failing end-to-end tests to `crates/vizier-core/tests/dummyplug_e2e.rs` for quickstart 4: a wait names the file; a clash arrives as `name (2).ext`; an unwaited answer is delivered once with its files line; an artifact arrives as a session file without appearing in the delegator's artifacts; a stopped helper returns nothing

### Implementation for User Story 2

- [X] T022 [US2] Add `prepare(...)` to `core/agents/subagents/files.rs`: a `Local` upload is looked up by `file_id` in the helper's conversation; anything else, such as an artifact, is read with `send_file_resolve` and stored with `send_file_upload`; each failure becomes a `MissingFile` with a plain reason
- [X] T023 [US2] Give `TurnEnd::Replied` the reply's attachments; pass `res.attachments` from `core/agents/process.rs`; in `Subagents::turn_ended` in `core/agents/subagents.rs`, prepare them only when the row is `running`, then settle (depends on T022)
- [X] T024 [US2] Add the two files lines from `contracts/delegation-files.md` to `render_update` in `core/agents/subagents.rs`, for answers and questions, with tests for both headings and for no files
- [X] T025 [P] [US2] In `core/agents/tools/session_files/send_attachment.rs`, share the queueing between both send tools and refuse an eleventh file in a worker's or consultee's conversation; other conversations keep no limit; test both
- [X] T026 [P] [US2] Say in `core/agents/agent/system_prompt/worker.rs` and `core/agents/agent/system_prompt/consultation.rs` that files are returned by attaching them with `send_session_file` or `send_attachment`, and that naming one in the text does not send it; update their tests
- [X] T027 [P] [US2] Say in the hire, consult, wait and get descriptions in `core/agents/tools/subagents.rs` and `core/agents/tools/consultations.rs` that returned files are in `files` and already in this conversation (depends on T017, T018)
- [X] T028 [US2] Add tests to `core/agents/subagents/tests.rs`: a file that cannot be prepared still lets the text arrive and is listed as missing; a failed or timed-out helper returns no file (depends on T023)
- [X] T029 [US2] Add a restart test to `core/recovery_tests.rs`: an answer with a file settled before a restart is delivered once, with one copy of the file (depends on T023, T024)
- [X] T030 [US2] Make T021 pass (`crates/vizier-core/tests/dummyplug_e2e.rs`)

**Checkpoint**: Files travel both ways.

---

## Phase 5: User Story 3 - Send a file with a question (Priority: P3)

**Goal**: A blocked helper can include files with its question.

**Independent Test**: A worker asks naming one file. The delegator's asking summary lists it and the file can be read before replying.

- [X] T031 [P] [US3] Add a failing end-to-end test to `crates/vizier-core/tests/dummyplug_e2e.rs` for quickstart 5: ask with a file, read it, reply with another
- [X] T032 [US3] Extend `Subagents::ask` in `core/agents/subagents.rs`: resolve the named files in the helper's conversation, add those queued in `ctx.pending_attachments`, count both towards the limit, prepare, and pass them to `ask_subagent`; empty the queue only after the question is recorded (depends on T013, T022)
- [X] T033 [US3] Add optional `files` to `AskArgs` in `core/agents/tools/subagents.rs` and `core/agents/tools/consultations.rs`; an unknown name or too many files stays an error so the turn does not end (depends on T032)
- [X] T034 [US3] Test in `core/agents/subagents/tests.rs` that queued files go with the question, a refused question keeps the queue, and the next answer's files replace the question's; make T031 pass (depends on T033)

**Checkpoint**: All stories work.

---

## Phase 6: Polish & Cross-Cutting Concerns

- [X] T035 Regenerate the API: `UPDATE_PROTO=1 cargo test -p vizier-grpc --test proto_in_sync`, committing the `.proto` files with `field-numbers.lock`; then `just openapi` against a running server for `webui/app/api/schema.d.ts`; `proto_in_sync` and `every_operation_served` pass
- [X] T036 [P] Update `docs/architecture/tools.md` and `docs/architecture/consultations.md` (shared blobs, files recorded in the settle transaction, the `files` fields); check whether the subagent row in `docs/feature-map.md` needs `subagents/files.rs`
- [X] T037 [P] Update `docs/src/configuration/agents.md` and `docs/src/configuration/consultations.md`: files can be sent and returned, the limit of 10, and who can see a file sent to a consulted agent
- [X] T038 Add the `subagent.outcome_files` SQLite column to the checklist in issue #82, after the user agrees to the edit; put `(#82)` beside the call in `core/storage/sqlite/mod.rs`
- [X] T039 Lint hygiene: `cargo clippy --workspace --all-targets` and clippy in `app/` report zero warnings, `just web-check` passes, only new lines are formatted, and no comment cites a spec or task id
- [X] T040 Run the full `cargo test --workspace`, and the PostgreSQL storage tests as the job in `.github/workflows/ci.yml` does
- [X] T041 Walk `specs/098-delegation-file-sharing/quickstart.md` on a running binary, including section 6 (upgrade a database made by `master`, restart before delivery) and section 7 (lifetimes)

---

## Dependencies & Execution Order

- **Setup → Foundational → stories → Polish.**
- **Foundational**: T003 → T007 → T008 → T009 → T011, with T010 after T008. T004, T005 and T006 can run beside T003, and must be done before T008.
- **US1** needs only Phase 2.
- **US2** needs only Phase 2 for the engine, but T022 adds to the file T013 creates, and T027 edits descriptions T017 and T018 change. Building US2 first means creating that file in T022.
- **US3** needs T013 and T022. Its end-to-end test also replies with a file, which is US1.
- **T035** follows the last change to `SubagentSummary`, which is T003, so it can run any time after Phase 2.

`core/agents/subagents.rs` is edited by T014 to T016, T023, T024 and T032, and `dummyplug_e2e.rs` by T012, T021 and T031. Do not run those side by side across stories.

## Parallel Examples

```text
Phase 2:  T004 (SQLite column) | T005 (PostgreSQL migration) | T006 (free-name helper)
US1:      T017 (subagent tools) | T018 (consultation tools), after T016
US2:      T025 (send tools' limit) | T026 (prompts) | T022 then T023 (engine)
Polish:   T036 (architecture docs) | T037 (user docs)
```

## Implementation Strategy

1. **MVP**: Phases 1 to 3. Agents can send files to helpers. Files attached to answers are still lost, as today.
2. **Recommended first release**: add Phase 4. Both P1 stories together give the full round trip and end the silent loss.
3. **Then** Phase 5, and Phase 6 before the pull request.

Commit after each task or logical group in conventional-commit format, for example
`feat(subagents): hand session files to workers and consulted agents`.
