# Contract: HTTP API changes

The REST routes and the desktop dispatcher share these changes, because both run the same core services. Every other route keeps its path and shape and only changes who it allows, per `data-model.md` › AgentAction.

## Agent sharing

### `GET /api/v1/agents/{agent_id}/sharing`

Allowed for the owner or an `agents:manage_all` holder (ManageSharing).

```json
{
  "shared_to": ["u_bob", "u_carol"],
  "shares": [
    { "user_id": "u_bob",   "username": "bob",   "preset": "chat", "grants": ["chat"], "unavailable": [] },
    { "user_id": "u_carol", "username": "carol", "preset": "full",
      "grants": ["chat", "memory:read", "memory:write", "artifacts:read", "artifacts:manage",
                 "tasks:read", "tasks:manage", "platform_chats", "share_conversations", "model_override"],
      "unavailable": ["model_override"] }
  ]
}
```

- `shared_to` stays, listing ids only, for existing clients.
- `preset` is `chat`, `collaborator`, `full` or `custom`.
- `unavailable` lists grants that have no effect because the sharee's role lacks the matching feature limit (FR-011, spec edge case).

### `PATCH /api/v1/agents/{agent_id}/sharing`

```json
{
  "add":    ["u_dave"],
  "set":    [{ "user_id": "u_bob", "preset": "collaborator" }],
  "remove": ["u_carol"]
}
```

- `add` creates Chat shares; it keeps its current meaning, which existing clients depend on.
- `set` creates or changes a share at a preset. It is the only way to choose a level in v1, and it takes a preset, not individual grants.
- Requests are applied in the order add, set, remove. The response is the same shape as GET.
- Refusals:
  - `400` when a share targets the owner or the caller, names an unknown user, or has an unknown preset.
  - `403` without ManageSharing.

## Agent responses

`GET /api/v1/agents` (summaries), `GET /api/v1/agents/{agent_id}` and the saved-agent response gain:

```json
"access": {
  "level": "collaborator",
  "actions": ["chat", "read_memory", "read_artifacts", "read_tasks"]
}
```

`shared_to` on summaries stays a list of user ids.

## Roles

### `GET /api/v1/auth/roles/available-permissions`

Returns the 15 role permissions of `data-model.md`, in catalogue order.

### `POST /api/v1/auth/roles`, `PUT /api/v1/auth/roles/{role_id}`

- A permission outside the catalogue → `400 Invalid permission: X`.
- A retired permission with a replacement → `400` with the message `` `all_agents:secret` is replaced by `agents:secrets` ``.
- A retired permission with no replacement → `400` with the message `` `owned_agents:edit` is now part of owning an agent `` (or `… of sharing an agent`).
- `agents:shell_config` → accepted and stored as `agents:shell`.

## Refusals on agent routes

A `403` names what is missing:
- `"Your role doesn't include agents:secrets"`
- `"Your share doesn't include memory:write"`

A person who cannot reach the agent at all gets the same `403`/`404` as today, so a refusal never says whether an agent exists.
