# Secrets

An agent can keep credentials — API tokens, webhook secrets, passwords — in its own **secret store**. It reads them from its Python scripts and never prints them into the conversation. People manage the store in the WebUI or over the HTTP API; values are masked everywhere after saving.

Secrets belong to exactly one agent. The same name on two agents is two independent values, and one agent cannot read another's, not even to learn that the name exists. For a credential that several agents share, see [Global secrets](#global-secrets).

## How agents use them

An agent can save a secret (for example after you tell it a token) and read it back inside the scripts it runs, to call an API on your behalf. The value is returned to the script only and is hidden from the model: it shows as `[redacted]` in the conversation. Secrets are available in ordinary, scheduled and background turns, never in the dream cycle, because a dream's transcript is summarised into memory and reflection never needs a credential. An invalid name or value is refused with a message and nothing is written.

## Using a secret in a connection

A connection's token, key, header or environment variable can hold the *name* of a secret in place of its value:

```text
${secret:LINEAR_TOKEN}
Bearer ${secret:LINEAR_TOKEN}
```

In the WebUI, press the key button beside the field and pick one, or add a new one from there. The connection keeps the name, and Vizier fills in the value when the connection is used. So:

- replacing the secret is enough: every connection that uses it takes the new value from the agent's next turn. A chat bot reconnects within a few seconds;
- the reference is shown as it is, to people and to the agent, while the value is shown to nobody;
- an agent that manages its own connections can set one up without the value ever being in the conversation;
- if the secret does not exist, the connection says so and does not start. The agent's other connections carry on.

A reference works in the settings that hold a secret: a channel's token, an addon's key, the headers of a remote MCP server and the environment variables of a local one or of the shell. It is refused in an address, a command or its arguments, which are not kept secret. Text around it is kept, and any other `${…}` is ordinary text.

**Who may.** Someone who can change where a connection sends a secret could send it to themselves. So using a secret in a connection, or changing any setting of a connection that uses one, takes the right to manage the agent's secrets as well as its connections. Without it you can still rename the connection, turn it on or off, or remove it.

**Used by** on the Secrets page lists the connections that use each secret. Deleting one that is in use asks first, and names them.

## Global secrets

**Settings → Global secrets** holds credentials for [global MCP servers](./install-integrations.md#global-mcp-servers), for people whose role has **Manage global secrets** (`settings:secrets`). A global server's headers and variables name one as:

```text
${global:secret:GITHUB_TOKEN}
```

The two kinds never mix. An agent cannot read a global secret with `get_secret`, see its name, or use it in a connection of its own; a global server cannot use an agent's secret. If a global server lacks its secret, people who only manage an agent see that the server is not set up correctly, without the name.

Naming a global secret in a server takes both `settings:integrations` and `settings:secrets`, and so does changing any setting of a server that uses one.

> [!WARNING]
> Every agent connected to a global server uses its credential through that server's tools. A global secret keeps the value from being read, not from being used.

## What the model can and cannot see

A secret is handed to the script only. The result the model sees is redacted:

- the script's `stdout`, `result` and traceback are scrubbed;
- the arguments of the calls that read or set a secret are scrubbed in the execution report;
- the redaction is exact-string replacement with `[redacted]`, applied to the whole text.

Once a value has been retrieved during a turn, any later occurrence of it in that turn's tool output is redacted too. Values shorter than eight bytes are not armed for redaction (a short string would corrupt ordinary prose), which is why the minimum stored value is eight bytes.

**The set input is not covered.** The script that sets a secret contains the value, and the agent's request, session history and debug log contain that script. Setting a secret from an agent is therefore a deliberate act with the plaintext in the transcript; setting it from the WebUI or the API is the way to keep it out of agent history entirely. Values set by a person never enter a request, and a later retrieval still only shows `[redacted]`.

**Values used by a connection are covered too.** If a tool, an error or a server's status repeats a value that one of the agent's connections uses, it is shown as `[redacted]`. Only the exact value is recognised: a server that returns it split up or in another encoding, such as base64, is not covered.

**A local server's variables can be read on that machine.** A program running as the same user, an agent's local shell included, can read the environment of a running local MCP server, where the value is. Use a remote server or a [Docker shell](./storage-shell.md) for a secret such an agent must not have.

Redaction is a display and transcript guarantee, not a sandbox: the script itself holds the real value and can send it anywhere the agent can reach.

## WebUI

**Secrets** is in the agent menu (the agent card at the top of its column), under **Running it**, for people who may manage the selected agent's secrets. The page is a searchable, paginated table of each name with its server-computed mask, the connections that use it, and when and by whom it last changed, with **Recent changes** beside it (the newest 20 create/replace/delete events, with actor and time but never a value or hash).

- **Add secret** asks for a name and a value. The value field is a password field and is never shown again.
- **Replace** writes a new value to the same name; the old one is not fetched or displayed.
- **Delete** asks for confirmation and names the secret. The agent's next retrieval returns `not_found`.

There is no reveal, export, share or expiry action. A `403` renders a permission notice rather than an empty page; hiding the nav item is not the protection — every route checks the permission.

## Limits

| Item | Rule |
|------|------|
| Name | 1–128 bytes, ASCII letters, digits, `.`, `_`, `-`; case-sensitive |
| Value | 8–65,536 UTF-8 bytes, stored exactly as supplied (no trimming or normalisation) |
| Change log | newest first; 20 by default, at most 100 per request |

## HTTP API

### An agent's secrets

All routes require a bearer token. A **secret manager** is a system role, or a holder of the `agents:secrets` role permission who owns the agent or holds `agents:manage_all`. Secrets are never shared. There is no read-only secret permission.

| Method | Path | Purpose |
|--------|------|---------|
| `GET` | `/api/v1/agents/{id}/secrets` | Names, masks, last change and `used_by`, the connections that refer to each; `?q=`, `?sort=name\|updated`, and `?limit=` for a page with `total` and `counts` |
| `PUT` | `/api/v1/agents/{id}/secrets/{name}` | Create (`201`) or replace (`200`); body is `{ "value": "…" }` |
| `DELETE` | `/api/v1/agents/{id}/secrets/{name}` | Delete; `404` when the name does not exist |
| `GET` | `/api/v1/agents/{id}/secrets/events?limit=20` | Change log |

### Global secrets

For `settings:secrets`. The same shapes, except that `used_by` lists global MCP servers.

| Method | Path | Purpose |
|--------|------|---------|
| `GET` | `/api/v1/global-secrets` | Names, masks, last change and `used_by` |
| `PUT` | `/api/v1/global-secrets/{name}` | Create (`201`) or replace (`200`); body is `{ "value": "…" }` |
| `DELETE` | `/api/v1/global-secrets/{name}` | Delete; `404` when the name does not exist |
| `GET` | `/api/v1/global-secret-events?limit=20` | Change log |

No response contains a value. `GET` and `PUT` return a mask produced by the same rule integrations use (`••••` and the last four characters, only when the value is longer than eight). That mask is a display convention, not a partial reveal you can reconstruct.

## Rotation, deletion and storage

Replacing a value takes effect for the very next retrieval, and for connections that use it from the agent's next turn. No agent restarts and no running turn is aborted: a turn that is running finishes with the value it started with. Setting a new value does not make the old one invalid; revoke that where it came from. Deleting is immediate and permanent: the row and a `deleted` event are written in one transaction, and the agent's next lookup finds nothing. Setting the name again creates a fresh secret (`created`), with a new `created_at`.

Every write records an event (who — a person or the agent — what, and when) in `agent_secret_event`; the event holds no value. Deleting an agent removes both its secrets and its events. Changes to global secrets are recorded the same way in `global_secret_event`.

Values are stored as authenticated ciphertext in the embedded SQLite database. They are encrypted at rest with the workspace key and decrypted only in memory for their consumer; the WebUI and HTTP API still mask them after decryption. **There is no expiry and no version history.** The key is separate from the database and must be backed up: see [Encryption at Rest](./encryption.md) for key sources, backup/restore and what to do if the key is lost.
