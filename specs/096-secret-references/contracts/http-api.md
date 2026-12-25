# Contract: HTTP API

All additions; `API_VERSION` rises by one minor. Each operation also has a gRPC handler over the same service function.

## Global secrets

All need `settings:secrets`. An agent acting for a person is refused.

| Operation | Request | Response |
|---|---|---|
| `GET /global-secrets` `list_global_secrets` | paging, `q`, `sort=name\|updated` as `GET /agents/{id}/secrets` | page of `SecretItem` |
| `PUT /global-secrets/{name}` `set_global_secret` | `{ "value": "…" }` | `{ "status": "created\|replaced", "secret": SecretItem }` |
| `DELETE /global-secrets/{name}` `delete_global_secret` | | `{ "name", "deleted": true }`; `404` if absent |
| `GET /global-secret-events` `list_global_secret_events` | `limit` 1–100 | newest first: name, action, actor, time |

The shapes are those of `/agents/{id}/secrets`, not a second set. `SecretItem`: `name`, `masked`, `created_at`, `updated_at`, `updated_by`, `updated_by_name`, `used_by`. No field holds a value.

The event list has a path of its own, so a secret may be named `events`. (`/agents/{id}/secrets/events` hides an agent secret of that name today; that is left alone here.)

## Added fields

- `SecretItem.used_by`, in both lists: `[{ id, kind, name, agents }]`, the connections that refer to it. `agents` is how many agents a global server serves, absent for an agent's own.
- `GlobalServerView.missing_secrets`: names of global secrets it refers to that don't exist.

## Settings

A secret field that holds a valid reference is returned as it is stored. Without one it is masked as today. Sending back what was shown keeps it.

## Refusals

| Status, code | When |
|---|---|
| `422 invalid` | a reference in a field that isn't secret, of the wrong scope, malformed, or on a connection linked to several agents |
| `403 forbidden` | a change that needs `agents:secrets` or `settings:secrets`; the message names it |
| `409 token_in_use` | also when setting an agent secret would give two bots one token |

Deleting a secret in use is not refused: `used_by` is what the confirmation shows.

## Status

A missing or unfit secret is `{ "state": "failed", "last_error": "The secret LINEAR_TOKEN doesn't exist." }`. Through an agent, a global server says only that it isn't set up correctly and that an administrator can fix it.
