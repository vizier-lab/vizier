# Implementation Plan: Per-Activity Models, Thinking Effort and Saved Reasoning

**Branch**: `092-activity-models` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

## Summary

An agent gains a chat effort and optional model/effort settings for learning, scheduled tasks and triggers; a conversation gains an effort override beside the model override. Effort support is read from the model catalogue, turned into provider request fields in one new module, and never changes how a model thinks when effort is left at Model default. The model's own reasoning becomes a saved step of the turn, shown in the activity trail.

## Technical Context

**Language/Version**: Rust (workspace), TypeScript / React 19

**Primary Dependencies**: none new

**Storage**: agent settings JSON (no table change); one nullable column on `subagent`, SQLite and PostgreSQL

**Testing**: `cargo test --workspace`, `just web-check`; end-to-end: dummyplug steps in [quickstart.md](quickstart.md)

**Target Platform**: server binary and desktop app (same engine and WebUI)

**Project Type**: web service with embedded WebUI

**Performance Goals**: no added network call on a turn that follows the chat setting

**Constraints**: no effort sent and no change in thinking at Model default; startup never blocked

**Scale/Scope**: four activities, five dialects plus Bedrock, two screens

## Constitution Check

| Principle | Result |
|---|---|
| I. Lean | Pass. One new module (`llm/effort.rs`), one new design component; no new dependency, table or permission. Per-task and per-trigger settings left out. |
| II. Trait-based, no type branching | Pass. Provider differences are decided in `resolve.rs` + `llm/effort.rs`; dialects serialize a ready value. |
| III. Self-contained | Pass. Levels come from the embedded catalogue seed; works offline. |
| IV. Portability | Pass. No platform code. |
| V. Errors and logging | Pass. `VizierError`, `tracing`. |
| Design before UI | Pass. Saved reasoning reuses the trail's `Thought` unchanged, so it has no mockup. Mockups approved: [settings](mockups/models-and-effort.html), [composer picker](mockups/composer-picker.html). |
| Dummyplug e2e | Pass. Quickstart steps 1–9. |

Re-checked after design: unchanged.

## Design

**Catalogue**: keep `reasoning_options` (both trims), parse into `Capabilities`, bump the cache schema, regenerate the seed. (R1)

**`llm/effort.rs`** (new): `Effort`, `support(provider, entry) -> levels`, `replace(requested, levels)`, and the per-route request value. `ModelOverrides` gains `effort`; `ResolvedModel` carries the value; limits apply only to the chat model. (R2–R5, R11)

**Dialects**: serialize the value; keep `reasoning_details`; retry once without effort on a naming 400 and remember it until restart; leave budget thinking out of a resumed tool loop. (R5, R6)

**Choosing the model**: one function on `AgentConfig` implements [data-model.md](data-model.md) "Resolving a run". `chat_turn`, `dream_turn`, `reflect` and the dream journal all call it, replacing the three separate choices made today. A run whose choice equals the chat setting reuses the agent's built model. (R7, R10)

**Subagents**: `ToolContext.run_choice` → `subagent.run_choice` → the worker's turns. (R8)

**Reasoning**: a `Reasoning` history entry recorded like any step; the trail draws it with the existing `Thought`. Providers are asked for readable text where that can't change the thinking. It is sent back only to models the catalogue marks as taking `reasoning_content`. (R13–R15)

**Settings surfaces**: `AgentConfig`, create/patch/read, `agent_patch` validation, metavizier tool, agent export/import, `providers_in_use()`, `models_in_use()` for local downloads and warnings, a note for an unconnected activity provider on import. (R9)

**Requests**: `effort_override` on `VizierRequest`, REST and WebSocket, authorized with the model override. [Contract](contracts/settings-and-requests.md)

**WebUI and design**:
- `design/`: `EffortControl` (a thin slider with a dot per level, Reset, note; off/on and "no effort" states) with a story; `Picker` gains a rail and can stay open after a choice; `ContextMeter` leads with the percentage; `ContextButton` shows a level when overridden.
- Settings: effort field under the chat model; three `SettingsFold` rows for the other activities; the dream "With" picker removed; the Learning row says that differing from Chat costs more (R10).
- Composer: the model picker is redrawn: context on top, search, provider logos at the left, one-line models, `EffortControl` at the foot. "Agent default" becomes a label on the agent's own model, and one Reset returns model and effort to the agent's. The override is stored with the model override. Companion mode's model list gets the same.

**Contracts**: `API_VERSION` minor, `api.lock.json`, gRPC proto and `field-numbers.lock`, `public-api.txt`, refreshed in every story that changes them.

**Test double**: `which-model`, `reason` and `what-reasoning` are added to the Node server in the `dummyplug` submodule, which is what the end-to-end tests run. That needs a branch and PR there; `landing` is untouched.

**Docs**: `docs/src/configuration/agents.md` and `providers.md`, `docs/architecture/providers.md`, `docs/feature-map.md`, the dummyplug contract, and #82 entries (legacy dream fields, the new column).

## Project Structure

```text
specs/092-activity-models/
├── plan.md  research.md  data-model.md  quickstart.md
├── contracts/   settings-and-requests.md, provider-wire.md
└── mockups/     models-and-effort.html, composer-picker.html

crates/vizier-core/src/
├── llm/         effort.rs (new), resolve.rs, types.rs, dialect/*
├── catalogue/   data.rs, refresh.rs, cache.rs
├── schema/      agent.rs, request.rs, subagent.rs, history.rs
├── agents/      agent/{mod,reflect,model/}.rs, subagents.rs, tools/metavizier/
├── service/     agents.rs, agent_patch.rs, catalogue.rs, dream.rs, usage.rs
└── storage/     sqlite/subagent.rs, sql/postgres/migrations/0033_*.sql
crates/vizier-http/src/     topic.rs, api/v1/
design/src/components/      EffortControl/, ContextRing/, Picker/
crates/vizier-schema/proto/, crates/vizier-grpc/   generated contracts
dummyplug/src/protocol.mjs  which-model, reason, what-reasoning (submodule)
webui/app/                  lib/{agentForm,modelOverride}.ts, screens/{agents,chat,companion}/
scripts/catalogue_update.py
```

**Structure Decision**: existing crates and folders; engine logic in `vizier-core`, routes in `vizier-http`, per `CLAUDE.md`.

## Delivery order

1. Catalogue field and `llm/effort.rs` with chat effort (story 1).
2. Activities with the legacy conversion first, then resolution, subagents, surfaces (stories 2 and 4).
3. Override in requests and composer (story 3).
4. Saved reasoning (story 5). It needs only step 1, so it can come earlier.

## Complexity Tracking

No violations.
