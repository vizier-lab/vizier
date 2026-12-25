# Contract: Agent tools

No new tools and no changed inputs.

| Tool | Change |
|---|---|
| `create_integration`, `update_integration` | A secret setting may hold `${secret:NAME}`, one of the agent's own secrets. The description says to prefer it to a raw value. |
| `list_integrations` | References are shown; other secrets stay masked. A missing secret shows as `failed` with its name. |
| `set_secret` | Connections that refer to the name use the new value from the next turn; the description says so. Refused with a reason when it would give two bots the same token. |
| `get_secret` | Agent secrets only, as today. No tool lists secrets or asks for a global one. |
| Metavizier's connection tools | The same, with the permissions of the person asking. |

A value filled into a connection is replaced with `[redacted]` in script reports, tool records and errors.
