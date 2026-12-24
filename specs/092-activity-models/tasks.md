# Tasks: Per-Activity Models and Thinking Effort

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: included. The constitution requires dummyplug end-to-end coverage, and the quickstart asks for automated copies.

**Paths**: `core/` = `crates/vizier-core/src/`, `http/` = `crates/vizier-http/src/`.

**Read before starting**: `CLAUDE.md`, `docs/architecture/{providers,agents,scheduler,storage,webui}.md`. Never run `cargo fmt` on the workspace. Comments explain why and never cite spec or task ids.

## Phase 1: Setup (catalogue data)

- [ ] T001 [P] Add `"reasoning_options"` to `MODEL_FIELDS` in `scripts/catalogue_update.py`, then run it to regenerate `crates/vizier-core/assets/catalogue/`. Check the seed diff holds no unrelated breakage (`cargo test -p vizier-core catalogue`).
- [ ] T002 [P] Add `"reasoning_options"` to the `MODEL` list in `trim()` in `core/catalogue/refresh.rs`, extend `trim_keeps_only_the_listed_fields`, and bump `SCHEMA` to 2 in `core/catalogue/cache.rs` so older cached catalogues are ignored.

## Phase 2: Foundational (blocks every story)

- [ ] T003 Create `core/llm/effort.rs` with `Effort` (`off|on|minimal|low|medium|high|xhigh|max`, serde lowercase, `JsonSchema`, `ToSchema` behind `utoipa`; its `///` text is shown to people and models) and `ReasoningOption` (`Effort{values}`, `Toggle`, `BudgetTokens{min,max}`; catalogue `none` reads as `off`, `default` and unknown values or types are dropped, never an error). Register the module in `core/llm/mod.rs`.
- [ ] T004 Parse `reasoning_options` in `core/catalogue/data.rs` (`RawModel` → a field on `Capabilities`, `#[serde(default)]`), and carry it through `catalogue/aggregate.rs` merging. Test with a fixture holding all three option types and an empty list.
- [ ] T005 In `core/llm/effort.rs` add `replace(requested, offered) -> Option<Effort>` (research R2: nearest lower, else lowest; `off` without a switch → lowest level; `on` with levels only → None; a level on a switch-only model → `on`; nothing offered → None) with a table test.

**Checkpoint**: effort types and catalogue data exist; nothing sends anything yet.

## Phase 3: User Story 1 - Choose how hard the agent thinks (P1) 🎯 MVP

**Goal**: an agent has a chat effort, offered per model and sent to the provider.

**Independent test**: quickstart steps 1–2.

### Engine

- [ ] T006 [US1] In `core/llm/effort.rs` add the route table of [contracts/provider-wire.md](contracts/provider-wire.md): `support(dialect, provider, model entry) -> offered levels` and `request(support, effort) -> Option<ReasoningRequest>`, an enum of ready wire values. Include budgets (research R4: 4096/10240/24576, clamped to `min`/`max` and output cap − 1024, none if below `min`), Anthropic adaptive versus budget (adaptive when values include `max`), Bedrock only for Claude-family models, Azure chat + OpenAI-family offers nothing, `toggle` only for Anthropic, Bedrock, OpenRouter, DeepSeek, Z.ai and Ollama. One table test per row.
- [ ] T007 [US1] In `core/llm/resolve.rs` add `effort: Option<Effort>` to `ModelOverrides` and `reasoning: Option<ReasoningRequest>` to `ResolvedModel`; fill it in the catalogue, Bedrock (both providers) and builtin paths. `chatgpt` borrows the `openai` entry with the same model id; `dummyplug` offers `low|medium|high` (model id ending `-switch`: off/on; `-plain`: none); `llama-cpp` and custom providers offer none. Put the effective effort on `ModelInfo` (`core/agents/agent/model/mod.rs`).
- [ ] T008 [P] [US1] Serialize `reasoning` in `core/llm/dialect/anthropic.rs` and `bedrock.rs` (`additionalModelRequestFields` for Bedrock), with encode tests proving a request without it is unchanged.
- [ ] T009 [P] [US1] Serialize it in `core/llm/dialect/openai_responses.rs` and `gemini.rs` (`generationConfig.thinkingConfig`, keeping `maxOutputTokens`), with encode tests.
- [ ] T010 [P] [US1] Serialize it in `core/llm/dialect/openai_chat.rs` (`reasoning_effort`, OpenRouter `reasoning`, DeepSeek/Z.ai `thinking`). Also keep a response's `reasoning_details` in the reasoning part's `provider_data` and send it back on that assistant message. Encode and decode tests.
- [ ] T011 [P] [US1] In `core/llm/dialect/ollama.rs` send `think` from `reasoning`, keeping `false` when absent; read `thinking.values` from the `/api/show` response alongside the context length, and use it for Ollama support in `core/llm/resolve.rs`.
- [ ] T012 [US1] In `core/llm/model.rs`, when a 400 body names the reasoning field that was sent, retry once with `reasoning` removed and `tracing::warn!`. Test with the mock transport in `core/llm/transport_tests.rs`.

### Settings, model list, test double

- [ ] T013 [US1] Add `effort: Option<Effort>` to `AgentConfig` (`core/schema/agent.rs`; fix every struct literal the compiler reports), pass it into `ModelOverrides` in `core/agents/agent/model/mod.rs::build`, and add it to create/read in `core/service/agents.rs` and patch (`null` clears) in `core/service/agent_patch.rs`.
- [ ] T014 [US1] Add `effort: Vec<Effort>` to `ModelCaps` in `core/service/catalogue.rs`, computed by `support()` for every model source (catalogue, builtin, server-listed, typed). For local Ollama, read `/api/show` for the listed models concurrently with a short timeout.
- [ ] T015 [US1] Add the `which-model` message to `core/agents/agent/model/dummyplug.rs` replying `model=<provider>/<model> effort=<level|default>`, and document it in `specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`.
- [ ] T016 [US1] Add quickstart steps 1–2 to `crates/vizier-core/tests/dummyplug_e2e.rs`.
- [ ] T017 [P] [US1] Add `effort` to the agent's own management tool in `core/agents/tools/metavizier/agents.rs` and to agent export/import in `core/agent_file/`.

### UI

- [ ] T018 [US1] With `just run` up, run `node scripts/openapi.mjs` to refresh `webui/openapi.json` and `webui/app/api/schema.d.ts`; add `effort` to the types in `webui/app/api/endpoints/agents.ts`.
- [ ] T019 [US1] Add the chat "Thinking effort" field under the model pair in `webui/app/screens/agents/settings/ModelSection.tsx` (design `Select`; options = Model default + the model's `caps.effort`; disabled "Not on this model" when empty; amber note when the saved level is replaced, per the mockup), wired through `webui/app/lib/agentForm.ts` and `importDraft.ts`. Put the replacement rule in a new `webui/app/lib/effort.ts` with `effort.test.ts` mirroring T005's table.

**Checkpoint**: chat effort works end to end.

## Phase 4: User Story 2 - Give each activity its own model (P1)

**Goal**: learning, scheduled tasks and triggers can each have a model and effort.

**Independent test**: quickstart steps 3, 4, 6, 7, 9.

### Settings and resolution

- [ ] T020 [US2] In `core/schema/agent.rs` add `ActivitySetting { provider?, model?, effort? }`, `Activities { learning, scheduled, triggers }` (empty values not serialized), `Activity` with `Activity::of(&VizierChannelId)` (research R7; exhaustive match), and `AgentConfig::choice_for(activity) -> RunChoice { provider, model, effort, chat_model: bool }` per [data-model.md](data-model.md). Unit tests for every inheritance case.
- [ ] T021 [US2] In `core/agents/agent/model/mod.rs` build a `VizierModel` from a `RunChoice`; apply the agent's `context_window`/`max_tokens` only when provider and model equal the chat ones (research R11). Reuse `self.model` when the choice equals the chat setting.
- [ ] T022 [US2] In `core/agents/agent/mod.rs::chat_turn` choose the turn's model from the session's activity (an override still wins). A model that can't be built ends the turn with `ErrorKind::ProviderUnavailable` naming the activity and model; no fallback.
- [ ] T023 [US2] Use the learning choice in `dream_turn` (`core/agents/agent/mod.rs`) and `reflect_inner` (`core/agents/agent/reflect.rs`), and make `save_dream_entry` in `core/agents/process.rs` record what actually ran (also `core/service/dream.rs`).
- [ ] T024 [US2] Add `AgentConfig::providers_in_use()` and use it in `core/service/usage.rs`, `core/service/providers_sso.rs`, `core/catalogue/refresh.rs`; extend `core/provider_migration.rs` to rewrite `activities.*.provider`.

### Subagents inherit the hiring turn

- [ ] T025 [US2] Add `run_choice: Option<RunChoice>` to `Subagent` (`core/schema/subagent.rs`); store it in a new nullable column through `add_column_if_missing` in `core/storage/sqlite/mod.rs`, a new `core/storage/sql/postgres/migrations/0033_subagent_run_choice.sql` (register it as the others are), and `COLUMNS`/`from_row`/`open_subagents` in `core/storage/sqlite/subagent.rs`.
- [ ] T026 [US2] Put the turn's `RunChoice` on `ToolContext` (`core/agents/tools/mod.rs`; set at its three construction sites in `core/agents/agent/mod.rs`), record it on hired rows in `core/agents/subagents.rs` (none for consultations), and have a worker's turns use the row's choice, including replies, follow-ups and resumed turns.

### Surfaces

- [ ] T027 [US2] Add `activities` to create/read/patch in `core/service/agents.rs` and `core/service/agent_patch.rs` (`provider`+`model` both or neither, validated like the dream pair is today; `null` clears), with tests.
- [ ] T028 [P] [US2] Add `activities` to `core/agents/tools/metavizier/agents.rs` and `core/agent_file/`; check agent change history shows them.
- [ ] T029 [US2] Add quickstart steps 3, 4, 6, 7, 9 to `crates/vizier-core/tests/dummyplug_e2e.rs` (webhook parts in `triggers_e2e.rs`).

### UI

- [ ] T030 [US2] Regenerate the API types (`node scripts/openapi.mjs`) and add `activities` to `webui/app/api/endpoints/agents.ts`, `lib/agentForm.ts`, `lib/importDraft.ts` with `agentForm.test.ts` cases.
- [ ] T031 [US2] Create `webui/app/screens/agents/settings/OtherActivities.tsx`, used by `ModelSection.tsx`: three design `SettingsFold` rows (Learning, Scheduled tasks, Triggers), each summarised ("Same as chat", "Chat's model, Low", or the model name) and holding Model (Same as chat / Another model + `ModelSelect compact`) and Thinking effort. The Learning body says that a different model or effort from chat reads each chat again at full price. Unavailable effort and replaced levels as in T019.
- [ ] T032 [US2] Remove the dream "With" select and its model picker from `webui/app/screens/agents/settings/Abilities.tsx` and the dream-follows-chat copying in `ModelSection.tsx` and `guided/ModelPage.tsx`; point the dream row's note at Model, Learning. Update `Abilities.test.tsx` and `AgentSettings.test.tsx`.

**Checkpoint**: all four activities are configurable and recorded correctly.

## Phase 5: User Story 4 - Keep existing setups working (P2)

Ships with Phase 4, which replaces the dream fields.

**Goal**: old dream models become the Learning model, everywhere they can arrive.

**Independent test**: quickstart step 8.

- [ ] T033 [US4] In `core/schema/agent.rs` read legacy `dream_provider`/`dream_model` into `activities.learning` when it has no model (one deserialization conversion covering stored rows and agent files; nothing written back under the old names, no startup migration). Remove the two fields from `AgentConfig` and fix users. Tests: stored row, `.vizier` import, both forms present (new one wins).
- [ ] T034 [US4] In `core/service/agents.rs`, `agent_patch.rs`, `dream.rs` and the metavizier tool keep accepting `dream_provider`/`dream_model` as input (refused together with `activities.learning`) and keep returning them, mirroring learning. Tests.
- [ ] T035 [US4] Add checklist entries to GitHub issue #82 for the legacy dream fields and the `subagent.run_choice` column (ask the user before posting).

## Phase 6: User Story 3 - Change effort for one conversation (P2)

**Goal**: an effort override in the message box, beside the model override.

**Independent test**: quickstart step 5.

### Engine

- [ ] T036 [US3] Add `effort_override: Option<Effort>` to `VizierRequest` (`core/schema/request.rs`) and `ChatRequest` (`core/service/agents.rs`); apply it in `chat_turn` over the activity choice (a model override without it keeps chat effort). It is part of the turn's `RunChoice`, so subagents get it.
- [ ] T037 [US3] Gate it exactly like `model_override` in `http/topic.rs` and the REST path in `core/service/agents.rs` (same authorization, same error codes, WebUI chat and audio chat only, either field alone triggers the check). Tests including a user without `agents:model_override`.
- [ ] T038 [US3] Add quickstart step 5 to `crates/vizier-core/tests/dummyplug_e2e.rs`.

### Design, then UI

- [ ] T039 [US3] Build `design/src/components/EffortControl/` (`EffortControl.tsx`, `.stories.tsx`, `index.ts`, exported from the package): label, segmented levels using `Segment`, the level in force marked, Reset when overridden, "Model default" when none is in force, off/on only, "Not on this model", amber note; 44px targets on phones; match [the mockup](mockups/models-and-effort.html) in both themes.
- [ ] T040 [P] [US3] Give `ContextButton` in `design/src/components/ContextRing/ContextRing.tsx` an optional level shown beside the ring and in its label and tooltip, with a story.
- [ ] T041 [US3] Store the effort override with the model override in `webui/app/lib/modelOverride.ts` (old saved values still read; either may be alone) and send `effort_override` from `webui/app/stores/turns.ts` and `api/frames.ts`; tests.
- [ ] T042 [US3] Put `EffortControl` in the `Picker` header in `webui/app/screens/chat/ModelOverridePicker.tsx` (levels of the chosen model, else the agent's) and wire `ChatView.tsx`; offered only when the person may override. Extend `ModelOverridePicker.test.tsx`.
- [ ] T043 [US3] Add the same control to companion mode's model list in `webui/app/screens/companion/Lists.tsx` and `Talk.tsx`.

## Phase 7: Polish

- [ ] T044 [P] Update `docs/src/configuration/agents.md` (effort, activities, remove the dream fields, keep `thinking_depth` distinct) and `providers.md`.
- [ ] T045 [P] Update `docs/architecture/providers.md` (where effort is decided, the retry, the cache schema) and `docs/feature-map.md` (`llm/effort.rs`, `OtherActivities.tsx`, `EffortControl`).
- [ ] T046 Run `cargo test --workspace`, `cargo clippy --workspace --all-targets` (zero warnings, also in `app/`), `just web-check`, and `cargo test -p vizier-core --no-default-features`.
- [ ] T047 Walk every step of `quickstart.md` on a running build, including step 10 in both themes and at 390px.
- [ ] T048 With keys the user provides, run the live checks in `quickstart.md`; confirm Gemini's and xAI's field names and correct `llm/effort.rs` and `contracts/provider-wire.md` if wrong. Report any provider not checked.

## Dependencies

- Phase 1 → Phase 2 → US1 → US2 → US4 (same release as US2) → US3 → Polish.
- US3 needs US1 and T026 (`RunChoice` on `ToolContext`).
- Within US1: T006 → T007 → T008–T012 → T013–T017 → T018 → T019.

## Parallel opportunities

- T001 with T002.
- T008, T009, T010, T011 (one dialect file each).
- T017 alongside T015/T016; T040 alongside T039; T044 with T045.

## Implementation strategy

**MVP**: Phases 1–3 (T001–T019): effort on the chat model, shippable alone. Then US2 with US4 together, then US3. Commit after each task or small group with a conventional commit message.
