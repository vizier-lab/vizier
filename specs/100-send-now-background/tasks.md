# Tasks: Send Now Moves the Running Step to the Background

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/send-now.md](contracts/send-now.md), [quickstart.md](quickstart.md)

**Tests**: included. The constitution requires an end-to-end check with dummyplug for agent-observable changes. Write each story's tests before its code and see them fail.

**(P)** after a task means the branch `prototype/send-now-background` has code for it: read it with `git show prototype/send-now-background:<path>`, review it against the plan and bring over that part only. Do not merge the branch.

## Phase 1: Setup

- [X] T001 Run `git submodule update --init dummyplug` and check that `cargo test -p vizier-core --features full --test dummyplug_e2e -- send_now` passes and is not skipped, as the baseline for `crates/vizier-core/tests/dummyplug_e2e.rs`

## Phase 2: Foundational

**Purpose**: the pieces every story uses. Behaviour does not change yet.

- [X] T002 Create `crates/vizier-core/src/agents/handoff.rs` with `Handoff` (`new`, `offer`, `request`, `requested`, `complete`, `moved`, `hold`), `Hold` (`for_good`, release on drop) and `Moved`, per data-model.md, with unit tests: only an offered run without holds moves, one request wins, no hold after a request, a kept hold blocks for good, the default never moves; declare it in `crates/vizier-core/src/agents/mod.rs` (P)
- [X] T003 Add `handoff: Handoff` to `ToolContext` in `crates/vizier-core/src/agents/tools/mod.rs` and `Default::default()` to every `ToolContext` literal in `crates/vizier-core/src` (P)
- [X] T004 In `crates/vizier-core/src/agents/detached/mod.rs`, add `started` to `Launch`, count `created_at` and the time limit from it, and make `detached_context(ctx, id, deadline)` public and free of the launching call's handoff; update the callers in `agents/tools/python/mod.rs` and `agents/detached/tests.rs`, and add a unit test that a script started earlier times out counting from its start (P, except the test)

**Checkpoint**: `cargo test -p vizier-core --features full --lib` passes; nothing behaves differently.

## Phase 3: User Story 1 - Be read now without losing the work (P1)

**Goal**: "Send now" moves the running script; it finishes having run once and is delivered once.

**Independent Test**: quickstart checks 1 to 3.

- [X] T005 [US1] In `crates/vizier-core/tests/dummyplug_e2e.rs`, replace `send_now_cuts_off_a_long_step` with `send_now_moves_a_running_script_to_the_background`: the message is read within 5 s, the row is `running` and counted from the script's start, then one delivery, one run and the end mark; absolute paths in the test's folder (P)
- [X] T006 [US1] In `crates/vizier-core/src/agents/tools/python/mod.rs`, run an inline script as an owned future raced against `handoff.requested()`, offer it only where `check_launch` allows, and on request give the same future to `DetachedScripts::launch` with the larger of 600 s and the tool timeout; relay the calls made so far to the background script's progress (P)
- [X] T007 [US1] In `prompt_with` in `crates/vizier-core/src/agents/agent/mod.rs`, give each tool call of a steerable turn its own `Handoff`; when a message is urgent, `request()` it and await the call if accepted, else drop the call before anything else runs and answer `StopReason::Interrupted` (P)
- [X] T008 [US1] In `crates/vizier-core/src/agents/tools/python/bridge.rs`, give a nested call in flight at the move the script's new deadline instead of the tool timeout, with a unit test (P, except the test)
- [X] T009 [US1] In `crates/vizier-core/tests/dummyplug_e2e.rs`, add a test with two scripts asked for in one round if dummyplug can send two calls in one reply, else a unit test beside `prompt_with`: the running one moves and the other is answered as interrupted without running

**Checkpoint**: a script moves, ends and is delivered once. Not mergeable alone: a script with an open question would move too until Phase 5.

## Phase 4: User Story 2 - The agent knows what happened (P1)

**Goal**: the agent reads why its script moved, then the person's message.

**Independent Test**: quickstart check 4.

- [X] T010 [US2] Extend the T005 test in `crates/vizier-core/tests/dummyplug_e2e.rs`: the tool result has the handle and `note` and stands before the `mid_turn` request; `cancel_detached_script` on a moved script gives `cancelled` and no delivery
- [X] T011 [US2] In `crates/vizier-core/src/agents/tools/python/mod.rs`, answer a moved script with the JSON in contracts/send-now.md, and a move that could not be recorded with an `Interrupted:` text that gives the reason (P)
- [X] T012 [P] [US2] In `webui/app/lib/trail.test.ts`, check that a result with `detached`, `id` and `note` reads as a background run, not as a report or a stopped step

**Checkpoint**: the agent never has a reason to run the script again.

## Phase 5: User Story 3 - A step that needs the conversation is cut off safely (P2)

**Goal**: no question or device action is left behind in the background.

**Independent Test**: quickstart checks 8 to 10.

- [X] T013 [US3] In `crates/vizier-core/tests/dummyplug_e2e.rs`, add tests on a `webui` conversation: a waiting `ask_sensitive_input` is cut off and its ask closed; a script that asked with `ask_question` (question field `type`, not `kind`) and then runs a slow command is cut off, its questions withdrawn and the command killed; a script that moved and then asks is delivered with "is not available any more" (P, the second one failing)
- [X] T014 [US3] In `crates/vizier-core/src/agents/tools/python/bridge.rs`, hold the script while a call that needs the turn runs (turn-ending, client tool, or a native tool not `available` in the detached context) and for good once a turn-ending one succeeded; after the move refuse such calls and run every other under `detached_context` (P)
- [X] T015 [US3] Add unit tests in `crates/vizier-core/src/agents/tools/python/bridge.rs`: a client call holds the script, a hold taken inside a custom tool counts, and a call after the move sees no asker and `interactive: false`

**Checkpoint**: every kind of step has the right answer to "Send now".

## Phase 6: User Story 4 - Stop still stops everything (P2)

**Goal**: Stop and `/abort` stop the step and every moved script, and leave the agent's own background work alone.

**Independent Test**: quickstart checks 5 to 7.

- [X] T016 [P] [US4] In `crates/vizier-core/src/agents/detached/tests.rs`, add tests for `cancel_moved`: it cancels the session's moved scripts only, not those the agent detached, not another conversation's, and a second call does nothing
- [X] T017 [US4] In `crates/vizier-core/tests/dummyplug_e2e.rs`, add tests: `/abort` in the same turn, and with no turn running, leaves a moved script `cancelled`, its command killed and nothing delivered; `/abort` leaves a `detached: true` script running to its delivery; `/abort` without Send now creates no script row
- [X] T018 [US4] In `crates/vizier-core/src/agents/detached/mod.rs`, add `moved` to `Launch`, `session` and `moved` to `Live`, and `cancel_moved(session, by)` through the existing `cancel`; set `moved` from `agents/tools/python/mod.rs`
- [X] T019 [US4] In `crates/vizier-core/src/agents/process.rs`, call `cancel_moved` with `Canceller::Person(request.user)` in the `abort` branch, turn running or not, and again when an aborted turn comes out of `turns.join_next()` as not `current`
- [X] T020 [P] [US4] In `webui/app/lib/detached.ts` and `webui/app/screens/chat/WorkPanels.tsx`, change "Cancelled by the agent" to "Cancelled"; update `webui/app/lib/detached.test.ts` and the "only the agent cancels" comment

**Checkpoint**: all four stories hold; the change can be merged.

## Phase 7: Polish

- [X] T021 [P] Update the steering and detached paragraphs of `docs/architecture/tools.md` (move, holds, Stop) and add `core/agents/handoff.rs` to `docs/feature-map.md` (P, except Stop)
- [X] T022 [P] Update "Send now" in `docs/src/configuration/channels.md` and `docs/src/api-integration/client-tools.md`, and `/abort` in `docs/src/configuration/agents.md` and `channels.md`: it also stops scripts Send now moved (P, except `/abort`)
- [X] T023 Run the full suites: `cargo test --workspace`, and `just web-check` for `webui/`
- [X] T024 Run `cargo clippy --workspace --all-targets` and fix every warning the change adds; check that the app still builds with `cargo clippy --all-targets` in `app/src-tauri`; check the new comments in `crates/vizier-core/src/agents` cite no spec or task ids
- [X] T025 Walk `specs/100-send-now-background/quickstart.md` on a running binary with a dummyplug agent, checks 2 and 11 by hand
- [X] T026 Confirm no route or payload type changed: `cargo test -p vizier-grpc --test proto_in_sync` passes with no diff in `crates/vizier-schema/proto`

## Dependencies

- Phase 1, then Phase 2, then the stories.
- US1 comes first: the others act on a moved script.
- US2, US3 and US4 depend on US1 and not on each other. T011 and T018 both touch `tools/python/mod.rs`, so do them in turn.
- Phase 7 comes last; T021 and T022 can be written as soon as the stories are done.
- Within a story, tests first.

## Parallel opportunities

- US2: T012 beside T010 and T011.
- US4: T016 and T020 beside T017.
- Polish: T021 and T022 together.
- `dummyplug_e2e.rs` is shared by T005, T009, T010, T013 and T017: one at a time.

## Implementation strategy

1. **First working version**: Phases 1 to 3. It shows the idea and is the MVP to try, not to merge.
2. **Mergeable**: Phases 4 to 6 as well. Without US3 a question could be left behind, and without US4 Stop would leave a script running.
3. One pull request for the whole feature, one commit per phase.
