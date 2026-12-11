# Contract: Rail arrangement HTTP API

Both routes are under `/api/v1`, behind `require_auth`, and act only on the signed-in person: the person is the caller's own user id, never a path or body value. The desktop app reaches them through the dispatcher. Errors use the standard envelope (`vizier-http/src/error.rs`). Authorization and validation are in `vizier_core::service::rail`; the handlers translate.

The arrangement's shape and rules are in [../data-model.md](../data-model.md).

## `GET /auth/users/me/rail`

`200`:

```json
{
  "arrangement": {
    "agents": [
      { "type": "tile",   "id": "nancy" },
      { "type": "folder", "id": "f_8x2kq0", "tiles": ["orion", "vesta"] }
    ],
    "apps": []
  }
}
```

`arrangement` is `null` when the person has never saved one. That is the one signal the WebUI uses to adopt the old browser-only order (research D8).

## `PUT /auth/users/me/rail`

Replaces the sections named in the body and leaves the others as stored, atomically.

```json
{ "agents": [ { "type": "tile", "id": "nancy" } ] }
```

- Either key may be left out; a body with neither is `422`. `[]` is a valid section (it empties it).
- Idempotent: the same body twice leaves the same arrangement.
- `200` with the same shape as `GET`, `arrangement` never `null`, showing both sections as now stored.

### Errors

| Status | `code` | When |
|---|---|---|
| `401` | (standard) | no valid session |
| `422` | `rail_invalid` | a rule of the data model is broken; `message` is one line, for example `Folder f_8x2kq0 is empty.`, `Tile nancy appears twice in agents.`, `The rail is too large.` |
| `422` | `rail_empty_update` | the body names no section |

No other error is specific to this route. A storage failure is the standard `500` with the message `Failed to save the rail`.

## OpenAPI

Registered in `vizier-http/src/lib.rs` with `utoipa`: paths `api::v1::rail::get` and `api::v1::rail::put`; schemas `RailArrangement`, `RailEntry` (tagged on `type`), `RailResponse`, `RailUpdate`. `webui/app/api/schema.d.ts` is regenerated from them.

## Not in this contract

No history, no per-device variant, no other person's arrangement, no way to read which folders are open.
