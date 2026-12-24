# Quickstart checks

Automated copies of steps 1–6 go in `crates/vizier-core/tests/dummyplug_e2e.rs`.

## Setup

`just run`, create a user, then an agent on provider `dummyplug`, model `dummyplug`.

**New dummyplug message** (add to `specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`): `which-model` replies `model=<provider>/<model> effort=<level|default>`. `dummyplug` offers `low`, `medium`, `high`; a model id ending `-switch` offers off/on; `-plain` offers nothing.

## Steps

1. **Default**: send `which-model` → `model=dummyplug/dummyplug effort=default`.
2. **Chat effort**: set effort `high` → `effort=high`. Set `max` through the API → `effort=high` (replaced). Change the model to `x-plain` → `effort=default`; change back → `effort=high` (saved choice kept).
3. **Scheduled**: set `activities.scheduled` to `x-task`; create a task due now with instruction `which-model` → the run's reply is `model=dummyplug/x-task effort=default`; a chat message still says `dummyplug/dummyplug`. Reply inside the run → `x-task`.
4. **Triggers**: set only `activities.triggers.effort = low`; fire a webhook trigger with `which-model` → chat model, `effort=low`.
5. **Override**: in chat send with `effort_override: "low"` → `effort=low`; another conversation → the agent's value. As a user without `agents:model_override` → `model_override_forbidden`.
6. **Subagents**: inside the task run of step 3, use `tools` to start a subagent with `which-model` → it reports `x-task`.
7. **Learning**: set `activities.learning.model = x-learn`; start a dream and let a reflection run → the journal and usage records name `x-learn`.
8. **Upgrade**: start this build on a database whose agent has `dream_model` set → settings show it under Learning; export and re-import keeps it.
9. **Unavailable**: point `activities.scheduled` at a disconnected provider → the task run fails naming the activity and model; chat works.
10. **WebUI**: compare settings and composer with [the mockup](mockups/models-and-effort.html), in both themes, desktop and 390px.

## Live checks (needs keys)

Per [contracts/provider-wire.md](contracts/provider-wire.md), one tool-using turn at a non-default effort on: Anthropic (current and Haiku 4.5), OpenAI, Google (3.x and 2.5), OpenRouter with a Claude model, DeepSeek, xAI, Ollama. Confirm no 400 and no retry warning in the log.
