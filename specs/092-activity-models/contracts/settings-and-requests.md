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
- `dream_provider` / `dream_model` are still accepted (they set `activities.learning`) and returned (mirroring it). Sending both forms for learning is refused.
- The agent's own management tool, agent export/import and the change history carry the same fields.

## Chat request (REST and WebSocket)

```json
{ "model_override": { "provider": "anthropic", "model": "claude-opus-5-6" }, "effort_override": "high" }
```

- `effort_override` obeys every rule `model_override` does: WebUI chat and audio chat only, `agents:model_override` (or a share that grants it), same error codes (`model_override_unsupported`, `model_override_forbidden`).

## Model list

Each model's `caps` gains `effort: Effort[]`, the levels this provider and model offer, in order. Empty means none. `caps.reasoning` is unchanged.

The WebUI applies the replacement rule (research R2) to this list to show what will be used and why.
