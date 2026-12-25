# Data model: Remote mode

Nothing is stored in the database.

## Host record (shared state)

Key: `client_host.{agent}.{channel}.{topic}`, each part through `Subject::encode_token`.

| Field | Type | Rule |
|---|---|---|
| `host_id` | string | made once per installation of the app, 1 to 64 characters |
| `user_id` | string | from the socket's principal, never from the frame |
| `name` | string | 1 to 64 characters, no control characters |
| `lends` | string[] | labels to show, 1 to 16, each 1 to 64 characters |
| `binding` | `ClientBinding` | node, connection, tools and categories; checked by `declare::validate` |
| `connected_until_ms` | integer | 45 s after the last beat; in the past means offline |
| `kept_until_ms` | integer | 24 h after the last beat; the record counts as gone after it |

Every write is a `cas`, the beat included: a `put_ttl` could overwrite a successor. So the record holds its own expiry, and `off` writes `kept_until_ms: 0` instead of deleting.

**Invariants**
- One record per conversation.
- Only the connection named in `binding` refreshes it or marks it offline, so a socket that closes late never touches its successor's record.
- The record is a lookup, not permission: the engine compares `user_id` with the request's `borrower` every time.

```text
            on                      beat missed / socket closed
 (none) ───────────► connected ───────────────────────────────► offline
   ▲                 │  ▲   ▲                                    │  │
   │       off       │  │   └───────── on, same host_id ─────────┘  │
   ├─────────────────┘  └── on, other host_id, replace: true ───────┤
   └──────────────────────── off, or 24 h ──────────────────────────┘
```

## Request (engine)

| Field | Type | Rule |
|---|---|---|
| `VizierRequest.borrower` | `Option<Borrower { user_id, connection_id }>` | the connection lets the host's own messages be told apart; `#[serde(skip)]`; cleared on receipt; set per research R4; carried by `RequestWire` |

A resumed turn has none, as it has no `client`.

## Connection (gateway, in memory)

`ClientConnection` gains `lending: bool` (`lend`, `revoke`, `register_lent`) and remembers which pending calls are lent. Revoking ends those and refuses new ones. The connection's own calls are not affected.

## Turn (engine, in memory)

`ClientTools::resolve` takes one `Offer { binding, link, lent }` per device; each entry holds its `link: ClientLink` and `lent: bool`.

## Hosted conversations (main window, in memory)

`stores/remote.ts`: `hosted: Record<topicKey, { state: 'turning_on' | 'on' | 'reconnecting', name, lends }>` and, for every open conversation, `seen: Record<topicKey, { host_id, name, lends, connected }>` from `client_host` frames.
