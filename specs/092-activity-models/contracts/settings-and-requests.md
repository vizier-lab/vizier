# Contract: settings, requests, model lists

## Agent create, update and read

```json
{
  "provider": "anthropic", "model": "claude-sonnet-5-6",
  "effort": "medium",
  "activities": {
    "learning":  { "effort": "low" },
    "scheduled": { "provider": "anthropic", "model": "claude-haiku-5-5" },
    "triggers":  {}
  }
}
```

- Update is a patch: an absent field keeps its value; `null` clears `effort` or an activity field.
- `dream_provider` / `dream_model` are still accepted (they set `activities.learning`) and returned (mirroring it). When a request carries `activities.learning`, the old names in it are ignored.
- Saving returns the capability warnings of every model in use, naming the activity when it isn't chat.
- Import requires only the chat model's provider to be connected. An activity whose provider isn't connected adds a note to the import plan.
- The agent's own management tool, agent export/import and the change history carry the same fields.

## Chat request (REST and WebSocket)

```json
{ "model_override": { "provider": "anthropic", "model": "claude-opus-5-6" }, "effort_override": "high" }
```

- `effort_override` obeys every rule `model_override` does: WebUI chat and audio chat only, `agents:model_override` (or a share that grants it), same error codes (`model_override_unsupported`, `model_override_forbidden`). Live voice carries neither.

## History

A topic's history and the `history_entry` frame gain an entry kind:

```json
{ "Reasoning": { "text": "…", "provider": "deepseek", "model": "deepseek-v4-pro" } }
```

It comes before the `AssistantMessage`, `ToolCall` or `Response` it led to. Clients skip kinds they don't know. The `thinking` frame is unchanged: it carries only thoughts written with the `think` tool.

## Generated contracts

The additions raise `API_VERSION`'s minor (as `tests/api_lock.rs` asks) and are pinned in `api.lock.json`, the gRPC proto files with `field-numbers.lock`, and `public-api.txt`. Nothing is removed from the REST or gRPC contracts. `AgentConfig` loses `dream_provider` and `dream_model` in the Rust API.

## Model list

Each model's `caps` gains `effort: Effort[]`, the levels this provider and model offer, in order. Empty means none, including a provider and model seen to refuse effort (research R5). `caps.reasoning` is unchanged.

The WebUI applies the replacement rule (research R2) to this list to show what will be used and why.
