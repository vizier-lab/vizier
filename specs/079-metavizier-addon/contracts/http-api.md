# Contract: HTTP API

## Changed

**`GET /integrations/kinds`**: a kind may carry
- `required_permission`: the role permission needed to add it, turn it on or change it (`metavizier`, `agents:shell`);
- `warning`: text to show before adding it.

**`POST /agents/{id}/integrations`**, **`PUT /integrations/{id}`**: `403` when the role lacks the kind's `required_permission`. A body whose only effect is `enabled: false` is exempt. This is new for `shell` as well as `metavizier`: until now only the WebUI checked `agents:shell`.

**`GET /auth/roles/available-permissions`**: includes `metavizier`.

**Chat frames and `POST /agents/{id}/…/chat`**: a `sender` sent by a client is ignored.

## New

**`GET /agent-changes?agent={id}&before={cursor}&limit={1..100, default 50}`**

Changes made through metavizier that the caller may see, newest first.

```json
{
  "items": [{
    "id": "…",
    "agent_id": "research",
    "agent_name": "Research",
    "agent_exists": true,
    "asked_by_name": "alice",
    "via_agent_id": "steward",
    "via_agent_name": "Steward",
    "action": "edited",
    "target": null,
    "fields": ["model", "provider"],
    "at": "2026-12-11T18:02:11+07:00"
  }],
  "next": null
}
```

Signed-in people only. An agent the caller may not see gives an empty list, not an error. The conversation is not included: it may belong to someone else. A scoped API key cannot reach it.

The desktop dispatcher serves it through the same router. The conformance baselines are re-recorded.
