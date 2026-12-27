# Contract: policy

Routes under `/api/v1/install-integrations`, all needing `settings:integrations`, persons only.

| Route | Does |
|---|---|
| `GET /kinds`, `GET /servers` | each gains `availability` and `agents_covered`. `on` stays and is `availability != off` |
| `GET /policies/{addon\|server}/{id}` | the policy, and how many agents have a setup of their own under it |
| `PUT /policies/{addon\|server}/{id}` | sets it whole |
| `POST /policies/{addon\|server}/{id}/check` | what setting it would do: agents gained, names in the way, missing settings, needed addons that come along |

```json
{ "all": { "availability": "available", "settings": { "api_key": { "hold": "locked", "value": "${global:secret:BRAVE_API_KEY}" },
                          "count": { "hold": "default", "value": 10 } } },
  "chosen": { "agents": ["talos"], "availability": "required", "settings": {} } }
```

Refusals (`409` unless said): `needs_setting {fields}`, `turned_off`, `name_in_use {agents}`, `422` with a message for a secret that isn't a reference to a global one, `not_found`.

## What an owner sees

`GET /agents/{id}/integrations` gains on each entry:

```json
"policy": { "availability": "required", "locked": ["api_key", "url"], "defaults": ["count"], "turned_off_here": false, "values": { "count": 10 } }
```

An entry that exists only through a policy has the id `policy:<kind>` and no other fields filled in. A locked secret is never named, not even its reference; `values` holds only what isn't secret. A default that was turned off is still listed, with `enabled: false`.

`POST /agents/{id}/integrations/policy/{kind}` `{ "on": false }` turns a default off or on again for this agent.

## Refused under a policy

`409 set_by_administrator { "what": "required" | "locked", "fields": [] }`, text: "Data Guard is required here by your administrator." For:

| Way | Required | Locked field |
|---|---|---|
| delete, turn off, disconnect: page, API, gRPC | refused | |
| the agent's own `*_integration` tools | refused | refused |
| Metavizier, for a person | refused | refused |
| change settings | | refused |
| add one of the same kind | refused if the agent has its own already; a first one holds the settings left to the owner | |
| importing an agent | kept aside | kept aside |
| add or rename a server to a required one's name | refused | |

Each row is one test (SC-003).
