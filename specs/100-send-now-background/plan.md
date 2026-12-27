# Implementation Plan: Send Now Moves the Running Step to the Background

**Branch**: `100-send-now-background` | **Date**: 2026-12-26 | **Spec**: [spec.md](spec.md)

## Summary

The only tool the model runs for long is `execute_python`, and vizier already runs scripts in the background (spec 058). So "Send now" asks the running call to hand over its script. The tool gives the same run, still going, to `DetachedScripts` and answers with a handle and a note. A script that needs its turn is cut off, as today. Stop cancels the scripts "Send now" moved, and no others.

No new table, column, route, frame, setting or dependency.

## Technical Context

**Language/Version**: Rust (workspace edition); TypeScript for two strings in `webui/`

**Primary Dependencies**: tokio (`watch`, `select!`), futures (`BoxFuture`), parking_lot; all present

**Storage**: the existing `detached_script` row; no schema change ([data-model.md](data-model.md))

**Testing**: `cargo test -p vizier-core`; end to end in `tests/dummyplug_e2e.rs` and [quickstart.md](quickstart.md); `just web-check`

**Target Platform**: server and desktop app (Linux, macOS, Windows)

**Project Type**: existing multi-crate app

**Performance Goals**: message read within 3 s of the press

**Constraints**: a script runs once and is delivered at most once; Stop leaves no moved script running

**Scale/Scope**: one new module, about eight files with real changes. Every `ToolContext` literal also gains a field (about 20, mostly tests).

## Constitution Check

| Gate | Result |
|---|---|
| I. Lean | Pass: one small module; background running, delivery and cancelling are reused |
| II. Trait extensibility | Pass: the agent loop does not know which tool can move; a tool offers itself |
| III. Self-contained | Pass |
| IV. Portability | Pass: no platform code |
| V. Errors and tracing | Pass |
| Design before UI code | Not needed: a copy edit; moved steps use the look background work has |
| API carries its proto | Not needed: no route or payload type changes |
| E2E with dummyplug | Planned |

Re-checked after design: no change, no violations.

## Design

1. **Handoff** (`agents/handoff.rs`). One value per tool call, on `ToolContext.handoff`: in the turn, moving, or moved. The tool *offers*; the loop *requests*; a nested call that needs the turn takes a *hold*. All three change one value under one lock, so a call either holds before the move or sees it.
2. **Agent loop** (`prompt_with`). When a message turns urgent it requests a handoff. Accepted: it awaits the call, which answers at once with the handle. Refused: it drops the call, as today. Calls not yet started in the round are never offered, so they are answered as interrupted without running.
3. **`execute_python`**. The inline run becomes an owned future raced against the request. It is offered only where `check_launch` allows background work.
4. **`DetachedScripts::launch`** takes the start time, so elapsed time and the limit count from when the script began, and whether "Send now" moved it.
5. **`RouterBridge`**. Before the move, a call that needs the turn holds it. After, such a call is refused, and every other call runs under the detached context. A call in flight at the move gets the script's new limit.
6. **Stop**. `DetachedScripts::cancel_moved(session, by)` cancels the session's live moved scripts through the existing guarded cancel. `agent_process` calls it on `abort`, turn running or not, and again when the aborted turn's task has ended, which catches a script handed over in that instant.
7. **WebUI copy**. "Cancelled by the agent" becomes "Cancelled", since a person may now be the one.

## Project Structure

```text
specs/100-send-now-background/   plan, research, data-model, contracts/, quickstart

crates/vizier-core/src/agents/
├── handoff.rs                 new
├── agent/mod.rs               request the handoff instead of dropping the call
├── process.rs                 Stop cancels moved scripts
├── detached/mod.rs            start time, moved mark, cancel_moved
└── tools/
    ├── mod.rs                 ToolContext.handoff
    └── python/{mod,bridge}.rs hand the run over; holds and refusals
crates/vizier-core/tests/dummyplug_e2e.rs
webui/app/lib/detached.ts, webui/app/screens/chat/WorkPanels.tsx
docs/architecture/tools.md, docs/feature-map.md
docs/src/configuration/{channels,agents}.md, docs/src/api-integration/client-tools.md
```

**Structure Decision**: existing layout; one new module beside `steer.rs`.

## Starting point

`prototype/send-now-background` covers items 1 to 5 and most docs. Items 6 and 7 are new. Bring its code over task by task and review it against this plan, rather than merging the WIP commit.
