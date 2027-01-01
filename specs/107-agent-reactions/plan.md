# Implementation Plan: Agent Reactions

**Branch**: `107-agent-reactions` | **Date**: 2027-01-01 | **Spec**: [spec.md](spec.md)

## Summary

Add a fifth direct tool, `react_to_message`, offered in personal (HTTP channel) conversations. It
writes through the existing reaction ingest path, which learns that a reactor is a person or an
agent, and the existing `reactions` frame shows the result live. A turn whose reaction still stands
may end with no text. The WebUI draws the emoji on the person's bubble and leaves the call out of
the trail. Decisions and rejected options: [research.md](research.md).

## Technical Context

**Language/Version**: Rust (workspace edition), TypeScript/React (`webui/`, `design/`), Node (`dummyplug/`)

**Primary Dependencies**: none new

**Storage**: `message_reaction` gains `reactor_kind`, part of its primary key (SQLite and PostgreSQL)

**Testing**: `cargo test --workspace`, vitest in `webui/` and `design/`; end to end through
`crates/vizier-core/tests/dummyplug_e2e.rs` and [quickstart.md](quickstart.md). Needs a `quiet`
option in the `dummyplug` submodule.

**Target Platform**: server, desktop app (same engine), WebUI

**Project Type**: agent framework with web UI

**Performance Goals**: reaction visible within 1 s of the call

**Constraints**: the model's tool list stays identical across turns of one conversation (prompt
cache); no change to how message text is sent to the model

**Scale/Scope**: one tool, one column, one component prop

## Constitution Check

| Gate | Result |
|---|---|
| I. Lean | Pass. No new dependency, config switch, frame, route or trait. Messages are named by the `sent_at` the model already sees. |
| II. Trait-based extensibility | Pass. An ordinary `VizierTool`; availability through `available`. The person/agent target rule is a rule on the reactor, not a channel branch. |
| III. Self-contained default | Pass. |
| E2E with dummyplug | Pass with the `quiet` addition (submodule change, same branch name). |
| Design before UI | Pass. `design/mockups/agent-reactions.html`, approved. |
| Ownership fencing | Pass. The agent's add and remove are fenced, each with a `fence_tests` row. |
| API change carries its proto | Pass. `ReactionEntry` gains a field: regenerate the proto. |
| Compatibility code tracked | Add the table rebuild and the defaulted `kind` to #82. |
| Docs | `docs/feature-map.md`, `docs/architecture/tools.md`, `docs/src/` in the same change. |

Re-checked after design: unchanged, no violations.

**One change to the spec**: its "Availability" assumption said reacting can be turned off. Direct
tools cannot be, and a switch would be a new setting nobody asked for. The assumption now says so.

## Project Structure

### Documentation

```text
specs/107-agent-reactions/
├── plan.md  research.md  data-model.md  quickstart.md
├── contracts/  (react-tool.md, reactions-wire-and-ui.md)
└── tasks.md   (/speckit-tasks)
```

### Source Code

```text
crates/vizier-core/src/
├── agents/tools/react.rs              new: the tool
├── agents/tools/mod.rs                ToolContext.reactions; compose(); tools(session) filter
├── agents/agent/mod.rs                turn message, standing set, accept_empty, depth fallback
├── agents/agent/side_chat.rs          same tool list as its host conversation
├── agents/agent/system_prompt/reactions.rs   people's reactions only
├── agents/process.rs                  no notification for an empty reply
├── channels/reactions.rs              target rule by reactor kind
├── storage/reaction.rs, storage/sqlite/{reaction,history,mod,fence_tests}.rs
├── storage/sql/postgres/migrations/0038_reactor_kind.sql
├── llm/{types,model}.rs, llm/dialect/{openai_chat,openai_responses,gemini}.rs
├── schema/request.rs                  ReactionEntry.kind
└── custom_tools/naming.rs             reserve the name
crates/vizier-schema/proto/            regenerated
dummyplug/                             `quiet` (submodule)
design/src/components/                 UserMessage `reactions`, ReactionMark, stories
webui/app/
├── lib/trail.ts                       skip the call
├── stores/turns.ts, lib/frames.ts     no live label for it
└── screens/chat/MessageList.tsx       marks on person messages; no empty reply block
```

**Structure Decision**: existing layout; one new Rust file and one new design component.

## Complexity Tracking

None.
