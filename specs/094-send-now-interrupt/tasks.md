# Tasks: Send Now Interrupts the Running Step

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/send-now.md](contracts/send-now.md), [quickstart.md](quickstart.md)

Tests are included: the constitution requires tests to pass and an end-to-end dummyplug check. Never run `cargo fmt` on the workspace.

## Phase 1: Setup

- [X] T001 Confirm the baseline passes: `cargo test -p vizier-core -p vizier-http` and `just web-check`; note any failure that exists before the change

## Phase 2: Foundational

- [X] T002 In `crates/vizier-core/src/agents/steer.rs`: add `urgent: bool` to `Queued` (false in `new`); make `SessionQueue` an `Arc` of a struct holding the `Mutex<VecDeque<Queued>>` and a `tokio::sync::Notify`, keeping `lock()`'s signature; add `SteerInbox::urgent()`, an async wait that returns once an urgent item is queued (register `notified()` before checking the flag)
- [X] T003 Update the queue's construction and use for the new type in `crates/vizier-core/src/agents/process.rs` (`queue_of`, `queue_handover`, push, pop, abort clear)
- [X] T004 [P] Add `StopReason::Interrupted` with the notice from data-model.md in `crates/vizier-core/src/agents/steps.rs`, and add it to `every_stop_notice_is_recognisable_to_the_webui`
- [X] T005 [P] In `crates/vizier-core/src/agents/shell/process_tree.rs`, add a drop guard that kills the child's process tree synchronously (`killpg` on Unix, `taskkill /T /F` on Windows), disarmed once the child has been reaped; hold it across the wait in `crates/vizier-core/src/agents/shell/local/mod.rs`; test there that dropping `run` leaves no grandchild

## Phase 3: User Story 1 - Cut off a long step to be read now (P1)

**Goal**: "Send now" on a plain waiting message cuts off the running step and the agent reads the message in the same turn.

**Independent test**: quickstart.md steps 1 to 4, 6 to 8.

- [X] T006 [US1] In `crates/vizier-core/src/agents/steer.rs`, make `send_now` also accept a waiting `Mode::Steer` item with the given client name, set `urgent`, and signal the `Notify`; unit tests: plain message, second press, unknown name, spoken message, skill invocation
- [X] T007 [US1] In `prompt_with` in `crates/vizier-core/src/agents/agent/mod.rs`, race each tool call against `steer.urgent()` with a biased `select!` (urgent first, so later calls of the round never run); on interruption answer the call with the `Interrupted` notice and withdraw any question set the script asked
- [X] T008 [US1] In the same function, race `complete_until` against `steer.urgent()` (not on the wrap-up round); on interruption run `read_steered`, push the pending message to `history` and `full_history`, make the read messages the next message, and do not count the discarded round against `thinking_depth`
- [X] T009 [US1] Add end-to-end tests in `crates/vizier-core/tests/dummyplug_e2e.rs`: a press during a long shell command ends it early, the history order is call, `Interrupted:` result, message, reply; an unpressed message still waits for the step; abort is unchanged
- [X] T010 [P] [US1] In `design/src/components/SendNow/SendNow.tsx`, make `WaitingNote` take `onSendNow` and `sending` only: the button, "Sending…", or nothing; remove "Waiting for the agent" and the `mode` prop
- [X] T011 [US1] Pass the new props through `design/src/components/UserMessage/UserMessage.tsx` and `design/src/components/Island/Island.tsx` (`IslandSaid`), and update `UserMessage.stories.tsx` and `Island.stories.tsx` for the four states of the contract
- [X] T012 [US1] In `webui/app/lib/frames.ts`, drop the `q.queue` condition from `canSendNow`, add `sending` to `QueuedMessage`, and have the `send_now` action set `sending`/`nowFailed`; adjust `webui/app/stores/turns.ts` to match; update `frames.test.ts` and `turns.test.ts`
- [X] T013 [US1] Use the new props in `webui/app/screens/chat/MessageList.tsx` and `webui/app/screens/companion/Talk.tsx`; update `MessageList.test.tsx`

**Checkpoint**: usable on its own (MVP).

## Phase 4: User Story 2 - One button for every waiting message (P2)

**Goal**: one press on a queued message does the same, and no second button appears.

**Independent test**: quickstart.md step 5.

- [X] T014 [US2] In `crates/vizier-core/src/agents/steer.rs`, make sure `send_now` on a queued item moves it and sets `urgent` in one press, keeping its place ahead of other queued messages; unit test it
- [X] T015 [US2] Update the existing send-now test in `crates/vizier-core/tests/dummyplug_e2e.rs` to expect the running step to be cut off
- [X] T016 [US2] In `webui/app/lib/frames.ts`, check a pressed `/queue` message still matches its stored row and shows "Sending…", not the button again; add the case to `frames.test.ts`

## Phase 5: Polish

- [X] T017 [P] Update the unread-message rule in `DESIGN.md`
- [X] T018 [P] Update `docs/src/configuration/channels.md` and `docs/src/api-integration/client-tools.md`
- [X] T019 [P] Update the steering note in `docs/architecture/tools.md` and, if entry points moved, `docs/feature-map.md`
- [X] T020 Run `cargo clippy --workspace --all-targets`, `cargo test --workspace` and `just web-check`
- [X] T021 Run every step of quickstart.md against a running binary with a dummyplug agent, including a client tool call cut off in an open tab

## Dependencies

- T002 → T003 → T006 → T007 → T008 → T009 (same files or one behaviour)
- T004 before T007; T005 before T009
- T010 → T011 → T013; T012 before T013
- US2 needs US1. Polish comes last.

## Parallel

- Foundational: T004 and T005
- US1: the UI chain (T010 to T013) alongside the engine chain (T006 to T009)
- Polish: T017, T018, T019

## Strategy

Deliver US1 first and check it, then US2, then polish.
