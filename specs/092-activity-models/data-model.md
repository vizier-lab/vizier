# Data model

## Effort

`off | on | minimal | low | medium | high | xhigh | max`, serialized lowercase. Absent means Model default.

## AgentConfig (stored in the agent's settings JSON)

| Field | Type | Meaning |
|---|---|---|
| `provider`, `model` | as today | chat model |
| `effort` | Effort? | chat effort |
| `activities.learning` | ActivitySetting | reflections and dreams |
| `activities.scheduled` | ActivitySetting | task runs |
| `activities.triggers` | ActivitySetting | trigger runs |

`ActivitySetting { provider?, model?, effort? }`. Every field optional; an empty setting is not written.

**Rules**: `provider` and `model` are given together or not at all; a given pair is validated like the chat model; `effort` is any Effort (support is applied at run time, research R2).

**Legacy input**: `dream_provider` + `dream_model` fill `activities.learning` when it has no model (#82). In a request, they are ignored when `activities.learning` is present.

## Resolving a run

```
activity  = from the session channel (R7); a subagent worker takes its row's run_choice
model     = override.model ?? setting.model ?? chat model
effort    = override.effort
            ?? setting.effort
            ?? (setting has no model ? chat effort : none)
sent      = replace(effort, levels offered by the model)          (R2)
limits    = model == chat model ? agent's context_window/max_tokens : the model's own
```

Chat's setting is the agent's own `provider`, `model`, `effort`. An override exists only for WebUI chat turns; with a model and no effort it keeps the chat effort.

A model that cannot be built fails the run with a message naming the activity and model. No fallback.

## Model effort support (from the catalogue, not stored per agent)

`interleaved`: `true | {field: "reasoning_content" | "reasoning_details"}`, which says how a model takes reasoning back (R14).

`reasoning_options[]`: `{type: effort, values[]} | {type: toggle} | {type: budget_tokens, min?, max?}`. With both a switch and levels, the offer is `off` plus the levels (R2). A provider and model that refused effort offer nothing until restart (R5).

## VizierRequest

New optional `effort_override: Effort`, beside `model_override`. Either may be present alone.

## Reasoning history entry

`SessionHistoryContent::Reasoning { text, provider, model }`. At most one per completion, never blank, placed before that completion's narration, tool calls or reply. Kind column: `Reasoning`. No table change; an older binary skips the row.

In memory, `AssistantPart::Reasoning` is rebuilt from it only for a model that takes `reasoning_content` back, and only when provider and model match.

## Subagent row

New nullable column `run_choice` (JSON `{provider, model, effort?}`): SQLite through `add_column_if_missing`, PostgreSQL `0033_subagent_run_choice.sql`. Null means the agent's chat setting (older rows, consultations). Listed in #82.

## Providers in use

One method, `AgentConfig::providers_in_use()`, replaces the places that list `provider` + `dream_provider` by hand (usage, SSO provider, catalogue refresh, provider id migration). `AgentConfig::models_in_use()` gives the distinct provider and model pairs with the activities that use each, for the local model download and the capability warnings.
