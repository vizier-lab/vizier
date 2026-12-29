# Tasks: Model Collections

**Input**: Design documents from `/specs/104-model-collections/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: Included. The contracts name what tests must pin, and the constitution asks for an end-to-end check.

**Design**: The [mockup](mockups/model-collections.html) was approved by the maintainer on 2026-12-29, so UI tasks are not blocked. Anything it does not show is drawn first (T068, T077).

**Paths**: `core/` is `crates/vizier-core/src/`, `http/` is `crates/vizier-http/src/`, `grpc/` is `crates/vizier-grpc/`.

**API** in a task means all of: the REST handler with its OpenAPI annotation, the gRPC handler in `grpc/src/services/`, `UPDATE_PROTO=1 cargo test -p vizier-grpc --test proto_in_sync` with the `.proto` files and `field-numbers.lock` committed, and `just openapi` for `webui/app/api/schema.d.ts`.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run beside the other [P] tasks of its group (other files, nothing unfinished needed)
- **[Story]**: the user story in spec.md

---

## Phase 1: Setup

- [X] T001 Create the matching submodule branches with `just checkout 104-model-collections` (Justfile); confirm the workspace stays on its branch
- [X] T002 [P] Make the test servers in `crates/vizier-core/tests/fixtures/fake_provider.rs`: a local OpenAI-shaped HTTP server that can answer with text, answer with a tool call, return a given status and body, never answer, or answer with a fixed token, and that records the requests it got (research R15)

---

## Phase 2: Foundational (needed by every story)

- [X] T003 Create `core/llm/failure.rs`: `Failure { cause, move_on, pause, message }` and one function from `&LlmError` to it, following the table in research R4. Text markers for credit, unknown model, context length and moderation sit in one list. Unit tests with one real error body per provider and cause
- [X] T004 Use it in `complete_with_retries` in `core/llm/model.rs`: add a typed variant that returns `Failure`, and keep `complete_until` returning the same text as before, so `ErrorKind::classify` and every existing test in the file pass unchanged
- [X] T005 [P] Create the types in `core/schema/collection.rs`: `Collection`, `CollectionModel` (with `kind`), `Rule`, `RealModel`, with the validation in data-model.md as pure functions and unit tests, and register it in `core/schema/mod.rs`
- [X] T006 Add `CollectionStorage` in `core/storage/collection.rs` (list, get, upsert, delete), its implementation in `core/storage/sqlite/collection.rs`, the pass-through in `core/storage/mod.rs`, the `model_collection` table in `core/storage/sqlite/mod.rs`, and `core/storage/sql/postgres/migrations/0037_model_collections.sql` registered in `core/storage/sql/postgres/migrate.rs`; round-trip test
- [X] T007 [P] Refuse the id prefix `collection.` for custom providers in `core/service/custom_providers.rs`, and add `ProviderId::is_collection()` in `core/config/provider.rs`; tests

**Checkpoint**: behaviour is unchanged and all tests pass.

---

## Phase 3: User Story 1 - Put chosen models under one name (P1) ðŸŽ¯ MVP

**Goal**: An administrator makes a collection and people choose its models like any other.

**Independent Test**: quickstart section 1.

### Tests

- [X] T008 [P] [US1] In `crates/vizier-core/tests/collections_e2e.rs`: an agent on a collection model answers through its real model; changing that model applies to the next message while a running reply finishes on the old one; renames change nothing; a deleted collection gives "no longer exists" and the agent still starts
- [X] T009 [P] [US1] In `core/service/collections.rs` tests: only `settings:providers` may write; each broken rule is refused naming the field; ids sent back are kept; delete, and saving without a model in use, answer `409` naming the agents until confirmed

### Engine

- [X] T010 [US1] In `core/agents/agent/model/mod.rs`, let `VizierModel` hold a list of candidates and the index in use; `info`, `model_ref`, `context_window` and `record` read the one in use. A real choice is a list of one. Existing tests stay unchanged
- [X] T011 [US1] In `VizierModel::for_choice`, open a collection from storage and build its usual model; `choice()` keeps the collection's pair. A missing collection or model gives a `VizierModel` that only answers with that error (research R12)
- [X] T012 [US1] In `core/agents/agent/mod.rs`, make `model_of` build a collection for each piece of work and never reuse `self.model` for one; cache built real models by (provider, model, effort) on the agent
- [X] T013 [US1] Replace direct uses of `self.model` for work with the chat model of the moment: `generate_handover_message` and `replay` in `core/agents/agent/mod.rs`, their callers in `core/agents/process.rs`, and `core/agents/agent/side_chat.rs`
- [X] T014 [P] [US1] In `core/agents/process.rs` (`save_dream_entry`), record the model that ran, not the configured pair

### Service and API

- [X] T015 [US1] Create `core/service/collections.rs`: list, get, create, update, delete, with `agents`, `providers`, `used_by` and `unavailable` as in contracts/rest-api.md. Use counts cover chat, activities, `read_image` and trigger triage. Accept only `kind: chat`, one step and no rules until US2, US3 and US6 lift each limit
- [X] T016 [US1] In `core/service/usage.rs`, make `used_by_all`, `restart_users` and `check_in_use` count agents that reach a provider through a collection; do the same for `providers_in_use` in `core/catalogue/refresh.rs` and the entry check in `core/service/providers_sso.rs`; tests
- [X] T017 [US1] In `core/service/catalogue.rs`, list collections with `origin: collection` under `kind=chat`, list their models in `models_for`, and accept them in `validate_chat_model_override`; add `ProviderOrigin::Collection` in `core/catalogue/mod.rs`; tests that other kinds leave them out
- [X] T018 [US1] API for the five collection operations in `http/api/v1/collections.rs` (routes in `http/api/v1/mod.rs`) and the changed catalogue answers in `http/api/v1/catalogue.rs`

### Interface

- [X] T019 [P] [US1] Build `CollectionMark` (the letter tile) and `CollectionModelEditor` in `design/src/components/`, with stories for one model, fallbacks, rules, warnings, both themes and phone width, matching the mockup
- [X] T020 [US1] Add collection calls in `webui/app/api/endpoints/collections.ts` and make `webui/app/lib/catalogue.ts` give collections their mark and names
- [X] T021 [US1] Add the Collections section to `webui/app/routes/settings-providers.tsx`, and leave collections out of the list of connected providers
- [X] T022 [US1] Add `webui/app/routes/settings-collection.tsx` at `settings/collections/:collectionId` in `webui/app/routes.ts`: models, rename, save and discard, "How it chooses", delete with the agents named; vitest for save, discard and the delete warning
- [X] T023 [US1] Show collections in the pickers: `webui/app/screens/chat/modelChoices.tsx` (the left column, and the real model or "Chosen per message" on the right) and `webui/app/screens/agents/ModelSelect.tsx`; show the names, never the ids, wherever an agent's model is printed; extend `modelChoices.test.tsx`

**Checkpoint**: collections of single models work end to end and can be merged.

---

## Phase 4: User Story 2 - Keep answering when a model fails (P1)

**Goal**: The next able model answers when one fails.

**Independent Test**: quickstart section 2.

### Tests

- [X] T024 [P] [US2] In `collections_e2e.rs`: each cause that moves on (429, 503, closed port, never answers, 401, 402, 404, context length) gives the fallback's reply; moderation and other 400s do not; all failing gives one error that lists every model and cause
- [X] T025 [P] [US2] In `collections_e2e.rs`: a paused model gets no request while another is left; all paused are tried in order; a direct choice of a paused model reaches it; a restart clears pauses; stopping the reply tries nothing more and pauses nothing
- [X] T026 [P] [US2] In `collections_e2e.rs`: a 503 after a tool call; the tool ran once, the second model wrote the answer, its request holds no reasoning or `provider_data` of the first, and history names a writer for each step

### Implementation

- [X] T027 [P] [US2] Create `core/collections/pauses.rs`: `ModelPauses` (5 minutes, per provider and model) with a clock tests can move; put it on `VizierDependencies` in `core/dependencies.rs`; clear it on `AgentCommand::Restart` in `core/agents/mod.rs`
- [X] T028 [US2] Create `core/collections/route.rs`: the candidate order in data-model.md, with "able" given by the caller, causes for those passed over, and all-paused handling; table tests
- [X] T029 [US2] Build every candidate in `VizierModel::for_choice`; one that cannot be built is passed over as `not_connected`. Able by images and by size (research R7), with the estimate from the last reply's `current_context_size` plus `estimate_tokens`
- [X] T030 [US2] In `core/llm/model.rs`, add the limits for when another able model is left: no repeat after a timeout, no `Retry-After` over 10 seconds, and at most half of the remaining time (research R5); tests with a paused tokio clock
- [X] T031 [US2] Move down the list in `VizierModel::complete_until` as in contracts/model-choice.md, pausing where the failure says so, removing foreign reasoning, and keeping the first words of the last failure in the final error
- [X] T032 [US2] After a move, strip the working history in `prompt_with` and `unattended_prompt` in `core/agents/agent/mod.rs`, and point `StepRecorder` in `core/agents/steps.rs` at the new writer; `full_history` stays whole
- [X] T033 [US2] When a message read mid-turn (`read_steered`) brings an image the model in use cannot read, move to the next able one in `core/agents/agent/mod.rs`; test
- [X] T034 [US2] Add `route` and `also_used` to `VizierResponseStats` in `core/schema/response.rs`, and fill them for chat, unattended work and side chats; old replies still load; API
- [X] T035 [US2] Allow more than one step in `core/service/collections.rs`, and turn on fallbacks and the "is skipped" line in `webui/app/routes/settings-collection.tsx`
- [X] T036 [US2] **Live**: quickstart section 6. If Gemini refuses, send the documented placeholder for calls without a signature in `core/llm/dialect/gemini.rs`, with a golden test. Needs the maintainer's keys

**Checkpoint**: fallback works for every kind of work.

---

## Phase 5: User Story 3 - Send each message to the model that suits it (P1)

**Goal**: Rules choose the model for each message.

**Independent Test**: quickstart section 4.

### Tests

- [X] T037 [P] [US3] In `core/collections/route.rs` tests: first fit wins; a rule whose model is not able is passed over; a rule's model that is paused gives way to the usual one; the reader is asked only when the walk reaches a topic rule
- [X] T038 [P] [US3] In `collections_e2e.rs`, with the fixed-token server as reader: a number, `F`, `0`, nonsense, an error and no answer for 5 seconds; `F` keeps the earlier choice even when a fallback wrote that reply; the model stays the same through a reply of many steps; reflections and checkpoints ask no reader

### Implementation

- [X] T039 [P] [US3] Create `core/collections/reader.rs`: the request in contracts/model-choice.md, with the cuts of research R9 and a fence the text cannot close, and a strict reading of the answer; unit tests, a message that tries to give orders among them
- [X] T040 [US3] Walk the rules in `core/collections/route.rs`: `images`, `long_chat`, `topic` and follow-ups, given the message, the earlier messages and the last `route.chosen`
- [X] T041 [US3] Add `UsagePurpose::Routing` in `core/agents/agent/model/usage.rs`, counted under the turn's activity, and call the reader once, without retries, for 5 seconds; its failures pause it but slowness does not
- [X] T042 [US3] Pass the message to the choice in `core/agents/agent/mod.rs` (`chat_turn`, for people, tasks, triggers, consultations and workers) and `side_chat.rs`; pass none for reflections, dreams, checkpoints, `read_image` and triage; choose after a voice message has been written out
- [X] T043 [US3] At the end of a reply, measure `maybe_checkpoint` in `core/agents/agent/mod.rs` against the largest window among the usual model and the long-chat rules' models; in the middle of a reply, against the model in use (research R8); test with a 200k usual model
- [X] T044 [US3] Allow rules and a reader in `core/service/collections.rs`, and turn on the rule editor in `webui/app/routes/settings-collection.tsx`, with "never applies" and "passed over" lines; vitest
- [X] T045 [US3] **Live**: write 50 messages with their intended topic in `crates/vizier-core/tests/fixtures/topics.json` and an ignored test that runs them against a real reader; at least 45 must match. Needs the maintainer's keys

**Checkpoint**: the three P1 stories are complete.

---

## Phase 6: User Story 4 - Limit what a role can use (P2)

**Goal**: A role allows some collections and providers, and other work stops.

**Independent Test**: quickstart section 5.

### Tests

- [X] T046 [P] [US4] In `core/model_access.rs` tests: system role, no owner, an owner whose account is gone, every provider, a list, an empty list, an id that no longer exists, and a storage error, which refuses
- [X] T047 [P] [US4] In `crates/vizier-core/tests/roles.rs`: every way to set a model is refused (create, change, import, Metavizier patch, chat override on REST and socket, activities, `read_image`, triage), an unchanged value is not, and every kind of work is refused at run time after the limit is saved
- [X] T048 [P] [US4] In `collections_e2e.rs`: a reply in progress finishes; chat stops while learning runs, and the other way round; a scheduled run is recorded as failed with the reason; lifting the limit brings all back without a restart

### Engine and service

- [X] T049 [US4] Add `Role.models` in `core/storage/user.rs` and `core/storage/sqlite/user.rs`, the column with `add_column_if_missing` in `core/storage/sqlite/mod.rs` and in `0037_model_collections.sql`; deleting a collection removes its id from every role
- [X] T050 [US4] Create `core/model_access.rs` as in research R11
- [X] T051 [US4] Make `VizierModel::for_choice` take who the work is for (the agent's owner, or the person who chose) and check it before opening the collection; update its callers in `core/agents/agent/mod.rs`, `core/agents/tools/mod.rs` and `core/triggers/triage.rs`. A chat override uses `req.sender`; a hired worker uses `principal_user_id`
- [X] T052 [US4] Add `ErrorKind::ModelNotAllowed` in `core/schema/response.rs` with its label and `classify`, and use it for turns that cannot start in `core/agents/agent/mod.rs`; a short text for Discord, Telegram and WhatsApp in `core/channels/`; a reflection stays due without counting as a failure in `core/agents/process.rs`
- [X] T053 [US4] Check models that change in `core/service/agents.rs`, `core/service/agent_patch.rs`, `core/service/triggers.rs`, `core/service/topics.rs` and `core/agent_file/inspect.rs`, with code `model_not_allowed`
- [X] T054 [US4] Compute `stopped_work` for agent responses in `core/service/agents.rs`
- [X] T055 [US4] Take and give `models` in `core/service/roles.rs` (left out on update means unchanged; refused for the system role) and add the model check that lists agents without saving
- [X] T056 [US4] Narrow the catalogue in `core/service/catalogue.rs` to what the caller, or the owner with `for_agent`, may use
- [X] T057 [US4] API for T052 to T056 in `http/api/v1/auth.rs`, `http/api/v1/catalogue.rs`, `http/api/v1/agents/mod.rs` and `http/topic.rs`

### Interface

- [X] T058 [P] [US4] Add the stopped state to `Composer` in `design/src/components/Composer/`, with stories for the owner and for someone the agent is shared with
- [X] T059 [US4] Add the Models section to `webui/app/routes/settings-role.tsx`: every provider or only these, the switches, and the agents that will stop or have stopped, asked from the model check as the switches change; vitest
- [X] T060 [US4] Use the stopped state in `webui/app/screens/chat/Composer.tsx`, the new error in `webui/app/screens/chat/ErrorNotice.tsx` and `webui/app/api/frames.ts`, and `for_agent` in `ModelSelect.tsx` and the agent's config; vitest
- [X] T061 [US4] Show which roles allow a collection in `webui/app/routes/settings-collection.tsx`

**Checkpoint**: limits hold for chat models by every route.

---

## Phase 7: User Story 5 - See which model answered (P3)

**Goal**: A reply says which model answered when a rule or a fallback decided.

**Independent Test**: quickstart section 2, steps 1 and 5.

- [X] T062 [P] [US5] Add the quiet "answered by" fact to the reply's header in `design/src/components/AgentReply/` or `AgentName/`, whichever draws the time, with its reason on hover, on focus and for screen readers; story
- [X] T063 [US5] Fill it from `route` in `webui/app/screens/chat/MessageList.tsx`, with the reasons in plain words in `webui/app/lib/messages.ts`; nothing for the usual model; vitest for a rule, a fallback and an old reply
- [X] T064 [US5] Add the cost of `also_used` to the reply's price in `webui/app/lib/messages.ts` and `MessageList.tsx`, each at its own model's price; vitest
- [X] T065 [P] [US5] In `core/usage/golden_tests.rs`: a reply with a reader, a failed model and a fallback costs the sum of its usage events, and that sum matches `route` and `also_used`

**Checkpoint**: choices are explained and costs add up.

---

## Phase 8: User Story 6 - Make pictures through a collection (P3)

**Goal**: Image models get the same fallback, rules and limits.

**Independent Test**: quickstart section 7.

### Tests

- [X] T066 [P] [US6] In `collections_e2e.rs`, with fake image providers: a fallback gives exactly one saved file, billed to the model that drew; a content refusal tries nothing more; a `references` rule; a model that takes none is skipped; none able is an error; a size is dropped only where it is not understood
- [X] T067 [P] [US6] In `crates/vizier-core/tests/roles.rs`: an image model that is not allowed is refused when saved and when called, while chat goes on

### Design

- [X] T068 [US6] Draw the "Draw pictures" choice with a collection in it, and its stopped state, as a mockup in `mockups/`, and get the maintainer's approval before T074

### Implementation

- [X] T069 [US6] Return the typed failure from the image clients in `core/llm/media/{openai_shaped,venice,huggingface,hyperbolic,bedrock}.rs` through `VizierImageGenModel`, with the image differences of research R20 in `core/llm/failure.rs`; the text people see stays the same; tests per provider body
- [X] T070 [US6] Add to `core/schema/agent.rs`: `ImageGenToolSettings.collection`, `ImageGenProvider::for_provider`, and the table of how many reference images each takes (research R21); tests
- [X] T071 [US6] Open a collection on each call in `VizierImageGen` in `core/image_generation/mod.rs`, using `core/collections/`, with the time limits of research R20 and the `topic` and `references` rules; a real model keeps its single request
- [X] T072 [US6] Add `drawn_by` and `because` to the result in `core/agents/tools/image_gen/mod.rs`, with accurate `///` text; the owner's role is checked on each call
- [X] T073 [US6] Accept `kind: image` in `core/service/collections.rs`; check the setting in `core/service/agents.rs` and `agent_patch.rs`; add `image_gen` to `stopped_work`, the role check and the use counts; `kind=image` and `capability=image` in `core/service/catalogue.rs`; API
- [X] T074 [US6] Offer image collection models in `webui/app/screens/agents/MediaProviderSelect.tsx`, `MediaModelSelect.tsx` and `settings/Abilities.tsx`, with the field in `webui/app/lib/agentForm.ts`; "Add image model" in `settings-collection.tsx`; vitest

**Checkpoint**: collections work for pictures.

---

## Phase 9: User Story 7 - Take collections along with an agent (P3)

**Goal**: An import makes the collections an agent needs, when the person may.

**Independent Test**: quickstart section 8.

### Tests

- [X] T075 [P] [US7] In `crates/vizier-core/tests/agent_file_export.rs`: every place that names a collection is rewritten (agent, activities, `read_image`, `image_gen`, triage), the whole collection goes along, a trigger left out does not bring its own, a deleted collection brings nothing, and the file holds no real id
- [X] T076 [P] [US7] In `crates/vizier-core/tests/agent_file_import.rs`: made when missing; reused by name regardless of case and left unchanged; `model_missing`, `role_providers` and `role_models` make nothing; not made when nothing uses it any more; models that are not connected are kept; a failed import leaves none; a second agent finds the collection of the first; a broken or unknown reference is refused

### Design

- [X] T077 [US7] Draw the import page with a collection that will be made, one that is here, and one that cannot be made, and the export review that names collections, as a mockup in `mockups/`; get the maintainer's approval before T083

### Implementation

- [X] T078 [US7] Add `CollectionRequirement` to `core/agent_file/vizierfile.rs` with its checks, and create `core/agent_file/collections.rs`: the one walk over every model choice in a file, and the rewrite in both directions (research R24)
- [X] T079 [US7] Write collections in `core/agent_file/export.rs` and name them in `ExportSummary` in `core/service/agent_file.rs`
- [X] T080 [US7] Work out `PlannedCollection` in `core/agent_file/inspect.rs`, and let `model_state` and the activity notes answer for a collection
- [X] T081 [US7] On Create, make what is still used and replace the references before the config is checked, in `core/service/agent_file.rs`, through a function in `core/service/collections.rs` that accepts models that are not connected; record what was made in `Staged` and remove it when undoing, in `core/agent_file/import.rs`
- [X] T082 [US7] API for T079 to T081 in `http/api/v1/agents/agent_file.rs`; report collections in the dry run in `crates/vizier/src/cli/agent_file.rs`
- [X] T083 [US7] Show them in `webui/app/screens/agents/export/ReviewStep.tsx`, `webui/app/screens/agents/import/SetupStep.tsx` and `webui/app/routes/agent-import.tsx`, offer one that will be made in the model choices of that page, and handle both in `webui/app/lib/importDraft.ts`; vitest

**Checkpoint**: all seven stories work.

---

## Phase 10: Polish

- [X] T084 [P] Write the docs people read: `docs/src/configuration/providers.md` (collections, fallback, rules, what is sent to the reader), `sharing.md` or the roles page (limits), `tools-embedding.md` (image collections, and that a late picture may be billed), `docs/src/getting-started/moving-an-agent.md` (collections that go along), `docs/src/api-integration/rest-api.md`
- [X] T085 [P] Update `docs/architecture/providers.md` (choosing, failures, pauses) and `docs/architecture/agents.md` (the role check, who it is for), add one line to "Rules that are easy to break" in `CLAUDE.md`, and add the entry points to `docs/feature-map.md`
- [X] T086 [P] Add checklist entries to #82 for the `role.models` column and any other compatibility code (GitHub issue, no file)
- [X] T087 Lint hygiene: zero clippy warnings in the root workspace (Linux or WSL) and in `app/`, `just web-check` clean, no spec or task ids in comments, only new lines formatted
- [X] T088 Run `cargo test --workspace`, the PostgreSQL storage tests with migration `0037`, `proto_in_sync`, `every_operation_served` and `scripts/048-agent-state-read-check.sh`
- [X] T089 Walk [quickstart.md](quickstart.md) on a running binary with dummyplug, sections 1 to 5 and 7 to 9, and note what was and was not run in `specs/104-model-collections/quickstart.md`. The look of the WebUI is checked by the maintainer

---

## Dependencies & Execution Order

```text
Setup â†’ Foundational â†’ US1 â†’ US2 â†’ US3
                        â”‚      â”‚
                        â”‚      â””â†’ US5 (route, also_used)
                        â””â†’ US4 (needs collections only)
US2 + US3 + US4 â†’ US6 â†’ US7 â†’ Polish
```

- T004 needs T003. T006 needs T005.
- **US1**: T010 â†’ T011 â†’ T012 â†’ T013; T015 â†’ T016 to T018; T019 and T020 â†’ T021 to T023.
- **US2**: T027, T028 â†’ T029 â†’ T031 â†’ T032, T033, T034. T030 before T031.
- **US3**: T039, T040 â†’ T041 â†’ T042 â†’ T043.
- **US4**: T049 â†’ T050 â†’ T051 â†’ T052 to T056 â†’ T057 â†’ T059, T060. May start after US1, but T051 and T029 change the same function, so one goes in first.
- **US5**: T063 and T064 need T034. The rule reasons show once US3 is in.
- **US6**: T069 and T070 â†’ T071 â†’ T072, T073 â†’ T074, which also needs T068.
- **US7**: T078 â†’ T079, T080 â†’ T081 â†’ T082 â†’ T083, which also needs T077. Needs US4 for the role check and US6 for image choices.

## Parallel Examples

- **Start**: T002, T005 and T007 beside T003.
- **US1**: T019 (design) beside T010 to T018 (engine and API).
- **US2**: T024 to T027 together. They share `collections_e2e.rs`, so give each its own module.
- **US3**: T037 and T039 together.
- **US4**: T046, T047 and T058 together.
- **After US2**: US5 beside US3.

## Implementation Strategy

1. **First to merge**: Phases 1 to 3. One name for a model that can be changed in one place, useful without the rest.
2. **Then** US2, then US3. These finish what was asked for the first version of routing.
3. **Then** US4, US5, US6 and US7, each its own pull request.

The spec puts all seven stories in the first version, so a release waits for all of them even if they are merged one by one.

T036 and T045 need real keys. They block calling their story done, not the work after it.






