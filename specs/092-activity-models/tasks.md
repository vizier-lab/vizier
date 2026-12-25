# Tasks: Per-Activity Models, Thinking Effort and Saved Reasoning

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: included. The constitution requires dummyplug end-to-end coverage, and the quickstart asks for automated copies.

**Paths**: `core/` = `crates/vizier-core/src/`, `http/` = `crates/vizier-http/src/`.

**Read before starting**: `CLAUDE.md`, `docs/architecture/{providers,agents,scheduler,storage,webui}.md`. Never run `cargo fmt` on the workspace. Comments explain why and never cite spec or task ids.

**Contract refresh** (after any change to a REST type or to `vizier-core`'s public types; the tests refuse a stale file):
1. `just api-lock` → `crates/vizier-http/api.lock.json`
2. `UPDATE_PROTO=1 cargo test -p vizier-grpc --test proto_in_sync` → `crates/vizier-schema/proto/vizier/v1/*.proto` and `field-numbers.lock`
3. `just public-api` → `crates/vizier-core/public-api.txt`

## Phase 1: Setup (catalogue data)

- [X] T001 [P] Add `"reasoning_options"` and `"interleaved"` to `MODEL_FIELDS` in `scripts/catalogue_update.py`, then run it to regenerate `crates/vizier-core/assets/catalogue/`. Regenerating also brings in upstream price and model changes: commit the seed on its own, and fix tests that pin a price or a model there (`cargo test -p vizier-core catalogue`).
- [X] T002 [P] Add `"reasoning_options"` and `"interleaved"` to the `MODEL` list in `trim()` in `core/catalogue/refresh.rs`, extend `trim_keeps_only_the_listed_fields`, and bump `SCHEMA` to 2 in `core/catalogue/cache.rs` so older cached catalogues are ignored.

## Phase 2: Foundational (blocks every story)

- [X] T003 Create `core/llm/effort.rs` with `Effort` (`off|on|minimal|low|medium|high|xhigh|max`, serde lowercase, `JsonSchema`, `ToSchema` behind `utoipa`; its `///` text is shown to people and models) and `ReasoningOption` (`Effort{values}`, `Toggle`, `BudgetTokens{min,max}`; catalogue `none` reads as `off`, `default` and unknown values or types are dropped, never an error). Register the module in `core/llm/mod.rs`.
- [X] T004 Parse `reasoning_options` and `interleaved` (`true` or `{field}`) in `core/catalogue/data.rs` (`RawModel` → fields on `Capabilities`, `#[serde(default)]`), and carry it through `catalogue/aggregate.rs` merging. Test with a fixture holding all three option types and an empty list.
- [X] T005 In `core/llm/effort.rs` add `replace(requested, offered) -> Option<Effort>` (research R2: nearest lower, else lowest; `off` without a switch → lowest level; `on` with levels only → None; a level on a switch-only model → `on`; `on` is never in an offer that has levels; nothing offered → None) with a table test.

**Checkpoint**: effort types and catalogue data exist; nothing sends anything yet.

## Phase 3: User Story 1 - Choose how hard the agent thinks (P1) 🎯 MVP

**Goal**: an agent has a chat effort, offered per model and sent to the provider.

**Independent test**: quickstart steps 1–2.

### Engine

- [X] T006 [US1] In `core/llm/effort.rs` add the route table of [contracts/provider-wire.md](contracts/provider-wire.md): `support(dialect, provider, model entry) -> offered levels` and `request(support, effort) -> Option<ReasoningRequest>`, an enum of ready wire values. Include budgets (research R4: 4096/10240/24576, clamped to `min`/`max` and output cap − 1024, none if below `min`), Anthropic adaptive versus budget (adaptive when values include `max`), Bedrock only for Claude-family models, Azure chat + OpenAI-family offers nothing, `toggle` only for Anthropic, Bedrock, OpenRouter, DeepSeek, Z.ai and Ollama; Gemini's Off only from a budget with `min` 0. A model with both a switch and levels offers `off` plus the levels, no `on`. One table test per row.
- [X] T007 [US1] In `core/llm/resolve.rs` add `effort: Option<Effort>` to `ModelOverrides` and `reasoning: Option<ReasoningRequest>` to `ResolvedModel`; fill it in the catalogue, Bedrock (both providers) and builtin paths. `chatgpt` borrows the `openai` entry with the same model id; `dummyplug` offers `low|medium|high` (a model id ending `-plain`: none), sent as `reasoning_effort` like any Chat Completions provider; `llama-cpp` and custom providers offer none. Put the effective effort on `ModelInfo` (`core/agents/agent/model/mod.rs`).
- [X] T008 [P] [US1] Serialize `reasoning` in `core/llm/dialect/anthropic.rs` and `bedrock.rs` (`additionalModelRequestFields` for Bedrock), with encode tests proving a request without it is unchanged. In budget mode leave `thinking` out when the current tool loop has a tool-calling assistant message without its thinking block, as after a resume (research R6), with a test.
- [X] T009 [P] [US1] Serialize it in `core/llm/dialect/openai_responses.rs` and `gemini.rs` (`generationConfig.thinkingConfig`, keeping `maxOutputTokens`), with encode tests.
- [X] T010 [P] [US1] Serialize it in `core/llm/dialect/openai_chat.rs` (`reasoning_effort`, OpenRouter `reasoning`, DeepSeek/Z.ai `thinking`). Read the reasoning text from `reasoning_content`, else `reasoning`. Also keep a response's `reasoning_details` in the reasoning part's `provider_data` and send it back on that assistant message. Encode and decode tests.
- [X] T011 [P] [US1] In `core/llm/dialect/ollama.rs` send `think` from `reasoning`, keeping `false` when absent; read `thinking.values` from the `/api/show` response alongside the context length, and use it for Ollama support in `core/llm/resolve.rs`.
- [X] T012 [US1] In `core/llm/model.rs`, when a 400 body names the reasoning field that was sent, retry once with `reasoning` removed and `tracing::warn!`. When the retry succeeds, remember the provider and model in memory (shared through the dependencies, not a global) so `support()` offers nothing for them: later calls send no effort and T014's list shows none (research R5). Test the retry, the second call and the emptied offer with the mock transport in `core/llm/transport_tests.rs`.

### Settings, model list, test double

- [X] T013 [US1] Add `effort: Option<Effort>` to `AgentConfig` (`core/schema/agent.rs`; fix every struct literal the compiler reports), pass it into `ModelOverrides` in `core/agents/agent/model/mod.rs::build`, and add it to create/read in `core/service/agents.rs` and patch (`null` clears) in `core/service/agent_patch.rs`.
- [X] T014 [US1] Add `effort: Vec<Effort>` to `ModelCaps` in `core/service/catalogue.rs`, computed by `support()` for every model source (catalogue, builtin, server-listed, typed). For local Ollama, read `/api/show` for the listed models concurrently with a short timeout.
- [X] T015 [US1] Add the `which-model`, `reason` and `what-reasoning` messages of [quickstart.md](quickstart.md) to the `dummyplug` submodule's `src/protocol.mjs` (with a test in its `test/`), reading `model`, `reasoning_effort` and earlier `reasoning_content` from the request body, and document them in `specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`. Run `git submodule update --init dummyplug` first, work on a `092-activity-models` branch there, and move the submodule pin in this repository. (`core/agents/agent/model/dummyplug.rs` is used only by its own unit tests; leave it.)
- [X] T016 [US1] Add quickstart steps 1–2 to `crates/vizier-core/tests/dummyplug_e2e.rs`.
- [X] T017 [P] [US1] Add `effort` to the agent's own management tool in `core/agents/tools/metavizier/agents.rs` and to agent export/import in `core/agent_file/`.

### UI

- [X] T018 [US1] Refresh the contracts (see "Contract refresh" above), raising `API_VERSION`'s minor in `http/lib.rs`. Then, with `just run` up, run `node scripts/openapi.mjs` to refresh `webui/openapi.json` and `webui/app/api/schema.d.ts`; add `effort` to the types in `webui/app/api/endpoints/agents.ts`.
- [X] T019 [US1] Add the chat "Thinking effort" field under the model pair in `webui/app/screens/agents/settings/ModelSection.tsx` (design `Select`; options = Model default + the model's `caps.effort`; disabled "Not on this model" when empty; amber note when the saved level is replaced, per the mockup), wired through `webui/app/lib/agentForm.ts` and `importDraft.ts`. Put the replacement rule in a new `webui/app/lib/effort.ts` with `effort.test.ts` mirroring T005's table.

**Checkpoint**: chat effort works end to end.

## Phase 4: User Story 2 - Give each activity its own model (P1)

**Goal**: learning, scheduled tasks and triggers can each have a model and effort.

**Independent test**: quickstart steps 3, 4, 6, 7, 9.

### Settings, legacy conversion and resolution

- [X] T020 [US2] In `core/schema/agent.rs` add `ActivitySetting { provider?, model?, effort? }`, `Activities { learning, scheduled, triggers }` (empty values not serialized), `Activity` with `Activity::of(&VizierChannelId)` (research R7; exhaustive match), and `AgentConfig::choice_for(activity) -> RunChoice { provider, model, effort, chat_model: bool }` per [data-model.md](data-model.md). Unit tests for every inheritance case.
- [X] T021 [US4] In `core/schema/agent.rs` read legacy `dream_provider`/`dream_model` into `activities.learning` when it has no model (one deserialization conversion covering stored rows and agent files; nothing written back under the old names, no startup migration). Remove the two fields from `AgentConfig` and point every user (dreams, the dream journal, usage, SSO, catalogue refresh, agent file export) at `choice_for(Learning)`, so dream models work from this commit on. Tests: stored row, `.vizier` import, both forms present (new one wins).
- [X] T022 [US4] In `core/service/agents.rs`, `agent_patch.rs`, `dream.rs` and the metavizier tool keep accepting `dream_provider`/`dream_model` as input (ignored when the request carries `activities.learning`) and keep returning them, mirroring learning. Tests, including a full read sent back as an update.
- [X] T023 [US2] In `core/agents/agent/model/mod.rs` build a `VizierModel` from a `RunChoice`; apply the agent's `context_window`/`max_tokens` only when provider and model equal the chat ones (research R11). Reuse `self.model` when the choice equals the chat setting.
- [X] T024 [US2] In `core/agents/agent/mod.rs::chat_turn` choose the turn's model from the session's activity (an override still wins). A model that can't be built ends the turn with `ErrorKind::ProviderUnavailable` naming the activity and model; no fallback.
- [X] T025 [US2] Use the learning choice, with its effort, in `dream_turn` (`core/agents/agent/mod.rs`) and `reflect_inner` (`core/agents/agent/reflect.rs`), and make `save_dream_entry` in `core/agents/process.rs` record what actually ran (also `core/service/dream.rs`).
- [X] T026 [US2] Add `AgentConfig::providers_in_use()` and use it in `core/service/usage.rs`, `core/service/providers_sso.rs`, `core/catalogue/refresh.rs`; extend `core/provider_migration.rs` to rewrite `activities.*.provider`.
- [X] T027 [US2] Add `AgentConfig::models_in_use()` and use it where only the chat model is looked at today: download each distinct local Ollama model in `core/agents/supervisor.rs::assemble` (a failed download of an activity's own model is logged and fails only that activity's runs, not the agent), and check every model in `agent_warnings` (`core/catalogue/mod.rs`, called with the matching custom provider from `core/service/agents.rs::saved_with_warnings`), naming the activity. Tests.

### Subagents inherit the hiring turn

- [X] T028 [US2] Add `run_choice: Option<RunChoice>` to `Subagent` (`core/schema/subagent.rs`); store it in a new nullable column through `add_column_if_missing` in `core/storage/sqlite/mod.rs`, a new `core/storage/sql/postgres/migrations/0033_subagent_run_choice.sql` (register it as the others are), and `COLUMNS`/`from_row`/`open_subagents` in `core/storage/sqlite/subagent.rs`.
- [X] T029 [US2] Put the turn's `RunChoice` on `ToolContext` (`core/agents/tools/mod.rs`; set at its three construction sites in `core/agents/agent/mod.rs`), record it on hired rows in `core/agents/subagents.rs` (none for consultations), and have a worker's turns use the row's choice, including replies, follow-ups and resumed turns.

### Surfaces

- [X] T030 [US2] Add `activities` to create/read/patch in `core/service/agents.rs` and `core/service/agent_patch.rs` (`provider`+`model` both or neither, validated like the dream pair is today; `null` clears), with tests.
- [X] T031 [P] [US2] Add `activities` to `core/agents/tools/metavizier/agents.rs` and `core/agent_file/`; check agent change history shows them.
- [X] T032 [US2] On agent import, add a plan note for each activity whose provider isn't connected here (`PlanNote` in `core/agent_file/inspect.rs`; the check in `core/service/agent_file.rs` still refuses only for the chat provider), and show it on the import page (`webui/app/routes/agent-new.tsx`, `api/endpoints/agentFile.ts`). Tests.
- [X] T033 [US2] Add quickstart steps 3, 4, 6, 7, 9 to `crates/vizier-core/tests/dummyplug_e2e.rs` (webhook parts in `triggers_e2e.rs`).

### UI

- [X] T034 [US2] Refresh the contracts, regenerate the API types (`node scripts/openapi.mjs`) and add `activities` to `webui/app/api/endpoints/agents.ts`, `lib/agentForm.ts`, `lib/importDraft.ts` with `agentForm.test.ts` cases.
- [X] T035 [US2] Create `webui/app/screens/agents/settings/OtherActivities.tsx`, used by `ModelSection.tsx`: three design `SettingsFold` rows (Learning, Scheduled tasks, Triggers), each summarised ("Same as chat", "Chat's model, Low", or the model name) and holding Model (Same as chat / Another model + `ModelSelect compact`) and Thinking effort. The Learning body says that a different model or effort from chat reads each chat again at full price. Unavailable effort and replaced levels as in T019.
- [X] T036 [US2] Remove the dream "With" select and its model picker from `webui/app/screens/agents/settings/Abilities.tsx` and the dream-follows-chat copying in `ModelSection.tsx` and `guided/ModelPage.tsx`; point the dream row's note at Model, Learning. Update `Abilities.test.tsx` and `AgentSettings.test.tsx`.

**Checkpoint**: all four activities are configurable and recorded correctly.

## Phase 5: User Story 4 - Keep existing setups working (P2)

Ships with Phase 4. Its conversion and old input names are done there, right after the new settings exist, so no commit in between loses a dream model.

**Goal**: old dream models become the Learning model, everywhere they can arrive.

**Independent test**: quickstart step 8.

- [X] T037 [US4] Add quickstart step 8 as automated tests: a stored agent with a dream model in `crates/vizier-core/tests/dummyplug_e2e.rs`, an exported one in `crates/vizier-core/tests/agent_file_import.rs`.
- [ ] T038 [US4] Add checklist entries to GitHub issue #82 for the legacy dream fields and the `subagent.run_choice` column (ask the user before posting). **Open**: waits for the user's yes.

## Phase 6: User Story 3 - Change effort for one conversation (P2)

**Goal**: an effort override in the message box, beside the model override.

**Independent test**: quickstart step 5.

### Engine

- [X] T039 [US3] Add `effort_override: Option<Effort>` to `VizierRequest` (`core/schema/request.rs`) and `ChatRequest` (`core/service/agents.rs`); apply it in `chat_turn` over the activity choice (a model override without it keeps chat effort). It is part of the turn's `RunChoice`, so subagents get it.
- [X] T040 [US3] Gate it exactly like `model_override` in `http/topic.rs` and the REST path in `core/service/agents.rs` (same authorization, same error codes, WebUI chat and audio chat only, either field alone triggers the check). Live voice (`core/live_voice/session.rs`) carries neither override and is left as it is. Tests including a user without `agents:model_override`.
- [X] T041 [US3] Add quickstart step 5 to `crates/vizier-core/tests/dummyplug_e2e.rs`.

### Design, then UI

- [X] T042 [US3] Build `design/src/components/EffortControl/` (`EffortControl.tsx`, `.stories.tsx`, `index.ts`, exported from the package), the picker's foot: the level's name at the left, a thin slider with one dot per level (a native `range` input over a drawn 3px track and 14px handle, with a grab area at least 40px tall), and a plain-text Reset at the right when something is changed. States: up to seven levels, off/on only, no level in force ("Default", no handle), a replaced level (amber note), "No thinking effort on this model". Arrow keys move one level and the level's name is announced. Match [the mockup](mockups/composer-picker.html) in both themes.
- [X] T043 [P] [US3] In `design/src/components/ContextRing/ContextRing.tsx` give `ContextButton` an optional level shown beside the ring and in its label and tooltip, and redraw `ContextMeter` with the percentage first, the amount at the right and a 6px bar, per the mockup. Update their stories, and the message box rule in `DESIGN.md` (the level beside the ring, the picker's layout).
- [X] T044 [US3] In `design/src/components/Picker/Picker.tsx` add an optional rail of choices at the left of the list (scrolls on its own, each named for assistive tech and in a tooltip, 44px targets in a sheet) and an option to stay open after a choice, with a story. Other pickers are unchanged.
- [X] T045 [US3] Refresh the contracts and regenerate the API types, then store the effort override with the model override in `webui/app/lib/modelOverride.ts` (old saved values still read; either may be alone) and send `effort_override` from `webui/app/stores/turns.ts` and `api/frames.ts`; tests.
- [X] T046 [US3] Rebuild the list in `webui/app/screens/chat/modelChoices.tsx` and `ModelOverridePicker.tsx` per [the mockup](mockups/composer-picker.html): `ContextMeter` on top, search, a rail of provider logos (hidden with one provider; opens on the provider in use), one-line rows with the model's name, `EffortControl` as the footer (levels of the chosen model, else the agent's). Search covers every provider and names it on each result. Show the model id where two models of a provider share a name, and in the row's tooltip. The "Agent default" row goes: the agent's own model carries that label, is listed even when the catalogue lacks it, and choosing it clears the model override but keeps a chosen effort. Reset clears both. The picker stays open after a model is chosen, so its effort can be set. Wire `ChatView.tsx`; offered only when the person may override. Extend `ModelOverridePicker.test.tsx`.
- [X] T047 [US3] Give companion mode's model list the same rail, rows and `EffortControl` in `webui/app/screens/companion/Lists.tsx` and `Talk.tsx`, opening in place as its other lists do.

## Phase 7: User Story 5 - See what the model was thinking (P2)

**Goal**: the model's own reasoning is saved with each step and shown as a thought in the activity trail.

**Independent test**: quickstart steps 10–12.

Needs Phases 1–3 only.

### Engine

- [ ] T048 [US5] With a DeepSeek key from the user, run two tool-using turns at Model default on a build without this phase and record whether the second is refused (research R14). If it is, tell the user: it is a bug in released versions that may deserve its own fix. Without a key, say it was not checked and go on. **Not checked**: no key.
- [X] T049 [US5] In `core/schema/history.rs` add `SessionHistoryContent::Reasoning { text, provider, model }`. `messages_to_history_entries` takes the model that wrote the messages and emits one entry per assistant message with non-blank reasoning text, first, joining several parts with a blank line; `searchable_text` stays `None`; `history_entries_to_messages` leaves it out unless told what the model takes back. Fix every exhaustive match (`content_type_discriminant`, `core/storage/fs/history.rs`, `core/learning/`, `core/agents/tools/history.rs`, `core/notifications/`), leaving reasoning out of each reader. Replace the "never persisted" comments here and in `core/llm/types.rs`. Tests: order, joining, blank and redacted parts, replay with it off gives the same messages as without the entry.
- [X] T050 [US5] Record it in `core/agents/steps.rs` (`entries_for` and `StepRecorder` know the turn's provider and model, and `recorded` still counts entries one to one, also after a resume) and `core/agents/agent/mod.rs`: with each tool round, and for the closing completion just before its `Response`, including a turn ended by a tool, a wrap-up reply and a failed turn. Side chats save nothing (`records_session_activity`; extend `btw_tests`). Channels get no new response.
- [X] T051 [US5] In `core/llm/resolve.rs` put on `ResolvedModel` whether the model takes `reasoning_content` back (`interleaved.field` on the Chat Completions dialect, and `dummyplug`). Pass it with the provider and model to `history_entries_to_messages` wherever history is sent to a model: `chat_turn` (history and resumed steps), `reflect.rs`, `side_chat.rs` and the handover in `core/agents/process.rs`. `openai_chat.rs` already writes `reasoning_content`. Test that a different model, and every other dialect, gets none.
- [X] T052 [US5] Ask for readable reasoning per the table in [contracts/provider-wire.md](contracts/provider-wire.md): decide it in `core/llm/effort.rs`, serialize it in `core/llm/dialect/{anthropic,bedrock,openai_responses,gemini}.rs`, and extend T012's retry so a 400 naming that field drops it before effort, remembered separately. Tests per row, including that a Claude model with a switch is sent no `thinking` at Model default.
- [X] T053 [US5] Add quickstart steps 10–12 to `crates/vizier-core/tests/dummyplug_e2e.rs` (search and side chat included; the share part is covered in T055).

### UI

- [X] T054 [US5] Refresh the contracts and regenerate the API types; add `Reasoning` to `ChatMessage` in `webui/app/api/frames.ts` and map it to the `thought` event in `historyEvent` (`webui/app/lib/trail.ts`), so live and reloaded trails match and a reply without tools gets a trail. In `webui/app/screens/chat/Trail.tsx` draw a thought's text with the chat's own prose renderer, since providers return Markdown. Check chat, the subagent panel, task runs and the companion's trail. Tests in `trail.test.ts`, including a reasoning-only turn and one stopped after its reasoning.
- [X] T055 [P] [US5] Add `Reasoning: 'never'` to `HISTORY_KINDS` in `webui/app/lib/share/kinds.ts` and count it in `removals.reasoning` in `serialize.ts`; extend the share fixture and tests with the trail on and off.

**Checkpoint**: a turn's thoughts are the same live and after a reload.

## Phase 8: Polish

- [X] T056 [P] Update `docs/src/configuration/agents.md` (effort, activities, remove the dream fields, keep `thinking_depth` distinct, say that reflections now follow the former dream model, and that a Learning model or effort different from chat reads each chat again at full price) and `providers.md`; `docs/src/configuration/sharing.md` (the model's reasoning is never shared); `docs/src/api-integration/rest-api.md` (the `Reasoning` entry and frame, and that `thinking` carries the `think` tool's thoughts).
- [X] T057 [P] Update `docs/architecture/providers.md` (where effort is decided, the retry, the cache schema, readable reasoning, which models get it back, and that newer Claude models' notes between tool calls arrive as thoughts, research R15), `agents.md` (the `Reasoning` step) and `docs/feature-map.md` (`llm/effort.rs`, `OtherActivities.tsx`, `EffortControl`, saved reasoning).
- [X] T058 Run `cargo test --workspace`, `cargo clippy --workspace --all-targets` (zero warnings, also in `app/`), `just web-check`, and `cargo test -p vizier-core --no-default-features`. Also `cargo test -p vizier --no-default-features --features <role>` for `role-worker`, `role-gateway-http` and `role-gateway-grpc`, or label the PR `full-ci`, which builds every flag and role alone.
- [X] T059 Walk every step of `quickstart.md` on a running build, including step 13 in both themes and at 390px.
- [ ] T060 With keys the user provides, run the live checks in `quickstart.md`; confirm Gemini's (`includeThoughts` too) and xAI's field names and correct `llm/effort.rs` and `contracts/provider-wire.md` if wrong. If DeepSeek refuses a turn whose history lacks reasoning, follow research R14. Report any provider not checked. **Not checked**: no keys.

## Dependencies

- Phase 1 → Phase 2 → US1 → US2 → US4 (same release as US2) → US3 → US5 → Polish.
- US5 needs only US1 and can come right after it.
- US3 needs US1 and T029 (`RunChoice` on `ToolContext`).
- Within US1: T006 → T007 → T008–T012 → T013–T017 → T018 → T019.

## Parallel opportunities

- T001 with T002.
- T008, T009, T010, T011 (one dialect file each).
- T017 alongside T015/T016; T043 and T044 alongside T042; T056 with T057.

## Implementation strategy

**MVP**: Phases 1–3 (T001–T019): effort on the chat model, shippable alone. Then US2 with US4 together, then US3, then US5. Commit after each task or small group with a conventional commit message.
