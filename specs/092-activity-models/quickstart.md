# Quickstart checks

Automated copies of steps 1–9 go in `crates/vizier-core/tests/dummyplug_e2e.rs` (webhooks in `triggers_e2e.rs`, the exported agent in `agent_file_import.rs`).

## Setup

`just run`, create a user, then an agent on provider `dummyplug`, model `dummyplug`.

**New dummyplug message** (in the `dummyplug` server and `specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`): `which-model` replies `model=<model> effort=<level|default>`, read from the request's `model` and `reasoning_effort`, so it shows what was really sent. Vizier offers `low`, `medium`, `high` for `dummyplug`; a model id ending `-plain` offers nothing.

## Steps

1. **Default**: send `which-model` → `model=dummyplug effort=default`.
2. **Chat effort**: set effort `high` → `effort=high`. Set `max` through the API → `effort=high` (replaced). Change the model to `x-plain` → `effort=default`; change back → `effort=high` (saved choice kept).
3. **Scheduled**: set `activities.scheduled` to `x-task`; create a task due now with instruction `which-model` → the run's reply is `model=x-task effort=default`; a chat message still says `model=dummyplug`. Reply inside the run → `x-task`.
4. **Triggers**: set only `activities.triggers.effort = low`; fire a webhook trigger with `which-model` → chat model, `effort=low`.
5. **Override**: in chat send with `effort_override: "low"` → `effort=low`; another conversation → the agent's value. As a user without `agents:model_override` → `model_override_forbidden`.
6. **Subagents**: inside the task run of step 3, use `tools` to start a subagent with `which-model` → it reports `x-task`.
7. **Learning**: set `activities.learning.model = x-learn`; start a dream and let a reflection run → the journal and usage records name `x-learn`.
8. **Upgrade**: start this build on a database whose agent has `dream_model` set → settings show it under Learning; export and re-import keeps it. Send the agent's full read back as an update → accepted, nothing changes.
9. **Unavailable**: point `activities.scheduled` at a disconnected provider → the task run fails naming the activity and model; chat works. Export the agent and import it where that provider isn't connected → it imports, with a note naming Scheduled tasks.
10. **WebUI**: compare settings with [its mockup](mockups/models-and-effort.html) and the model picker with [its own](mockups/composer-picker.html), in both themes, desktop and 390px.

## Live checks (needs keys)

Per [contracts/provider-wire.md](contracts/provider-wire.md), **two consecutive tool-using turns in one conversation** at a non-default effort on: Anthropic (current and Haiku 4.5), OpenAI, Google (3.x and 2.5), OpenRouter with a Claude model, DeepSeek, xAI, Ollama. Confirm no 400 and no retry warning in the log.

Also:
- DeepSeek, two tool-using turns at Model default first, to see whether it already refuses missing reasoning (research R6).
- Haiku 4.5 at High: restart Vizier in the middle of a tool-using turn and let it resume → no 400.
