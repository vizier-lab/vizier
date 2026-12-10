# Contract: agent profile

Served by the network router and, unchanged, by the desktop dispatcher (it drives the same router). Every route is under `/api/v1`. Errors use the existing envelope (`ServiceError` kinds map to HTTP statuses in `vizier-http/src/error.rs`).

## `PUT /agents/{agent_id}/profile`

Replaces the agent's profile and picture. **It saves to storage and returns; it does not rebuild or restart the agent, and a running turn is not touched.**

Authorization: `AgentAction::EditConfig` on the agent (the owner or an `agents:manage_all` holder; a sharee never has it, whatever their preset), decided in `service::agents::update_profile`. Anyone else gets `403`; an unknown agent gets `404`.

### Request

```json
{
  "style": "ring",
  "color": "blue",
  "seed": "k3f9zq",
  "avatar_url": ""
}
```

| Field | Type | Meaning |
|---|---|---|
| `style` | `"sigil" \| "beam" \| "bauhaus" \| "ring" \| "pixel"` or absent | absent = the default style |
| `color` | `"plain" \| "red" \| "orange" \| "yellow" \| "green" \| "cyan" \| "blue" \| "purple" \| "magenta"` or absent | absent = `plain` |
| `seed` | string (1 to 64 characters after trimming) or absent | absent = the pattern from the agent id |
| `avatar_url` | string or absent | the uploaded picture's file reference; absent or empty = no picture |

It is a replacement, not a patch: every field the client wants kept must be sent. The WebUI always sends all four from the state it shows.

### Response `200`

```json
{
  "data": {
    "profile": { "style": "ring", "color": "blue", "seed": "k3f9zq" },
    "avatar_url": null
  }
}
```

`profile` is omitted when every member is absent (an agent with nothing set).

### Errors

| Status | When |
|---|---|
| `400` | an unknown `style` or `color`; a `seed` that is empty after trimming or longer than 64 characters |
| `403` | the caller may not edit this agent's config |
| `404` | no such agent, or one the caller may not see |

## Fields added to existing responses

All additive; an older client ignores them.

- `GET /agents` items and `GET /agents/{agent_id}` summary: `profile` (same shape as above), omitted when unset.
- `GET /agents/{agent_id}` detail (`AgentDetail`): `profile`.

## Field added to an existing request

- `POST /agents` (`CreateAgentRequest`): `profile`, same shape, optional. The agent is created with it.
- `PUT /agents/{agent_id}` (`update`): unchanged shape. **Behavior change**: the stored `profile` is always kept (the body has no `profile`), and the stored `avatar_url` is kept when the body omits it. A body that sends `avatar_url` as before still sets it.

## Not in the contract

No event is pushed when a profile changes; other clients read it on their next list or detail fetch.
