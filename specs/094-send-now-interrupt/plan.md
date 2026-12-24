# Implementation Plan: Send Now Interrupts the Running Step

**Branch**: `094-send-now-interrupt` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

## Summary

"Send now" marks the waiting message urgent. The running turn watches for that and drops the future it is awaiting (model call or tool call), then reads waiting messages through the existing steering path. No new route, frame, table or dependency.

## Technical Context

**Language/Version**: Rust (workspace edition), TypeScript + React (`design/`, `webui/`)

**Primary Dependencies**: tokio (`Notify`, `select!`); nothing new

**Storage**: no schema change; urgency is in memory only

**Testing**: `cargo test -p vizier-core -p vizier-http`, `just web-check`; end to end with dummyplug ([quickstart.md](quickstart.md))

**Target Platform**: server and desktop app (Linux, macOS, Windows)

**Project Type**: existing multi-crate app

**Performance Goals**: message read within 3 s of the press

**Constraints**: each message delivered exactly once; abort unchanged

**Scale/Scope**: one flag per waiting message; about a dozen files

## Constitution Check

| Gate | Result |
|---|---|
| I. Lean | Pass: reuses `send_now`, `read_steered` and the stop-notice mechanism |
| II. Trait extensibility | Pass: interruption wraps the call site, no branching per tool |
| III. Self-contained | Pass |
| IV. Portability | Pass: process-tree killing stays in `process_tree.rs` |
| V. Errors and tracing | Pass |
| Design before UI code | Pass: HTML mockup reviewed 2026-12-25 |
| E2E with dummyplug | Planned in quickstart.md |

Re-checked after design: no change, no violations.

## Project Structure

```text
specs/094-send-now-interrupt/   plan, research, data-model, contracts/, quickstart

crates/vizier-core/src/
├── agents/steer.rs               urgent flag, wake-up, send_now accepts steering messages
├── agents/process.rs             queue type
├── agents/agent/mod.rs           select! around the model and tool calls
├── agents/steps.rs               StopReason for an interrupted step
└── agents/shell/                 kill the process tree when the call is dropped
crates/vizier-core/tests/dummyplug_e2e.rs
design/src/components/{SendNow,UserMessage,Island}/
webui/app/{lib/frames.ts,stores/turns.ts,screens/chat/MessageList.tsx,screens/companion/Talk.tsx}
docs/src/configuration/channels.md, docs/architecture/tools.md, DESIGN.md
```

**Structure Decision**: existing layout; no new module or crate.
