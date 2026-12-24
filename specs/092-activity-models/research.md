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

**Across turns**: reasoning is never written to history, and that stays so. Two routes care:

- **Anthropic budget mode** (and Bedrock's): with thinking on, an assistant message in the current tool loop must start with its thinking block. A turn resumed from history has none, so the dialect leaves `thinking` out of a request whose current tool loop has a tool-calling assistant message without one. Adaptive models have no such rule.
- **DeepSeek**: its docs say a request with `tools` must carry the `reasoning_content` of every earlier turn, or it gets a 400. Thinking is on there by default, so this would already affect Vizier's second turn today, without an effort choice. Check it live first, at Model default: if it is refused, send an empty `reasoning_content` on earlier assistant messages that have none, and check that this is accepted. If it isn't, stop and ask: saving reasoning is a storage change outside this feature.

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

## R12. Sources

- [models.dev data](https://models.dev/api.json)
- [Anthropic effort](https://platform.claude.com/docs/en/build-with-claude/effort)
- [Bedrock adaptive thinking](https://docs.aws.amazon.com/bedrock/latest/userguide/claude-messages-adaptive-thinking.html)
- [Azure reasoning models](https://learn.microsoft.com/en-us/azure/ai-foundry/openai/how-to/reasoning)
- [OpenRouter reasoning](https://openrouter.ai/docs/guides/best-practices/reasoning-tokens)
- [DeepSeek thinking](https://api-docs.deepseek.com/guides/thinking_mode), [Z.ai thinking](https://docs.z.ai/guides/capabilities/thinking)
- [Groq](https://console.groq.com/docs/reasoning), [Mistral](https://docs.mistral.ai/capabilities/reasoning), [xAI](https://docs.x.ai/docs/guides/reasoning)
- [Ollama thinking](https://docs.ollama.com/capabilities/thinking)

**Unverified, check live during implementation**: Gemini's `thinkingConfig` field casing (its page redirected away); xAI's Chat Completions field name (only Responses and SDK forms documented).
