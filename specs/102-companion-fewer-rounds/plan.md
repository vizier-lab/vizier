# Implementation Plan: Companion Mode, Fewer Rounds

**Branch**: `102-companion-fewer-rounds` | **Date**: 2026-12-27 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/102-companion-fewer-rounds/spec.md`

## Summary

A new client tool, `computer_do`, takes a list of steps that name their controls. The desktop app finds each control when its step is reached, does the step through the same code as `computer_act` and `computer_input`, and stops at the first problem. Every action compares the window before and after and returns the difference with new refs. When a background action isn't offered and borrowing is already allowed, the app borrows by itself. A cancelled call now stops the app's work. In the engine, tools a client lends are remembered per agent, so functions that call them are no longer refused or flagged.

Nearly all of it is in `app/src-tauri/src/companion/`. Story 4 is a separate, small engine change.

## Technical Context

**Language/Version**: Rust (both workspaces' pinned toolchain), TypeScript (`webui/`, `design/`)

**Primary Dependencies**: existing only. The difference between two readings is a short function of our own, not a crate

**Storage**: one JSON value per agent in the existing key-value `StateStorage` (story 4). No table, no migration

**Testing**: `companion/tests.rs` on the made-up desktop, `app/src-tauri/tests/companion.rs` with a `dummyplug` agent, `cargo test -p vizier-core`, vitest, `vizier-grpc` `proto_in_sync`; real windows by hand on macOS and with `companion_windows.rs`. End to end: [quickstart.md](quickstart.md)

**Target Platform**: the desktop app on macOS, Windows and Linux. Where borrowing is impossible (Wayland), steps that need it fail with the reason, as today

**Project Type**: desktop app change, with one additive API field

**Performance Goals**: 50% fewer rounds, 40% less time (SC-001, SC-002). One action returns within about 1 s, not counting a question

**Constraints**: a client call lasts at most 600 s, questions included; a tool description at most 2 KB; every rule stays in Rust; what is read is never logged

**Scale/Scope**: at most 30 steps a list, 30 key combinations a step, 4,000 characters of changes a result

## Constitution Check

*GATE: passed before Phase 0; re-checked after Phase 1.*

| Rule | Result |
|---|---|
| I. Lean by Default | Pass. One new tool, no dependency, no table. `do` reuses the paths of `act` and `input` |
| II. DRY, trait-based | Pass. `act`, `input` and `do` share one way to find, check and do a step. No branching on the system outside `platform/` |
| III. Self-contained | Pass. No service |
| IV. Portability | Pass. Uses the existing `Desktop` trait; no new method is needed |
| V. Errors and logging | Pass. `Fail` in the app, `VizierError` in the engine, `tracing` without screen text |
| End to end through dummyplug | Applies. Extends `tests/companion.rs`; scripted in quickstart |
| API change carries its proto | Story 4 adds a field to a payload that is untyped JSON, so the proto should not change; `proto_in_sync` confirms it |
| Design before UI | Applies to the Functions note only. Mockup in [contracts/functions.md](contracts/functions.md), to be approved before that UI is built. A list reads as "Working in …" in the island already |

No violations, so no complexity tracking.

## Project Structure

### Documentation (this feature)

```text
specs/102-companion-fewer-rounds/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── tools.md          # computer_do, and what changes in act and input
│   └── functions.md      # lent tools in the engine, the API field, the mockup
├── checklists/requirements.md
└── tasks.md              # created by /speckit-tasks
```

### Source Code (repository root)

```text
app/src-tauri/src/companion/
├── find.rs               # NEW: the one control a name means, or why there is none
├── changes.rs            # NEW: what differs between two readings
├── steps.rs              # NEW: computer_do: checks the list, runs it, reports
├── tools.rs              # act and input return changes; borrow by itself; cancelled calls
├── rules.rs              # synonyms, key sequences
├── session.rs            # refs remember whether they were the only one of their name
├── commands.rs           # companion_call takes a call id; companion_cancel
├── platform/fake.rs      # windows that change after an action
└── tests.rs
app/src-tauri/src/shell.rs            # registers companion_cancel
app/src-tauri/tests/companion.rs      # end to end with dummyplug

webui/app/
├── lib/clientTools/computer.ts       # declares `do`, passes the call id, cancels on abort
├── lib/clientTools/running.ts        # cancels a conversation's calls when its socket closes
├── stores/turns.ts
├── api/transport/{common,tauri}.ts
├── lib/functions.ts, routes/function.tsx, routes/functions.tsx
└── api/endpoints/functions.ts
design/src/components/FunctionRow/    # the note, with a story

crates/vizier-core/src/
├── custom_tools/{mod,validate,catalogue}.rs   # lent names
├── agents/agent/mod.rs                        # remembers what a client lent
├── agents/tools/python/bridge.rs              # says a lent tool isn't here
└── service/custom_tools.rs                    # the API field

docs/architecture/{companion,tools}.md, docs/src/app/companion.md, docs/src/configuration/custom-tools.md, docs/feature-map.md
```

**Structure Decision**: the work stays where Companion lives. `tools.rs` is already near 1,000 lines, so finding, comparing and the list are files of their own.

## Delivery order

Each step can be merged and measured alone.

1. **Baseline**: record the task set on today's build ([quickstart](quickstart.md#1-baseline)), and find out why `look` failed.
2. **Stop working on screen when a call is cancelled** (FR-007): first, because a list makes it matter. The agent's next screen call says what was cut off; that part comes with the list.
3. **Changes** (story 2): needed by the list's report.
4. **The list** (story 1).
5. **Fewer failures** (story 3).
6. **Measure**, and tune the tool descriptions once if the model still works step by step.
7. **Functions** (story 4): depends on none of the above.

The spec's priority puts story 1 before story 2. They are built the other way round because the list reports changes with story 2's code.

## Risks

- **The model may not use the list.** Rounds only drop if it does. The category description tells it to prefer `computer_do`; step 6 measures it on a real model.
- **Programs with poor names.** A control without a name can't be named in a list, only given by ref.
- **A dialog in a window of its own.** On Windows the reader covers the shared window; a separate dialog may not be part of it. The real-window check decides whether it is reported. Showing more than is shared is out of scope.
