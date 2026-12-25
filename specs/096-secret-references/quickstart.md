# Quickstart: verify 096 end to end

## Setup

- **People**: root; ana (`agents:create`, `agents:integrations`, `agents:secrets`); bob (the same without `agents:secrets`), with an agent of his own; ivy (`settings:integrations` only); sam (`settings:secrets` only).
- **Agents**, on the offline `dummyplug`: `atlas` (ana's, with the `mcp` grant), `nova` (bob's), `steward` (Metavizier).
- **MCP**: the test servers of the existing MCP tests: a remote one that wants a header and reports what it got to the test, and one that repeats the header in its error.
- **Driving the steps**: send `tools`, the tool's name, then the JSON request; the reply echoes the result.
- **Runs**: (T) = `cargo test -p vizier-core secret_ref`, `cargo test -p vizier-core --test dummyplug_e2e secret_ref`, `cargo test -p vizier-http --test global_secrets`, `cargo test -p vizier-grpc`. (W) = `just web-check`. (UI) = `just run`, at 1280 and 390 px, light and dark. Storage tests also run on PostgreSQL.

## 1. Use a secret (Story 1)

| Step | Do | Expect |
|---|---|---|
| (T) | ana stores `LINEAR_TOKEN` on `atlas`, adds a server with `Bearer ${secret:LINEAR_TOKEN}`; `tools`, then one of its tools | it works; the server got the real token |
| (T) | read the connection over HTTP, gRPC and `list_integrations` | the reference is readable, the value nowhere |
| (T) | the same for each kind with a secret field, from the registry | all resolve; a new kind is covered without a new test |
| (T) | `atlas` calls `create_integration` with a reference | accepted; tools from the next turn |
| (T) | `${HOME}`, `${secret:}`, a reference in the URL, a secret whose value is `${secret:OTHER}` | kept as text; refused; refused; used as it is |
| (UI) | pick a secret in the server form, an addon and a bot token; add a new one from the picker | inserted beside `Bearer `; nothing typed is lost |

## 2. Change it once (Story 2)

| Step | Do | Expect |
|---|---|---|
| (T) | replace the secret; next message | the server got the new token; other connections were not rebuilt |
| (T) | replace it while a `slow` turn runs | the turn finishes; the next uses the new value |
| (T) | the same with the event dropped, for a server and for a bot on a fake reader | next turn; within 10 seconds |
| (T) | delete the secret; then add it again | `failed`, naming it, and nothing was sent; then it works without an edit |
| (T) | a value with a line break in a header, and in the shell's environment | `failed`, naming the secret, not the value |
| (T) | make storage fail while reading secrets | readers stay; the turn has only built-in tools |

## 3. Global secrets (Story 3)

| Step | Do | Expect |
|---|---|---|
| (T) | sam adds one; root uses it in a global server; connect `atlas` and `nova` | both use the tools |
| (T) | `get_secret` with its name on `atlas`; `context`; Metavizier acting for root | not found, not mentioned, refused |
| (T) | an agent reference on a global server; a global one on `atlas` | both refused with the reason |
| (T) | replace it with the event dropped | both agents use the new value from the next turn |
| (T) | ana reads the server's status while the secret is missing | a fixed reason without the name; root sees the name |
| (T) | every operation as ana, ivy and an API key without the permission | `403` |
| (T) | read the stored row and the event list | encrypted; names only |

## 4. Nobody gets around it (Story 4)

| Step | Do | Expect |
|---|---|---|
| (T) | root gives `nova` a server with a reference; bob changes its URL, its command, another header, the reference | each `403`, nothing stored |
| (T) | bob turns it off, on, renames it, removes the reference, deletes it | allowed |
| (T) | bob removes the reference and changes the URL in one save | allowed; the value was never sent |
| (T) | the same through `steward` for bob, and as ivy on a global server | the same answers |
| (UI) | bob opens the form | read-only settings with the reason; no key button |

## 5. Deleting, tokens, privacy (Story 5 and the rest)

| Step | Do | Expect |
|---|---|---|
| (UI) | delete a secret used by two connections | both named; then both show it as missing |
| (T) | two agents, each `${secret:BOT}` with different tokens | both run |
| (T) | the same token typed on one and by reference on the other; then by replacing a secret | `409 token_in_use` both times |
| (T) | call the server that repeats its header in the error; read the reply, history, status, log, telemetry | `[redacted]` everywhere |
| (T) | export `atlas` without secrets; import it under another name as ana, then as bob | the reference is kept and its secret asked for; for bob the field is asked for |
| (T) | upgrade a database from the previous version | connections unchanged; only the system role has `settings:secrets` |

## 6. By hand

`just run` on SQLite and PostgreSQL, then two nodes over the bus: replace a real bot's token on the node that doesn't run it, and time the reconnect.
