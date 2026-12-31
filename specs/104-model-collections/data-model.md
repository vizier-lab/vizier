# Data Model: Model Collections

## Collection (`schema/collection.rs`, new)

Table `model_collection`: `id TEXT PRIMARY KEY`, `data TEXT NOT NULL` (JSON), as `custom_provider` is stored. SQLite creates it with `CREATE TABLE IF NOT EXISTS`; PostgreSQL in `0037_model_collections.sql`.

| Field | Type | Rules |
|---|---|---|
| `id` | `ProviderId` | `collection.<8 hex>`, given by the server, never changes |
| `name` | string | trimmed, 1 to 64 characters, unique among collections regardless of case |
| `models` | list of CollectionModel | ordered; may be empty, and is then not offered |
| `created_at`, `updated_at` | `Timestamp` | |

## CollectionModel

| Field | Type | Rules |
|---|---|---|
| `id` | string | `m-<8 hex>`, given by the server; a client sends it back to keep it |
| `name` | string | trimmed, 1 to 64 characters, unique in the collection regardless of case |
| `kind` | `chat` or `image` | set when it is made, never changes |
| `steps` | list of RealModel | at least 1; the first is the usual model, the rest are fallbacks; no duplicates |
| `rules` | list of Rule | ordered, at most 20 |
| `reader` | RealModel or null | a chat model in both kinds; required when a rule is about a topic |

**RealModel**: `{ provider, model }`. The provider must not be a collection. When first added it must be offered by a connected provider for chat; one already saved may stay after its provider is disconnected. In an image model, the provider must be one that draws and be connected, and the model id must not be empty (research R19).

**Rule**: `{ when, topic?, use: RealModel }`

| `when` | Kind | Fits when |
|---|---|---|
| `topic` | both | the reader picked this rule; `topic` is 1 to 200 characters |
| `references` | image | the request has reference images |
| `images` | chat | the message has an image attached |
| `long_chat` | chat | the chat passed 200,000 tokens, or no longer fits the usual model |

A condition of the other kind is refused.

## Image settings (`schema/agent.rs`, changed)

`ImageGenToolSettings` gets `collection: { id, model } | null`. When set, it replaces `provider` and `model`; `model` is the id of a collection model of kind `image`.

`ImageGenerateOutput` gets two optional fields, present only when a rule or a fallback decided: `drawn_by` (the real model) and `because`.

## Role (`storage/user.rs`, changed)

New `models: Option<Vec<ProviderId>>`. `None`: every provider, also later ones. `Some(list)`: only these collections and providers; empty allows nothing. Column `models TEXT` (JSON, null by default) on `role`: `add_column_if_missing` on SQLite with an entry in #82, and the same `0037` file on PostgreSQL. A system role ignores it and cannot set it.

Ids that no longer exist stay in the list without effect. Deleting a collection removes its id from every role, so a limited role never becomes unlimited.

## Agent file (`agent_file/vizierfile.rs`, changed)

`Requirements` gets `collections: Vec<CollectionRequirement>`, left out when empty.

**CollectionRequirement**: `{ ref, name, models }`. `ref` is `collection.<n>`; `models` are CollectionModels whose `id` is `m-<n>`, unique in the file. The rest is as above, without dates. A choice elsewhere in the file uses `ref` as its provider and `m-<n>` as its model. Real ids have 8 hex digits, so the two are never confused, and a file reference is refused everywhere but in an import. A repeated `ref`, a reference to nothing, or a value that breaks a rule makes the file unreadable, with the reason.

**PlannedCollection** (`agent_file/mod.rs`): the requirement, `state`, and `unavailable` (its real models that no connected provider offers).

| `state` | When | Create |
|---|---|---|
| `here` (`id`) | one of that name has the models the file uses | uses it, unchanged |
| `will_create` | none has that name, and the person may make it and use it | makes it, if still used |
| `unavailable` (`reason`) | `model_missing`, `role_providers` or `role_models` | needs another model |

## Reply stats (`schema/response.rs`, changed)

Both optional and left out when absent, so old replies read as before.

- `route: { collection, model, chosen: RealModel, reason?: RouteReason }`
  - `chosen`: what the rules picked, before any fallback. The next follow-up keeps this.
  - `reason`: `{ kind: "rule", when, topic? }` or `{ kind: "fallback", from: RealModel, cause }`; absent when the usual model answered. After a rule and then a fallback, it is the fallback.
  - `cause`: `rate_limited`, `unavailable`, `key_rejected`, `no_credit`, `missing`, `too_long`, `no_images`, `no_references`, `bad_size`, `paused`, `not_connected`.
- `also_used: [{ provider, model, input_tokens, cached_input_tokens, cache_creation_input_tokens, output_tokens }]`: every other real model that did work.

A model passed over because it is not able has cause `no_images` or `too_long`.

## In memory

**ModelPauses** (on `VizierDependencies`): `(ProviderId, model) → ends at`.

| From | Event | To |
|---|---|---|
| ready | failure marked "pause" in research R4 | paused for 5 minutes |
| paused | time is up, or an agent restarts on this node | ready |
| paused | every able candidate is paused, so it is tried, and works | ready |
| paused | the same, and it fails | paused for 5 minutes from now |

**Route** (in `VizierModel`, one per piece of work): the candidates in order, each `ready`, `skipped(cause)` or `failed(cause)`; the index in use; the reason; tokens per candidate.

## Candidate order

1. The model of the rule that fit, if able.
2. The usual model.
3. The fallbacks in order.

Duplicates are dropped, keeping the first. Not able ones are dropped. Paused ones are passed over unless all are paused.

## Stopped work (computed)

`stopped_work: [{ work, provider, model, name, reason }]` on an agent. `work` is `chat`, `learning`, `scheduled`, `triggers`, `read_image`, `triage` or `image_gen`; `reason` is `not_allowed` or `missing`.
