# Contract: what is sent for an effort

Nothing is added when effort is Model default, so requests are byte-for-byte what they are today (Ollama keeps `think: false`).

| Route | A level | Off | On | Offered when |
|---|---|---|---|---|
| Anthropic, adaptive | `output_config.effort`, `thinking: {type: "adaptive"}` | `thinking: {type: "disabled"}` | `thinking: {type: "adaptive"}` | effort or toggle |
| Anthropic, budget | `thinking: {type: "enabled", budget_tokens}` (+ `output_config.effort` if listed) | `disabled` | enabled, Medium budget | budget_tokens, no `max` value |
| Bedrock | the Anthropic shapes inside `additionalModelRequestFields` | same | same | Claude models only |
| OpenAI Responses (incl. ChatGPT) | `reasoning: {effort}` | `reasoning: {effort: "none"}` | n/a | effort values |
| Chat Completions, default | `reasoning_effort` | `"none"` | n/a | effort values |
| OpenRouter | `reasoning: {effort}` | `reasoning: {enabled: false}` | `reasoning: {enabled: true}` | effort or toggle |
| DeepSeek, Z.ai | `thinking: {type: "enabled"}`, `reasoning_effort` | `thinking: {type: "disabled"}` | `thinking: {type: "enabled"}` | effort or toggle |
| Gemini, levels | `generationConfig.thinkingConfig.thinkingLevel` | n/a | n/a | effort values |
| Gemini, budget | `…thinkingConfig.thinkingBudget` | `0` (only when `min` is 0) | n/a | budget_tokens |
| Ollama | `think: "<level>"` | `think: false` | `think: true` | `/api/show` values |
| Azure chat, OpenAI reasoning models | nothing | | | never (R5) |

Other Chat Completions providers offer effort values only; their on/off switch is not offered until its field is verified.

A model with both a switch and levels offers Off and the levels, not On. Gemini has no switch in the catalogue: its Off comes only from a budget whose `min` is 0.

A 400 whose body names a field above is retried once without it; if that succeeds, the provider and model offer nothing until restart (research R5).

**Budget rows, resumed turns**: `thinking` is left out when the current tool loop holds a tool-calling assistant message without its thinking block (research R6).
