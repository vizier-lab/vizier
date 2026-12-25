# Contract: what is sent for an effort

No effort is added at Model default (Ollama keeps `think: false`). The one addition there is the request for readable reasoning, below.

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

## Readable reasoning

| Route | Added |
|---|---|
| Anthropic adaptive, Bedrock Claude | `display: "summarized"` inside `thinking`; at Model default only for a model with effort levels and no switch, with `type: "adaptive"` |
| OpenAI Responses | `reasoning.summary: "auto"`, reasoning models |
| Gemini | `generationConfig.thinkingConfig.includeThoughts: true`, reasoning models |
| others | nothing |

Read back from Chat Completions: `reasoning_content`, else `reasoning`.

**Sent back on later turns**: `reasoning_content` on earlier assistant messages, for models marked `interleaved.field = reasoning_content`, from the same provider and model. Nothing for any other route.

## Notes

Other Chat Completions providers offer effort values only; their on/off switch is not offered until its field is verified.

A model with both a switch and levels offers Off and the levels, not On. Gemini has no switch in the catalogue: its Off comes only from a budget whose `min` is 0.

A 400 whose body names a field above is retried without it: first without the readable-reasoning field if that is the one named, then without effort. What succeeded is remembered for the provider and model until restart (research R5, R15).

**Budget rows, resumed turns**: `thinking` is left out when the current tool loop holds a tool-calling assistant message without its thinking block (research R6).
