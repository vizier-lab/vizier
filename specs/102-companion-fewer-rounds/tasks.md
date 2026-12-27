# Tasks: Companion Mode, Fewer Rounds

**Input**: Design documents from `/specs/102-companion-fewer-rounds/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: included. The constitution asks for end-to-end checks of agent-observable changes, and Companion's rules are pinned by `companion/tests.rs`.

**Order**: story 2 comes before story 1, because the list reports changes with story 2's code. Story 4 depends on nothing else.

**Paths**: `companion/` means `app/src-tauri/src/companion/`.

## Phase 1: Setup and baseline

**Purpose**: numbers from today's build. They can't be taken once the code changes.

- [ ] T001 Run `just install`, then `cargo test --manifest-path app/Cargo.toml companion` and `just web-check`, to confirm a clean start **Open: `just install` and the checks passed, but only with the changes already in place.**
- [ ] T002 Write the four baseline tasks (A to D of quickstart section 1) with exact prompts, the model to use, and how rounds, calls, failures and time are read (counts, times and error codes only) in `specs/102-companion-fewer-rounds/measurements.md`. Needs the person: they choose the model and programs **Open: written; the model and programs for the real windows are the person's choice.**
- [ ] T003 Run each task three times on today's build with a live model and record the results in `specs/102-companion-fewer-rounds/measurements.md`. Needs the person at the screen **Open: needs the person at the screen. A trial on a made-up desktop is in measurements.md.**
- [ ] T004 From the error codes of failed `look` calls, write down why they fail in `specs/102-companion-fewer-rounds/research.md` (R11). Add a task here if one has a small fix **Open: needs T003.**

**Checkpoint**: a baseline to compare with.

---

## Phase 2: Foundational

**Purpose**: work stops on screen when a call is cancelled (FR-007), and one shared way to do a step. Blocks stories 1 to 3.

- [X] T005 Tests in `companion/tests.rs`: cancelling a call withdraws its open question and does nothing on screen; it ends a borrowed step midway and gives the mouse back; the session isn't halted, so the next call works; an unknown id does nothing
- [X] T006 Add running calls to `companion/mod.rs`: id to a cancelled mark, removed when the call returns, and `Companion::cancel(id)`, which sets the mark, withdraws that call's question and takes the `acting` lock before it returns. Pass the call through `call`, `act`, `input`, `ask_step`, `wait` and `lend` in `companion/tools.rs`, and check its mark wherever `check_open` is checked (new code `cancelled`)
- [X] T007 In `companion/commands.rs`, give `companion_call` a `call_id` and add `companion_cancel` (island only, off the async threads as `companion_stop` is). Register it beside `companion_call` in both lists of `app/src-tauri/src/shell.rs`
- [X] T008 [P] Tests: an aborted signal cancels the app's call, in `webui/app/lib/clientTools/computer.test.ts`; a closed socket aborts the conversation's running calls except deferrable ones, in a new `webui/app/lib/clientTools/running.test.ts`
- [X] T009 Pass `ctx.callId` and cancel on `ctx.signal` in `webui/app/lib/clientTools/computer.ts`; add `cancel` and the call id to the companion part of `webui/app/api/transport/common.ts` and `webui/app/api/transport/tauri.ts`
- [X] T010 In `webui/app/lib/clientTools/running.ts`, note whether a call is deferrable and add `cancelCalls(topic)` for those that aren't. Call it when the conversation's socket goes down or is closed, from `webui/app/stores/connection.ts` or `webui/app/stores/turns.ts`
- [X] T011 Split `act` in `companion/tools.rs` into finding the control, checking and asking, and doing it, without changing behaviour, so a list can reuse the last two. All existing `companion/tests.rs` still pass

**Checkpoint**: Stop, "Send now", a timeout and a lost connection all end work on screen.

---

## Phase 3: User Story 2 - See what changed (Priority: P2)

**Goal**: every action returns what changed, ready to act on.

**Independent Test**: press a button that opens a dialog, then act on a control in it using only the result.

- [X] T012 [P] [US2] Unit tests in a new `companion/changes.rs`: added, removed and changed lines; equal readings with different ids give no change; a changed value shows the old one; passwords never show a value; the limits (60 lines, 4,000 characters) hold and are said; large readings finish quickly
- [X] T013 [P] [US2] Let the made-up desktop change after an action (controls that appear, change or go, at once or after some readings, with new ids each reading as on macOS) in `companion/platform/fake.rs`
- [X] T014 [US2] Implement the comparison in `companion/changes.rs`: compare what `outline::describe` says and the depth, never ids; trim what is equal at both ends, then match sequences, with a cheaper comparison above a size limit; give refs to added and changed controls through `Session::remember`
- [X] T015 [US2] Tests in `companion/tests.rs`: `act` and `input` return `changes`; a dialog's button can be pressed by the ref in the result; nothing changed is said; a window that keeps changing returns after about 1 s with `settled: false`; on a shared screen, a new front window is outlined instead of compared
- [X] T016 [US2] In `companion/tools.rs`, read the window just before a step and again until it settles (research R5), and return `changes` and `settled` from `act` and `input`. Keep `changed` and `now`. Replace `window_changed` and the fixed 150 ms wait
- [X] T017 [US2] Say in the `act` and `input` descriptions that `changes` replaces another look, each within 2 KB, in `webui/app/lib/clientTools/computer.ts`

**Checkpoint**: single actions no longer need a second look.

---

## Phase 4: User Story 1 - Several steps in one go (Priority: P1) 🎯 MVP

**Goal**: `computer_do` runs a list of steps that name their controls.

**Independent Test**: fill in a form and save it with one call and no look before it, with the same questions as today.

### Finding a control

- [X] T018 [P] [US1] Unit tests in a new `companion/find.rs`: case, spaces and trailing `…`, `...`, `:`, `*` are ignored; "Save" never matches "Save as"; `kind` and `in` narrow; the text inside a button and an off-screen double don't count; two matches give both; none gives up to 5 similar names
- [X] T019 [US1] Implement `companion/find.rs` as research R3 says: exactly one control, or candidates, or similar names

### The list

- [X] T020 [P] [US1] Key sequences in `companion/rules.rs`, with tests: a string or a list of 1 to 30, each parsed by `combo`; one that leaves the window refuses all; the question for a sequence is the most serious of its keys
- [X] T021 [US1] Tests in `companion/tests.rs`: a list runs in order; it stops at a missing, ambiguous or disabled control and reports done, stopped and not run; a control that appears within 3 s is found; a declined send keeps the earlier steps; Stop, a lowered level, an unshared window and the person's mouse each end it; a malformed list or a forbidden key does nothing at all; a password field is refused; an unanswered question ends it with `waiting` within the list's own time
- [X] T022 [US1] Implement `companion/steps.rs`: check the whole list first; for each step wait for its control (3 s, every 150 ms), then use the shared check, question and action of T011, or `lend` for `type` and `keys`; settle between steps; 9 min 50 s in all, questions included. Success and failure are worded as in `contracts/tools.md`. Dispatch `do` in `companion/tools.rs`
- [X] T023 [US1] Accept a key sequence in `computer_input` too, one string still working, in `companion/tools.rs`
- [X] T024 [US1] Keep what a cancelled list had done in `companion/session.rs` and hand it over once with the next computer call, successful or failed, as `cut_off`; a step under way is "may have been done"; drop it on `move_to` and at the end. Tests in `companion/tests.rs`
- [X] T025 [US1] Declare `do` (needs `act`, 600 s), take a list in `keys`, and rewrite the category description (at most 512 bytes) to prefer `computer_do`, in `webui/app/lib/clientTools/computer.ts`. Check the declaration's limits in `webui/app/lib/clientTools/computer.test.ts`
- [ ] T026 [US1] End to end with a `dummyplug` agent, locally and through a server account, in `app/src-tauri/tests/companion.rs`: the list rows of quickstart section 3, "Send now" and `cut_off` included **Open: the "Send now" and `cut_off` row is covered in `companion/tests.rs` only, not end to end.**

**Checkpoint**: the MVP. A form is filled in and saved in one call.

---

## Phase 5: User Story 3 - Fewer calls that fail (Priority: P3)

**Goal**: reasonable requests work the first time.

**Independent Test**: `click` on a button works; so does a press on a control that ignores background actions, once borrowing is allowed.

- [X] T027 [P] [US3] Synonyms in `companion/rules.rs`, with tests: the table in `contracts/tools.md`; `check` and `uncheck` do nothing when the control is already so; an unknown action is refused with the list of names
- [X] T028 [US3] Tests in `companion/tests.rs`: a refused background action is borrowed only when consent, level and system allow it, without a new question, and says `borrowed: true`; without consent nothing is borrowed or asked; `set_text` is typed only when the field really has the keyboard, never in a cell, and asks about line breaks; only "not offered" leads to borrowing, no other failure
- [X] T029 [US3] Implement borrowing by itself for `act` and `do` in `companion/tools.rs` (research R6)
- [X] T030 [US3] In `companion/tools.rs`, replace `input`'s "try computer_act first": a left click is done in the background when offered; typing is still sent to `set_text` when offered; the rest goes ahead under the borrowing consent. Update `borrowing_is_a_backup_with_a_permission_of_its_own` in `companion/tests.rs` and the matching part of `drive` in `app/src-tauri/tests/companion.rs`
- [X] T031 [US3] Follow a redrawn control (FR-017): `only_one` on known controls in `companion/session.rs`, used when `same` finds the control gone in `companion/tools.rs`. Tests: followed when unique both times; refused when there were or are two; never into another window
- [X] T032 [US3] Offer the synonyms and drop "only after computer_act answered cannot_act" from the descriptions in `webui/app/lib/clientTools/computer.ts`, so the schema's list of actions doesn't refuse a synonym

**Checkpoint**: Part of SC-003 can be measured.

---

## Phase 6: Measure

- [ ] T033 Repeat the baseline tasks with the same model and prompts and record them beside the first numbers in `specs/102-companion-fewer-rounds/measurements.md`, against SC-001 to SC-003. Needs the person at the screen **Open: needs the person at the screen.**
- [X] T034 If the model still works step by step, adjust the descriptions in `webui/app/lib/clientTools/computer.ts` once and measure again. Report the numbers as they are, targets met or not Done with the trial on a made-up desktop.

---

## Phase 7: User Story 4 - Functions that use Companion aren't treated as broken (Priority: P4)

**Goal**: a tool a client lends counts as available in some conversations, not as missing.

**Independent Test**: save a function that calls a client tool in a chat; the Functions page doesn't flag it, and a dream and a person can edit it.

- [X] T035 [US4] Confirm by running it that a function saved in a client-tool conversation can call that tool in another, as a test in `crates/vizier-core/src/agents/tools/custom_tools_tests.rs`
- [X] T036 [P] [US4] Tests in `crates/vizier-core/src/custom_tools/tests.rs`: with a lent name, a dream, a reflection and a person can save; `needs_attention` is empty and `lent_tools` has it, through another function too; a name nobody offered is still `unknown_tool`; a lent name doesn't make a function's own name taken
- [X] T037 [US4] Remember lent names in `crates/vizier-core/src/custom_tools/mod.rs`: read and add on `StateStorage` under `agent.{id}.lent_tools`, written only for a new name, at most 500. Add them after `ClientTools::resolve` in `crates/vizier-core/src/agents/agent/mod.rs`, without delaying the turn
- [X] T038 [US4] Delete that key when the agent is deleted, where its other data goes in `crates/vizier-core/src/storage/mod.rs`, with a test
- [X] T039 [US4] Count lent names as known for calls, not for taken names, in `crates/vizier-core/src/custom_tools/validate.rs`, `custom_tools/mod.rs` and `custom_tools/catalogue.rs`; use them in `person_env` and add `lent_tools` to the list and detail payloads in `crates/vizier-core/src/service/custom_tools.rs`
- [X] T040 [US4] Where a script calls a lent tool that isn't there, answer as `contracts/functions.md` says, in `crates/vizier-core/src/agents/tools/python/bridge.rs`, with a test
- [ ] T041 [US4] Get the mockup in `contracts/functions.md` approved by the person. T042 and T043 wait for it **Open: waits for the person.**
- [ ] T042 [US4] Add the muted note and a story in `design/src/components/FunctionRow/FunctionRow.tsx` and `design/src/components/FunctionRow/FunctionRow.stories.tsx`, checked in both themes **Open: waits for T041.**
- [ ] T043 [US4] Show it in `webui/app/routes/functions.tsx` and the info notice in `webui/app/routes/function.tsx`, with the type in `webui/app/api/endpoints/functions.ts` and the wording, tested, in `webui/app/lib/functions.ts` and `webui/app/lib/functions.test.ts` **Open: waits for T041.**
- [X] T044 [US4] End to end: the functions steps of quickstart section 3, in `app/src-tauri/tests/companion.rs`

---

## Phase 8: Polish

- [X] T045 [P] Update `docs/architecture/companion.md` (the list, changes, when borrowing happens, cancelled calls, `cut_off`) and `docs/architecture/tools.md` (lent names)
- [X] T046 [P] Update the user pages `docs/src/app/companion.md` (it says the mouse is used one step at a time) and `docs/src/configuration/custom-tools.md`
- [X] T047 [P] Add the new files to the Companion row of `docs/feature-map.md`
- [ ] T048 Check on real windows (quickstart section 4): macOS by hand, Windows with `app/src-tauri/tests/companion_windows.rs`, a dialog in a window of its own included. Say which systems were not checked **Open: not checked on real windows on any system.**
- [X] T049 Lint: zero clippy warnings in both Cargo workspaces, `just web-check`, no new token-lint findings, no spec or task ids in comments
- [X] T050 Run `cargo test --workspace`, the `app/` tests and `cargo test -p vizier-grpc --test proto_in_sync`. The function payload is untyped JSON, so the proto should not change; regenerate it if it does

---

## Dependencies

```text
Phase 1 ─> Phase 2 ─> US2 ─> US1 ─> US3 ─> Measure ─> Polish
      └──────────────> US4 ────────────────────────────┘
```

- T003 must be done before any change to Companion is used.
- US3 can be built after US2 without US1, except its use in `do` (part of T029).
- US4 only needs T001. T044 uses `computer_do`; before US1 it can use `computer_look`.
- T021 and T026 are written before or with T022, and fail first.

## Parallel work

- **Phase 2**: T008 with T005 to T007.
- **US2**: T012 and T013.
- **US1**: T018 and T020.
- **US3**: T027 with T028.
- **US4**: the whole phase beside stories 1 to 3; in it, T036 with T035.
- **Polish**: T045, T046 and T047.

Most Companion tasks edit `companion/tools.rs` and `companion/tests.rs`, so they go one after another.

## Implementation strategy

1. **MVP**: phases 1 to 4. The list is where most of the saving should come from.
2. Add story 3, then measure. If the targets are met without a part, say so before building more.
3. Story 4 can be a pull request of its own.
