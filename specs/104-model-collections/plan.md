# Implementation Plan: Model Collections

**Branch**: `104-model-collections` | **Date**: 2026-12-29 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/104-model-collections/spec.md`

## Summary

Collections are stored sets of models that act as providers. A stored choice stays the pair (provider, model), with the collection's id as the provider. `VizierModel`, which every text call already passes through, opens a collection into an ordered list of real models, picks by the rules, and moves down the list when one fails. `VizierImageGen` does the same for models that draw, with the same code for choosing. Roles get an optional list of allowed collections and providers, checked when a model is set and again when work starts. An exported agent carries its collections, and an import makes those that are missing.

## Technical Context

**Language/Version**: Rust (workspace edition 2024), TypeScript with React for `webui/` and `design/`

**Primary Dependencies**: those in the tree (tokio, reqwest, axum, serde, utoipa); no new crate

**Storage**: SQLite and PostgreSQL through `SqlStorage`: a new `model_collection` table and a `models` column on `role`

**Testing**: `cargo test`, with small local HTTP servers as custom providers; `tests/collections_e2e.rs` on dummyplug; vitest and Storybook for the UI; end-to-end steps in [quickstart.md](quickstart.md)

**Target Platform**: the server on Linux, macOS and Windows, and the desktop app, which hosts the same engine

**Project Type**: Rust workspace with a web UI and a desktop app

**Performance Goals**: at most 5 seconds added by a topic rule; no call and no noticeable delay without one; a paused model costs no request

**Constraints**: replies by a real model chosen directly are unchanged; a running reply is never disturbed by a saved change; works when agents and gateway are on different machines

**Scale/Scope**: tens of collections, up to 20 rules in a model; 5 new REST operations and 1 role check; 4 screens changed or added, and the export and import pages

## Constitution Check

| Gate | Result |
|---|---|
| I. Lean | Pass. No new crate, setting or trait. The pause, the reader's limit and the 200k mark are constants. |
| II. Traits, no branching on kind | Pass. One place opens a collection; a real choice is a list of one, so nothing downstream asks which it is. Rule conditions are four cases of a closed enum matched in one function, not a family others extend. |
| III. Self-contained | Pass. No service needed; works with local models. |
| IV. Portability | Pass. Nothing touches the system. |
| V. Errors and logging | Pass. The typed failure is internal to `llm/` and becomes `VizierError` at the edge, as `LlmError` does. |
| Design before UI | Pass. Mockup of all four screens; new parts go to `design/` with stories first. The maintainer's review of the last changes to the role and chat screens is needed before UI code. |
| API carries its proto | Planned with each API change. |
| End to end with dummyplug | [quickstart.md](quickstart.md); topic quality and moves between real providers are marked live. |
| Compatibility tracked | One `add_column_if_missing` gets an entry in #82. |

Checked again after the design: no change, nothing to justify.

## Project Structure

### Documentation (this feature)

```text
specs/104-model-collections/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── rest-api.md
│   └── model-choice.md
└── tasks.md            # made by /speckit-tasks
```

### Source Code (repository root)

```text
crates/vizier-core/src/
├── schema/collection.rs                 # new: Collection, CollectionModel, Rule, RealModel
├── schema/response.rs                   # route, also_used, ErrorKind::ModelNotAllowed
├── storage/collection.rs                # new trait, with storage/sqlite/collection.rs
├── storage/user.rs, storage/sqlite/     # Role.models
├── storage/sql/postgres/migrations/0037_model_collections.sql
├── llm/failure.rs                       # new: the table of failures, for chat and images
├── llm/model.rs                         # typed failure, limits while another model is left
├── model_access.rs                      # new: what a role allows
├── collections/                         # new: choosing, shared by chat and images
│   ├── route.rs                         # rules and order
│   ├── reader.rs                        # the topic request and its answer
│   └── pauses.rs
├── image_generation/mod.rs, llm/media/  # open a collection per call; typed failures
├── agents/agent/model/
│   └── mod.rs                           # candidates, able, falling back, usage per candidate
├── agents/agent/{mod,side_chat,reflect}.rs   # build per turn, strip on a move, checkpoint limit
├── agents/tools/, triggers/triage.rs    # role check for read_image and triage; image_gen result
├── service/collections.rs               # new: rules, in use, delete
├── service/{catalogue,roles,agents,agent_patch,usage}.rs
└── agent_file/{collections (new),vizierfile,export,inspect,import}.rs, service/agent_file.rs
crates/vizier-core/tests/collections_e2e.rs
crates/vizier-http/src/api/v1/           # collections.rs new; catalogue, auth, agents; topic.rs
crates/vizier-grpc/                      # collections service, generated proto
design/src/components/                   # CollectionModelEditor, CollectionMark; Composer's stopped state
webui/app/routes/                        # settings-collection.tsx new; settings-providers, settings-role
webui/app/screens/chat/                  # modelChoices, MessageList; Composer
webui/app/screens/agents/                # MediaProviderSelect, MediaModelSelect: collections for images
webui/app/screens/agents/{export,import}/ # the collections that go along, and that will be made
docs/                                    # architecture/{providers,agents}.md, src/configuration/providers.md, feature-map.md
```

**Structure Decision**: The existing layout. Choosing has its own module because chat and images both use it; calling stays in `VizierModel` and `VizierImageGen`; storage, service and routes follow the pattern of custom providers.

## Build order

Each step can be merged and leaves the app working.

1. **Typed failures** in `llm/model.rs`, with no change in behaviour.
2. **Collections**: storage, service, API, catalogue listing, building per turn, one real model each. Then the Providers and Collection screens. (Story 1)
3. **Fallback**: candidates, able, pauses, time limits, moving partway, `route` and `also_used`. (Story 2)
4. **Rules**: images and long chat, then the reader, then the checkpoint limit. (Story 3)
5. **Role limits**: storage, `model_access`, service and engine checks, the role check, the role screen and the stopped composer. (Story 4)
6. **Who answered**: the line on a reply, and the price from `also_used`. (Story 5)
7. **Pictures**: image models in a collection, typed failures in the image clients, rules, the role check, the choice under "Draw pictures". (Story 6)
8. **Moving an agent**: collections in the file, the plan, making them on Create, the export and import pages. (Story 7)
9. **Docs, feature map, #82, quickstart.**

## Risks

| Risk | What is done |
|---|---|
| Providers word their errors differently, so a failure is read as the wrong kind | One table with a test per provider body. An unknown error does not fall back, as today, and is easy to add. |
| Gemini refuses a tool loop begun by another model | Live check before step 3 is called done; the fix is known (research R6). |
| A place that builds a model forgets the role check | `for_choice` takes who it is for, so it cannot be built without. |
| A picture is paid for but came too late | A long limit per model; stated in the docs. |
| One switch stops many agents | The list before saving, and turning it back brings them back at once. |
| An imported file makes something the whole install sees | Only for people who may manage providers, shown before Create, never changing what exists, and not added to limited roles. |
| The size estimate is off | It is held to `checkpoint_threshold`, which leaves room, and "does not fit" moves on without a pause. |

## Complexity Tracking

Nothing to justify.
