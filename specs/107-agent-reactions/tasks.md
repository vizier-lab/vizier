---

description: "Task list for agent reactions"
---

# Tasks: Agent Reactions

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: included. The constitution requires a dummyplug end-to-end check for agent-observable changes, and every fenced write has a `fence_tests` row.

**Paths**: relative to the repository root. `CORE` = `crates/vizier-core/src`.

**Rules for every task**: never run `cargo fmt` on the workspace; no spec or task ids in code comments; conventional commits; no `unwrap()` outside tests.

## Phase 1: Setup

- [ ] T001 Run `just install` at the repository root, then `git submodule update --init dummyplug` and create branch `107-agent-reactions` inside `dummyplug/` (the spec-branch rule: same name in each submodule touched). Confirm `cargo test -p vizier-core --lib storage::sqlite::reaction` passes before any change.

---

## Phase 2: Foundational (blocks every story)

**Goal**: a reaction record knows whether a person or an agent made it, and the one ingest path accepts an agent on a person's message.

- [ ] T002 In `CORE/schema/request.rs`, add `ReactorKind { Person, Agent }` (serde `snake_case`, default `Person`, derives matching `ReactionEntry`, including `utoipa::ToSchema` behind the feature) and `#[serde(default)] pub kind: ReactorKind` on `ReactionEntry`. In `CORE/storage/reaction.rs`, add `kind: ReactorKind` to `Reactor` and change `remove_reaction` in the trait and in the `VizierStorage` impl to take `&Reactor` instead of `reactor_id: &str`.
- [ ] T003 In `init_reaction_schema` (`CORE/storage/sqlite/mod.rs`), give `message_reaction` the column `reactor_kind TEXT NOT NULL DEFAULT 'person'` and the primary key `(history_uid, reactor_kind, reactor_id, emoji)`. When an existing table has no `reactor_kind` (check `pragma_table_info`), rebuild it in one transaction (create new, `INSERT ... SELECT` with `'person'`, drop, rename, recreate `idx_reaction_uid`), logging and retrying next start on failure rather than blocking startup. Keep the existing blob-to-table migration working.
- [ ] T004 [P] Add `CORE/storage/sql/postgres/migrations/0038_reactor_kind.sql` (add the column with the same default, drop the old primary key, add the new one) and register `0038_reactor_kind` after `0037_model_collections` in `CORE/storage/sql/postgres/migrate.rs`.
- [ ] T005 In `CORE/storage/sqlite/reaction.rs`, write and read `reactor_kind` in `add_reaction`, `remove_reaction` (match on kind too) and `list_reactions`. When `reactor.kind` is `Agent`, run the add and the remove inside a transaction that calls `super::fence::check_fence(&tx, &self.fences, &Scope::Agent(reactor.id.clone()))`; people's writes stay unfenced. In `fill_reactions` (`CORE/storage/sqlite/history.rs`) select and set `kind`.
- [ ] T006 Fix every other constructor of the two types: `Reactor` in `CORE/channels/discord/mod.rs`, `CORE/channels/telegram/mod.rs` and `crates/vizier-http/src/api/v1/agents/channel.rs` (`webui_reaction`) gets `kind: ReactorKind::Person`; `ReactionEntry` literals in `CORE/storage/sqlite/history_search_tests.rs` and in the tests of `CORE/agents/agent/system_prompt/reactions.rs` get `kind`.
- [ ] T007 In `CORE/channels/reactions.rs`, decide the allowed target by `change.reactor.kind`: `Person` targets an agent `Message`/`AudioReply` response (unchanged, same "ignored" outcome); `Agent` targets a `Request` whose `entry.vizier_session.0` equals the reactor id, whose content is `Chat`, `AudioChat`, `Prompt` or `AudioPrompt`, and which has neither `scheduled_task` nor `trigger` set. Put that request test in a `pub fn is_person_message(request: &VizierRequest) -> bool` for reuse by the tool. Keep the emoji length check. Add unit tests: agent on a person message applies; agent on its own reply is ignored; another agent's conversation is ignored; person on own message is still ignored; an agent and a person with the same id stay two reactions and one cannot remove the other's. Add `audio_prompt` to the target row in `specs/107-agent-reactions/data-model.md`.
- [ ] T008 [P] Add `stale_agent_reaction_refused` to `CORE/storage/sqlite/fence_tests.rs` covering the agent add and remove (stale owner refused, current owner succeeds), and list it in that file's `postgres_tests!`.
- [ ] T009 [P] Add storage tests in `CORE/storage/sqlite/reaction.rs`: a table created with the old schema is rebuilt with its rows marked `person` and a second run changes nothing; `kind` round-trips through `list_reactions` and `list_session_history`.
- [ ] T010 Run `UPDATE_PROTO=1 cargo test -p vizier-grpc --test proto_in_sync`, commit the changed `.proto` files and `crates/vizier-schema/proto/vizier/v1/field-numbers.lock`, and add `kind?: 'person' | 'agent'` to `ReactionEntry` in `webui/app/api/frames.ts` (regenerate `webui/app/api/schema.d.ts` the way `webui/package.json` does it).

**Checkpoint**: `cargo test --workspace` passes; behaviour is unchanged.

---

## Phase 3: User Story 1 - The agent acknowledges a message with an emoji (P1) 🎯 MVP

**Goal**: the agent reacts to the message that started the turn; the emoji shows live and after a reload.

**Independent test**: with a dummyplug agent, send `{"tool": "react_to_message", "arguments": {"emoji": "👀"}}` in the WebUI; 👀 appears on that message at once and is still there after a reload.

- [ ] T011 [US1] Create `CORE/agents/tools/react.rs`: `ReactToMessage` implementing `VizierTool` per [contracts/react-tool.md](contracts/react-tool.md). Name `react_to_message`, `category()` `None`, description copied from the contract, `///` docs on every `Input` field (`emoji`, `remove` default false, `sent_at` optional). `available` is true only for `VizierChannelId::HTTP` sessions, and `call` checks it again and answers `unavailable` (reflections are sent this definition but run on their own channel). Validate the emoji (`not_an_emoji`: empty, over 64 bytes, any whitespace or alphabetic character; add a test that `1️⃣`, `❤️` and a ZWJ family pass). With no `sent_at`, target `ctx.reactions.turn_message` or answer `no_message`; with `sent_at`, resolve as in T022 (until then answer `not_found`). Write through `channels::reactions::apply` with `ReactionTarget::History`, reactor `{ id: agent id, name: the agent's configured name, kind: Agent }`; map an ignored outcome to `not_found` and an error to `failed`. Always return a result with `status`, never `Err`.
- [ ] T012 [US1] In `CORE/agents/tools/mod.rs`: declare `mod react`; add `pub reactions: ReactionTurn` to `ToolContext`, where `ReactionTurn { turn_message: Option<String>, standing: Arc<Mutex<HashSet<(String, String)>>> }` derives `Default`; build `ReactToMessage` in `BaseTools::new` (storage, transport, agent id and name), hold it as an `Option` on `BaseTools` (`None` in `empty_for_tests`), and add it to `sandbox_toolset` in `compose`.
- [ ] T013 [US1] Change `VizierTools::tools` in `CORE/agents/tools/mod.rs` to take `&VizierSession` and leave out `react_to_message` unless the session's channel is HTTP (filter by session only, never by request kind, so the list is the same for every turn of a conversation). Update every caller: the turn in `CORE/agents/agent/mod.rs` passes `ctx.session`; the dream (same file, near `let tools = snapshot.tools()`) passes the dream session; `CORE/agents/agent/side_chat.rs` passes its host conversation; `CORE/agents/agent/reflect.rs` passes `chat`, not the reflection session, to keep the cached prefix.
- [ ] T014 [US1] Fill `reactions` in every `ToolContext` literal (`grep -rn "ToolContext {" crates/vizier-core`), default everywhere except `chat_turn` in `CORE/agents/agent/mod.rs`, where after the request is saved set `ctx.reactions.turn_message = request_uid` when `channels::reactions::is_person_message(&req)`.
- [ ] T015 [P] [US1] Reserve `react_to_message` in `reserved()` in `CORE/custom_tools/naming.rs` and extend its reserved-names test.
- [ ] T016 [P] [US1] In `CORE/agents/agent/system_prompt/reactions.rs`, build the digest only from entries with `kind == ReactorKind::Person`; add a test that an agent reaction renders nothing.
- [ ] T017 [US1] Add tool tests in `CORE/agents/tools/react.rs`: ok on the turn message and a `SessionFrame::Reactions` published for it; `no_message`; `not_an_emoji`; `unavailable` on a Discord, task, subagent and reflection session; repeating an add is `ok` and stores one row.
- [ ] T018 [P] [US1] In `design/src/components/UserMessage/UserMessage.tsx`, add `reactions?: ReactNode`, overlapping the bubble's bottom-left corner (bottom-right when `side="left"`) with room reserved below; with no bubble it sits under the attachments. Add `ReactionMark({ emoji, who })` in `design/src/components/ReactionMark/` (the not-pressable pill of `design/mockups/agent-reactions.html`: 23px high, emoji only, `title` and accessible name `<emoji> from <who>`), with `index.ts`, a story, the export in `design/src/index.ts`, and `UserMessage` stories for bubble, attachments-only and left side. Check both themes in Storybook and `npm run lint:tokens`.
- [ ] T019 [US1] In `webui/app/screens/chat/MessageList.tsx` `personMessage`, pass `reactions`: one `ReactionMark` per distinct emoji among `e.reactions` with `kind === 'agent'`, `who` the reacting entries' `user_name` (fall back to `user_id`), wrapped in `Pop` as the reply reactions are, and `undefined` when there is none. Add no add-reaction control. Add a vitest in `webui/app/` that a `reactions` frame naming a person's entry updates it (`lib/frames.test.ts`).
- [ ] T020 [US1] Add a case to `crates/vizier-core/tests/dummyplug_e2e.rs`: on an HTTP session `tools` lists `react_to_message`; calling it with `👀` publishes a `reactions` frame for the request's uid with `kind: agent`, and `list_session_history` returns it.

**Checkpoint**: MVP. A reaction can be made, seen live and seen after a reload.

---

## Phase 4: User Story 2 - The agent reacts while it keeps working (P1)

**Goal**: react to any of the person's messages mid-turn, take a reaction back, and no trail step.

**Independent test**: a slow turn reacts to a follow-up sent meanwhile; the emoji shows before the turn ends, removal clears it everywhere, and the activity trail lists no step for it.

- [ ] T021 [US2] Add tool tests first in `CORE/agents/tools/react.rs`: `sent_at` of an earlier message; of a mid-turn message; two messages in one second resolve to the later; unknown `sent_at` is `not_found`; another conversation's message is `not_found`; `remove` takes back only the agent's own, including one from an earlier turn, and removing an absent one is `ok`.
- [ ] T022 [US2] In `CORE/agents/tools/react.rs`, resolve `sent_at` over `list_session_history(session, ..)`: the last `Request` entry that passes `is_person_message` and whose `VizierRequest::sent_at()` equals the argument. A message still waiting in the queue is not in history, so it is `not_found`. Implement `remove`.
- [ ] T023 [P] [US2] In `webui/app/lib/trail.ts`, return `null` for `react_to_message` in both `historyEvent` and `liveEvent`; add cases to its vitest.
- [ ] T024 [P] [US2] In the `tool_choice` branch of `webui/app/lib/frames.ts`, keep the previous `label` for `react_to_message` (no "using a tool" label); add a case to `frames.test.ts`. Check `webui/app/stores/turns.ts` sets no label of its own from the call.
- [ ] T025 [US2] Extend `crates/vizier-core/tests/dummyplug_e2e.rs`: react to an earlier message by its `sent_at`, then remove it, and check history after each.

**Checkpoint**: stories 1 and 2 work.

---

## Phase 5: User Story 3 - A reaction is the whole answer (P2)

**Goal**: a turn whose reaction still stands may end with no text.

**Independent test**: `{"tool": "react_to_message", "arguments": {"emoji": "🎉"}, "quiet": true}` gives one reaction, no reply block, no error, one model attempt after the tool result.

- [ ] T026 [P] [US3] In `dummyplug/src/protocol.mjs`, support `"quiet": true` on a tool request: when answering that call's tool results, return `{ role: 'assistant', content: '' }` (read the flag from the newest user message holding the request JSON; reject a non-boolean in `parseToolCommand`). Cover plain and streamed responses in `dummyplug/test/` and document it in `dummyplug/README.md` and `specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`. Run `npm test` in `dummyplug/`.
- [ ] T027 [US3] Add `pub accept_empty: bool` to `CompletionRequest` (`CORE/llm/types.rs`). Move the "response contained no message or tool call (empty)" check out of `CORE/llm/dialect/openai_chat.rs`, `openai_responses.rs` and `gemini.rs` into the shared model code (`CORE/llm/model.rs`, inside the retry and failover loop, before a response counts as success), raising the same `LlmError::Decode` text unless `accept_empty`. Also apply `accept_empty` to the equivalent errors in `anthropic.rs`, `bedrock.rs` and `ollama.rs` (`response contained no content`, `no content provided`) the same way, so the behaviour does not depend on the provider. Keep usage recorded for an accepted empty completion. Move or add the dialect tests so each empty body is still an error by default and `Ok` when accepted.
- [ ] T028 [US3] In `CORE/agents/tools/react.rs`, insert `(uid, emoji)` into `ctx.reactions.standing` on a successful add and remove it on `remove`. In `CORE/agents/agent/mod.rs`, set `accept_empty` on each completion request of the turn loop while `standing` is non-empty (set it on the value returned by `pruned_completion_request`).
- [ ] T029 [US3] On a resumed turn, rebuild `standing` in `chat_turn` from the recorded `react_to_message` calls and their `ok` results in `resume_steps`, in order. Unit test: add, remove and add again leave the right set.
- [ ] T030 [US3] In `CORE/agents/agent/mod.rs`, when the reply is empty and `standing` is non-empty, use no depth-exhausted or wrap-up fallback text. The empty `Response` is still saved, since it ends the turn. Confirm `maybe_audio_reply` returns it untouched and that `CORE/live_voice/` speaks nothing for empty content (guard it if not).
- [ ] T031 [P] [US3] In `CORE/agents/process.rs`, do not call `chat_replied` for a `Message` with empty content and no attachments.
- [ ] T032 [P] [US3] In `webui/app/screens/chat/MessageList.tsx` `reply`, draw no `AgentReply` for empty text with no attachments, and no `AgentHeader` for a turn with neither a trail nor a message; a turn with a trail and an empty reply keeps its header and trail. Check `webui/app/lib/trail.ts` `groupHistory` still closes the turn, and add a vitest for both shapes.
- [ ] T033 [US3] Extend `crates/vizier-core/tests/dummyplug_e2e.rs`: a `quiet` react turn returns `content: ""` with no error and one final `Response`; the next turn succeeds and its replayed history still holds the reaction call; a turn without a reaction that ends empty still behaves as before.
- [ ] T034 [US3] Commit the `dummyplug/` change on its `107-agent-reactions` branch and the updated submodule pointer in the workspace. Do not push.

**Checkpoint**: all three stories work.

---

## Phase 6: Polish

- [ ] T035 [P] Update `docs/feature-map.md` (agent reactions entry points), `docs/architecture/tools.md` (the direct tool, its session filter, and the empty finish) and the user docs in `docs/src/` (`api-integration/rest-api.md`: reaction `kind`, reactions on a person's message, empty `content`).
- [ ] T036 [P] Add two checklist entries to issue #82 with `gh`: the `message_reaction` table rebuild in `init_reaction_schema` (with PostgreSQL `0038`), and the defaulted `ReactionEntry.kind`.
- [ ] T037 Run `cargo test --workspace`, `cargo clippy --workspace --all-targets`, `just web-check`, the `design/` tests, and `cargo clippy --all-targets` in `app/src-tauri/`; fix what this change introduced.
- [ ] T038 Walk every step of [quickstart.md](quickstart.md) on a running binary with a dummyplug agent, compare both themes with `design/mockups/agent-reactions.html`, and check two open tabs, a Discord or Telegram tool list unchanged, and a restart.

---

## Dependencies

- Setup → Foundational → US1 → US2 → US3 → Polish.
- US2 and US3 both need US1's tool. US3 does not need US2, except that T028 handles `remove`, which T022 provides; without US2 only the add half applies.
- Within Foundational: T002 → T003, T005, T006, T007; T004 beside T003; T008 and T009 after T005; T010 after T002.
- Within US1: T011 → T012 → T013, T014 → T017, T020. T018 → T019.
- `react.rs`, `agent/mod.rs`, `MessageList.tsx` and `dummyplug_e2e.rs` are each edited by several tasks: do those in order.

## Parallel examples

- **Foundational**: T004, T008, T009.
- **US1**: T015, T016, and the design work T018, beside the Rust tool.
- **US2**: T023 and T024 beside T021–T022.
- **US3**: T026, T031, T032 beside T027.

## Implementation strategy

1. T001–T010, then US1 and stop to check it: that is the MVP, one PR-sized slice that is already useful.
2. US2 adds reacting during long work.
3. US3 adds the reaction-only answer. It touches every provider dialect, so it is the riskiest part and is best reviewed on its own.
4. Release all three together: US1 alone lists reacting as a trail step (fixed in US2) and treats a reaction-only finish as an empty-response failure (fixed in US3).
