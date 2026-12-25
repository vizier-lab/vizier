# Research: Per-Activity Models and Thinking Effort

Code paths are relative to `crates/vizier-core/src/`.

## R1. Where effort support comes from

**Decision**: from models.dev `reasoning_options`, carried through both trim steps (`scripts/catalogue_update.py` `MODEL_FIELDS` and the Rust `trim` in `catalogue/refresh.rs`), parsed into `Capabilities`. Bump `catalogue/cache.rs::SCHEMA` so a cache written without the field is ignored.

**Rationale**: the upstream file already lists, per model, any of `effort { values }`, `toggle`, `budget_tokens { min, max }`, or an empty list. No hand-kept model table (FR-009).

**Alternatives**: a table by model name (rots); asking each provider's model listing (most don't say).

Sources without the field: the built-in `chatgpt` provider borrows the `openai` entry with the same model id. Local `ollama` reads `thinking.values` from `/api/show` (already called for the context window). `llama-cpp`, custom providers and typed model ids have no options (spec edge case). `dummyplug` offers `low`, `medium`, `high`; a model id ending `-plain` offers none.

## R2. Effort vocabulary and replacement rule

**Decision**: `off, on, minimal, low, medium, high, xhigh, max`; absent means Model default. `none` in the catalogue is `off`; `default` is dropped. A requested level that is not offered becomes the nearest lower offered level, else the lowest offered. `off` with no way to switch off becomes the lowest level; `on` for a model with levels but no switch becomes Model default; any level on a switch-only model becomes `on`.

**Both a switch and levels** (Claude Haiku 5.5, DeepSeek): the offer is `off` plus the levels, never `on`, since a level already means on. `on` is offered only by a model with a switch and no levels.

**Alternatives**: rejecting unsupported levels at save time (breaks when the catalogue or the model changes later).

## R3. Wire form is chosen by option type and provider, in one place

**Decision**: a new `llm/effort.rs` answers two questions: what levels a `(provider, model)` offers, and what to send for one. `resolve.rs` puts the answer on `ResolvedModel` as a ready-made value; dialects only serialize it. The same function feeds the model list the WebUI reads, so offered and sent can't drift. Table: [contracts/provider-wire.md](contracts/provider-wire.md).

**Rationale**: `resolve.rs` is already the only place for provider quirks; Constitution II forbids branching on provider ids at call sites.

## R4. Budget-only models

**Decision**: Low 4096, Medium 10240, High 24576 thinking tokens, clamped to the model's `min`/`max` and to the request's output cap minus 1024. If that leaves less than `min`, no thinking is sent.

**Anthropic**: a model whose effort values include `max` uses adaptive thinking; one without `max` but with `budget_tokens` (Opus 4.5 and earlier) uses `thinking.type: enabled`. Verified against the catalogue: Opus 4.5 is `low, medium, high` + budget; newer models reach `max`.

## R5. Providers that refuse effort with tools

**Decision**: (a) `support()` offers nothing where documentation says effort and function tools can't be combined: Azure on Chat Completions with OpenAI reasoning models. (b) As a safety net, a 400 whose body names the effort field is retried once without it and logged. If the retry succeeds, that provider and model are remembered in memory for the life of the process: `support()` then offers nothing for them, so later calls don't fail first and the model list, which the settings read, shows effort as unavailable.

**Limits of (b)**: a restart forgets, and the first call learns again. In a Fleet, the gateway is another process and doesn't learn what a worker saw, so its settings keep offering the level; runs are unaffected. Storing it was rejected: a provider that later accepts effort would stay blocked.

**Rationale**: OpenAI and Azure reject `reasoning_effort` with tools on Chat Completions from GPT-5.4 on; the built-in OpenAI provider uses Responses and is unaffected. Other providers' docs don't say, and every vizier turn sends tools.

**Not covered**: some Azure models refuse tools on Chat Completions even with effort unset. That happens today and is out of scope.

## R6. Reasoning replay

**Decision**: the Chat Completions dialect also keeps `reasoning_details` in the in-memory reasoning part and sends it back.

**Rationale**: OpenRouter requires the blocks back unchanged in tool loops; today only `reasoning_content` is echoed. Anthropic, Bedrock, Gemini and Responses already replay theirs.

**Across turns**: reasoning text is saved (R13), but signatures and encrypted items are not. Two routes care:

- **Anthropic budget mode** (and Bedrock's): with thinking on, an assistant message in the current tool loop must start with its thinking block. A turn resumed from history has none, so the dialect leaves `thinking` out of a request whose current tool loop has a tool-calling assistant message without one. Adaptive models have no such rule.
- **DeepSeek and others that take `reasoning_content`**: its docs say a request with `tools` must carry the `reasoning_content` of every earlier turn, or it gets a 400. See R14.

## R7. Which activity a turn is

**Decision**: from the session's channel: `Task` → scheduled, `Trigger` → triggers, `Dream` and `Reflection` → learning, everything else → chat. A subagent's worker takes the choice stored on its row.

**Rationale**: the project rule that scheduled framing is chosen on the channel, never the request kind.

## R8. Subagents inherit the hiring turn's choice

**Decision**: the hiring turn's resolved choice (activity or conversation override) goes on `ToolContext` and is stored on the `subagent` row (`run_choice`, JSON). The worker's turns, including follow-ups and resumed ones, read it. Consultation rows store none.

**Alternatives**: deriving it from `hiring_session` (loses a composer override).

## R9. Settings storage and compatibility

**Decision**: new fields live in the agent's `settings` JSON, so there is no config table change. Old `dream_provider`/`dream_model` are read into the learning setting when it has no model, in one conversion used by stored rows, agent files and API input. Responses keep returning the two old names, mirroring learning. A request that carries `activities.learning` has its old names ignored, so a client can send back what it read. No startup migration.

**Downgrade**: an older binary ignores the new fields and dreams with the chat model.

## R10. Reflections and the prompt cache

Reflections use the chat model and its full tool list so that they reuse the cached chat prefix (`agents/agent/reflect.rs`). A Learning model or effort that differs from Chat re-reads the chat uncached on every reflection. The user asked for reflections and dreams together, so the design keeps that and tells the manager on the Learning row. Followed Chat, nothing changes.

**Note**: the current docs already claim `dream_provider` covers reflections; the code only uses it for dreams.

## R11. Limits

**Decision**: the agent's `context_window` and `max_tokens` apply only when the resolved provider and model equal the chat ones. Today every override and the dream model get them.

## R13. Saving reasoning and showing it

**Today**: `AssistantPart::Reasoning` lives only in memory (`messages_to_history_entries` drops it). The thoughts in the trail come from the `think` tool, whose call is saved like any other.

**Decision**: a new history entry, `Reasoning { text, provider, model }`, one per completion that returned non-blank text, written before that completion's narration and tool calls, and before the reply for the last one. It goes through `record_step`, so it is saved and pushed as a `history_entry` frame like every step, and the WebUI builds the live and the reloaded trail from the same data. `groupHistory` turns it into the existing `thought` event, so the trail looks as it does now and needs no mockup.

**Not saved**: signatures, redacted blocks, encrypted items. They are only useful for sending back, which R14 rules out for those providers.

**Old clients and downgrades**: the WebUI skips an entry kind it doesn't know, and storage skips a row it can't parse. No table change.

**Kept out**: `searchable_text` returns nothing for it; the share table lists it as `never`, counted under `removals.reasoning`; notifications and the agent's history lookup don't read it, and a reflection's model gets it only under R14's rule. Channels get no new `Thinking` response: reasoning can be very long, and `/thinking` would start flooding chats.

**Alternatives**: storing it as a `think` tool call (would be sent back to the model as a call it never made); putting it on the reply (loses its place among the steps).

## R14. Sending saved reasoning back

**Decision**: only for a model the catalogue marks `interleaved: { field: "reasoning_content" }` on the Chat Completions dialect, and only entries written by the same provider and model. Both catalogue trims keep `interleaved`. `history_entries_to_messages` leaves reasoning out by default; callers that send history to a model pass what that model takes back, so nothing changes for the others, token estimates included.

**Rationale**: on 2026-12-25 models.dev marked 1,792 model entries that way, DeepSeek's four among them, so no list is kept by hand.

**Messages with none** (older conversations, another model's turns): DeepSeek may refuse them. Check live. If it does, send an empty `reasoning_content` on those messages. If that is refused too, stop and ask.

**Claude, never across turns**: recent Claude models tie each thinking block to the exact system prompt, tools and messages before it, and refuse a changed one with a 400. Vizier rebuilds its prompt and prunes old tool output between turns, so saved blocks would fail. Leaving them out is allowed and is what happens today. OpenAI, Gemini and OpenRouter ask for reasoning inside a tool loop, not across turns.

## R15. Asking for readable reasoning

| Route | Returned today | Asked for |
|---|---|---|
| Anthropic adaptive, Bedrock Claude | empty text on current models | `display: "summarized"` on the `thinking` we send for an effort. At Model default, `thinking: {type: "adaptive", display: "summarized"}` only when the catalogue lists effort levels and no switch, since such a model always thinks |
| Anthropic budget | a summary | nothing |
| OpenAI Responses | nothing | `reasoning.summary: "auto"` for reasoning models |
| Gemini | nothing | `thinkingConfig.includeThoughts: true` for reasoning models |
| Chat Completions | `reasoning_content`, or `reasoning` (OpenRouter and others), which is not read today | nothing; read both |
| Ollama | `thinking`, when on | nothing |

**Limit**: Opus 5, Sonnet 5 and Haiku 5.5 think by default and also have a switch, which makes them look the same in the catalogue as Opus 4.7 and 4.8, which don't think unless asked. All of them are left alone at Model default, so they show no thoughts until a level is chosen. Telling them apart would need a list kept by hand.

**Limit, notes between tool calls**: on Fable 5 and later, Opus 5.5 and 5.6, and Sonnet 5.5 and 5.6, most text the model writes to the person between tool calls comes back as a `thinking` block, not a `text` block (short remarks on Sonnet 5.5 stay text). It is empty by default, so Vizier likely loses it today. Two settings return it:

- `display: "summarized"`: notes and reasoning, with no documented way to tell them apart. **Chosen**: it is the one that shows reasoning, and it needs no beta header. The notes are saved as `Reasoning` and shown as thoughts, so fewer `AssistantMessage` entries from these models is expected, not a bug.
- `display: "updates"` (beta `thinking-display-updates-2026-08-18`): only the notes, which could then be mid-turn messages, but no reasoning. Rejected for that. Worth another look if the API starts marking which blocks are notes.

**Refusals**: OpenAI may require a verified organization for summaries. The retry of R5 covers this field too: a 400 that names it is retried without the summary first, and only then without effort, each remembered on its own.

**Cost**: Claude bills thinking the same whether it is shown or not.

## Sources

- [models.dev data](https://models.dev/api.json)
- [Anthropic effort](https://platform.claude.com/docs/en/build-with-claude/effort)
- Anthropic model migration guide (progress updates between tool calls, `thinking.display`), read from the copy bundled with Claude Code's `claude-api` skill
- [Bedrock adaptive thinking](https://docs.aws.amazon.com/bedrock/latest/userguide/claude-messages-adaptive-thinking.html)
- [Azure reasoning models](https://learn.microsoft.com/en-us/azure/ai-foundry/openai/how-to/reasoning)
- [OpenRouter reasoning](https://openrouter.ai/docs/guides/best-practices/reasoning-tokens)
- [DeepSeek thinking](https://api-docs.deepseek.com/guides/thinking_mode), [Z.ai thinking](https://docs.z.ai/guides/capabilities/thinking)
- [Groq](https://console.groq.com/docs/reasoning), [Mistral](https://docs.mistral.ai/capabilities/reasoning), [xAI](https://docs.x.ai/docs/guides/reasoning)
- [Ollama thinking](https://docs.ollama.com/capabilities/thinking)

**Unverified, check live during implementation**: Gemini's `thinkingConfig` field casing (its page redirected to a different API's); xAI's Chat Completions field name (only Responses and SDK forms documented); Gemini's `includeThoughts`, and whether a non-reasoning Gemini model refuses it; what OpenAI answers an unverified organization that asks for a summary.
