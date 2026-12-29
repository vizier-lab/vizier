# Contract: REST API

Every operation has the matching gRPC handler, and the proto is regenerated in the same change. Errors use the existing envelope.

## Collections (`settings:providers`)

| Operation | Does |
|---|---|
| `GET /collections` | all collections, each with `agents` (how many use it) and `providers` (how many it draws on) |
| `POST /collections` | `{ name, models? }` → `201` with the collection |
| `GET /collections/{id}` | the collection, plus `used_by` (agents, with the collection models and work), `roles` (which allow it) and `unavailable` (real models in it that no connected provider offers) |
| `PUT /collections/{id}` | `{ name, models }`, the whole of it. Model ids sent back are kept; entries without one are new |
| `DELETE /collections/{id}` | `204` |

```json
{
  "id": "collection.5f0c2a91",
  "name": "Team models",
  "models": [{
    "id": "m-1b77e0c4",
    "name": "Everyday",
    "kind": "chat",
    "steps": [
      { "provider": "anthropic", "model": "claude-sonnet-5-6" },
      { "provider": "openai", "model": "gpt-5.6" }
    ],
    "rules": [
      { "when": "topic", "topic": "writing or reviewing code", "use": { "provider": "anthropic", "model": "claude-opus-5-6" } },
      { "when": "images", "use": { "provider": "google", "model": "gemini-3.7-flash" } }
    ],
    "reader": { "provider": "anthropic", "model": "claude-haiku-5-5" }
  }, {
    "id": "m-90ad13f7",
    "name": "Pictures",
    "kind": "image",
    "steps": [
      { "provider": "openrouter", "model": "bytedance-seed/seedream-4.5" },
      { "provider": "openai", "model": "gpt-image-1" }
    ],
    "rules": [
      { "when": "references", "use": { "provider": "openai", "model": "gpt-image-1" } }
    ],
    "reader": null
  }]
}
```

- A value that breaks a rule in data-model.md: `400` naming the field and the model's name.
- `kind` may be left out for `chat`. Changing the kind of a saved model: `400`.
- Deleting a collection, or saving one without a model that agents use: `409` with `data.agents`, as deleting a provider does. Resend with `?confirm=true` to go on.
- `POST /providers/custom` with an id starting `collection.`: `400`.

## Catalogue (changed)

- `GET /catalogue/providers?kind=chat[&for_agent={id}]`: also lists collections that have chat models, with `origin: "collection"`, `connection.status: "connected"` and no `fields`.
- `GET /catalogue/providers/{id}/models[?for_agent={id}]`: works for a collection's id. `id` is the collection model's id, `name` its name, and `routed: true` when it has rules.
- `kind=image` is new: the providers that draw, and collections that have image models. `capability=image` on a collection's models lists those; without it, its chat models.
- `for_agent` needs permission to see the agent and answers with what its owner's role allows. Without it the answer follows the caller's role, except that `settings:providers` sees everything.

## Roles (changed, `roles:manage`)

- `RoleResponse` gets `models: string[] | null`; null is every provider.
- `POST /auth/roles` and `PUT /auth/roles/{role_id}` take `models`. Left out on `PUT`, it stays as it is, so older clients do not lift a limit. An id that is neither a provider nor a collection: `400`.
- `POST /auth/roles/{role_id}/model-check` with `{ models }`, saving nothing:

```json
{ "agents": [
  { "id": "nancy", "name": "Nancy", "work": ["chat", "scheduled"], "model": "Everyday", "state": "will_stop" },
  { "id": "nora", "name": "Nora", "work": ["learning"], "model": "Gemini 3.7 Flash", "state": "stopped" }
] }
```

`stopped`: not allowed by the saved limit either. An agent with work on several models that are not allowed has one entry per model. Only the name of an agent is given, never its configuration.

## Importing an agent (changed)

- `ImportPlan` gets `collections: PlannedCollection[]` (data-model.md). `agent` names the real ids of a collection that is `here`, and the file's reference for any other.
- `ImportPlan.model` is `met` for a collection that is `here` or `will_create` when its usual model or a fallback is connected; else `provider_not_connected`. An activity's note follows the same rule.
- The import request takes the file's references wherever a model is chosen. One that cannot be made: `422` `requirement_unmet`, as for any unmet requirement, naming the field. A reference that is not in the file: `400`.
- `ExportSummary` gets `collections: string[]`, the names that go along with the agent itself; each trigger item names its own.
- An import that makes a collection needs `settings:providers`, checked again on Create.

## Agents and chat (changed)

- Setting a model the owner's role does not allow, when creating, changing, importing or patching an agent, or in `read_image`, `image_gen` or trigger triage settings: `403`, code `model_not_allowed`. An unchanged value is not checked.
- A chat override the person's role does not allow: `403`, code `model_not_allowed`; on the socket, the existing `client_error` with that code.
- `image_gen_settings` gets `collection` (data-model.md).
- Agent responses get `stopped_work` when there is any.
- `ErrorKind` gets `model_not_allowed`. It is the error of a turn that could not start for this reason.
- `VizierResponseStats` gets `route` and `also_used` (data-model.md).
