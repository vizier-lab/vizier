# Contract: `client_host` frames

On the conversation's socket (WebSocket, app IPC and gRPC stream alike). Extends the [client tools protocol](../../019-client-tools/contracts/client-tools-protocol.md). API version 1.4.

## Client to server

**Turn on**, also sent after every reconnect:

```json
{ "client_host": { "on": {
  "host_id": "b1f0…", "name": "MacBook Pro", "lends": ["Web browser"],
  "client_tools": [], "client_categories": [], "replace": false } } }
```

`client_tools` and `client_categories` are as on a message, with the same limits, and at least one tool.

**Beat**, every 15 s: `{ "client_host": { "beat": { "host_id": "b1f0…" } } }`

**Turn off**: `{ "client_host": { "off": { "host_id": "b1f0…" } } }`. Accepted from any socket of the person that names the current host, so an app can clear what it left behind. Turning off what is not on does nothing.

## Server to client

To every socket of the conversation on each change and beat, and to a socket when it opens if there is a record:

```json
{ "client_host": { "host_id": "b1f0…", "name": "MacBook Pro", "lends": ["Web browser"],
  "state": "connected", "fresh_ms": 45000 } }
```

- `state`: `connected`, `offline` or `off`.
- With `connected`, a client shows the host as offline when `fresh_ms` pass without another frame.
- A host that sees another `host_id` was replaced and stops lending.

`client_tool_call` gains `lent: true` on a call made for a message from another device. It is left out otherwise.

## Refusals

`client_error` with one of:

| Code | When |
|---|---|
| `host_forbidden` | the caller is an API key or an agent acting for someone |
| `host_taken` | another host has the conversation and `replace` is not true. `message` names it |
| `host_unknown` | a beat with no record or for another connection. The client sends `on` again, unless it was replaced |
| `invalid_host` | a field breaks its rule |
| `host_failed` | the record could not be read or stored; the client tries again |
| the codes of `client_tools` | a declaration is not valid |

## What the agent sees

Lent tools are named and described like any client tool. The engine ends the turn's context with a `## Remote Mode` section:

- connected: `The person's computer "MacBook Pro" lends its tools (Web browser) to this conversation. They may be away from it: until they are back they can't sign in or prove they are human there.`
- offline: `The person's computer "MacBook Pro" usually lends its tools (Web browser) to this conversation, but it is offline, so you don't have them.`

The note is left out when the message came from the host itself.

Errors of a lent call: `host_offline: … nothing was done`, `host_lost: … it may or may not have been done; look before trying again`, `remote_off: the person turned remote mode off`.
