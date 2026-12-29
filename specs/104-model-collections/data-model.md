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
| `steps` | list of RealModel | at least 1; the first is the usual model, the rest are fallbacks; no duplicates |
| `rules` | list of Rule | ordered, at most 20 |
| `reader` | RealModel or null | required when a rule is about a topic |

**RealModel**: `{ provider, model }`. The provider must not be a collection. When first added it must be offered by a connected provider for chat; one already saved may stay after its provider is disconnected.

**Rule**: `{ when, topic?, use: RealModel }`

| `when` | Fits when |
|---|---|
| `topic` | the reader picked this rule; `topic` is 1 to 200 characters |
| `images` | the message has an image attached |
| `long_chat` | the chat passed 200,000 tokens, or no longer fits the usual model |

## Role (`storage/user.rs`, changed)

New `models: Option<Vec<ProviderId>>`. `None`: every provider, also later ones. `Some(list)`: only these collections and providers; empty allows nothing. Column `models TEXT` (JSON, null by default) on `role`: `add_column_if_missing` on SQLite with an entry in #82, and the same `0037` file on PostgreSQL. A system role ignores it and cannot set it.

Ids that no longer exist stay in the list without effect. Deleting a collection removes its id from every role, so a limited role never becomes unlimited.

## Reply stats (`schema/response.rs`, changed)

Both optional and left out when absent, so old replies read as before.

- `route: { collection, model, chosen: RealModel, reason?: RouteReason }`
  - `chosen`: what the rules picked, before any fallback. The next follow-up keeps this.
  - `reason`: `{ kind: "rule", when, topic? }` or `{ kind: "fallback", from: RealModel, cause }`; absent when the usual model answered. After a rule and then a fallback, it is the fallback.
  - `cause`: `rate_limited`, `unavailable`, `key_rejected`, `no_credit`, `missing`, `too_long`, `paused`, `not_connected`.
- `also_used: [{ provider, model, input_tokens, cached_input_tokens, cache_creation_input_tokens, output_tokens }]`: every other real model that did work.

A candidate skipped because it cannot read images or the chat does not fit it is not a reason of its own: `cause` is `too_long` for size, and for images the reason is `fallback` with cause `no_images`.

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

`stopped_work: [{ work, provider, model, name, reason }]` on an agent. `work` is `chat`, `learning`, `scheduled`, `triggers`, `read_image` or `triage`; `reason` is `not_allowed` or `missing`.
