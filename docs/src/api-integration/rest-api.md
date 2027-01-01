# REST API

Base URL: `http://localhost:<port>/api/v1`. Interactive docs: `http://localhost:<port>/swagger` (OpenAPI JSON at `/openapi.json`). The Swagger spec covers the core endpoints; this page lists everything the router actually mounts.

## Response envelope

Every JSON endpoint returns:

```json
{ "status": 200, "message": null, "data": { ... } }
```

`status` mirrors the HTTP status. On error `data` is `null` and `message` holds the reason.

## Authentication

### Login

```http
POST /api/v1/auth/login
{ "username": "alice", "password": "…" }
→ { "data": { "token": "eyJ…" } }
```

### Sending credentials

| Method | Header / param | Notes |
|--------|----------------|-------|
| JWT | `Authorization: Bearer <jwt>` | Expires after `jwt_expiry_hours` (default 30 days) |
| API key | `Authorization: ApiKey <key>` | Keys start with `vk_`; created under `/auth/api-keys`. Acts as the owning user: same permissions, and the same conversations for the same agent, channel and topic. A key limited to live voice gets conversations of its own instead |
| WebSocket | `?token=<jwt>` query parameter | Only when no `Authorization` header is present |

### First-run setup

| Method | Path | Auth | Description |
|--------|------|------|-------------|
| `GET` | `/auth/setup-status` | none | `{ "needs_setup": bool }` — true until a user exists |
| `POST` | `/auth/setup` | none | `{ "username", "password" }` — creates the first user with the `superadmin` system role. Fails once any user exists |

### Account

| Method | Path | Permission | Description |
|--------|------|------------|-------------|
| `GET` | `/auth/users/me` | any | Current user, role, permissions |
| `GET` / `PUT` | `/auth/users/me/profile` | any | Your [profile](../configuration/user-profile.md): `alias[]`, `display_name`, `bio`, `notes`, `look` (the drawn face), `avatar` (`drawn` or `photo`, with `photo_upload`: the id of a file you uploaded), `welcome_done`. An absent field keeps what is stored, an empty text clears it, and a refused one (`too_long`, `bad_look`, `bad_photo`, `photo_not_found`, `photo_too_large`) changes nothing. The old `discord_*` and `telegram_*` fields are read-only; a new value is refused with `422 connect_required` |
| `GET` | `/people?ids=a,b` | any | The name, username, role, bio and face of up to 100 people. Unknown ids are left out |
| `GET` | `/people/{user_id}/card` | any | One person, and the agents you both can use: how many, and the four you talked to last |
| `GET` / `PUT` | `/auth/users/me/rail` | any | Your rail's order and folders: `{agents}`, a list of tiles and folders. `GET` answers `arrangement: null` until one is saved; `PUT` without `agents` is refused. `422 rail_invalid`, `422 rail_empty_update`. See [Arranging the Rail](../configuration/rail.md) |
| `GET` | `/auth/users/me/connections` | any | `links` (connected accounts), `unverified` (old hand-typed ids), `events` (recent changes). See [Connected Accounts](../configuration/channel-identities.md) |
| `POST` | `/auth/users/me/connections/preview` | any | `{ "code" }`: what confirming would connect, without using the code |
| `POST` | `/auth/users/me/connections` | any | `{ "code" }`: connect the account. `404 connect_code_unavailable`, `409 platform_linked_elsewhere`, `429 rate_limited` (10 attempts per person and address in 10 minutes) |
| `DELETE` | `/auth/users/me/connections/{platform}` | any | Unlink `discord` or `telegram`; `404 not_linked` |
| `DELETE` | `/auth/users/me/connections/{platform}/unverified` | any | Remove the hand-typed values for a platform |
| `POST` | `/auth/change-password` | `settings:password` | `{ "current_password", "new_password" }` |
| `GET` / `POST` | `/auth/api-keys` | `settings:api_keys` | List / create `{ "name", "expires_in_days"? }` → `{ id, name, key, expires_at }` (the `key` is shown once) |
| `DELETE` | `/auth/api-keys/{key_id}` | `settings:api_keys` | Revoke |

### Users and roles

| Method | Path | Permission | Body |
|--------|------|------------|------|
| `GET` / `POST` | `/auth/users` | `users:manage` | `{ "username", "password", "role_id"? }` |
| `PUT` / `DELETE` | `/auth/users/{user_id}` | `users:manage` | `{ "username"?, "role_id"?, "password"? }` |
| `GET` / `POST` | `/auth/roles` | `roles:manage` | `{ "name", "permissions": [..] }` |
| `PUT` / `DELETE` | `/auth/roles/{role_id}` | `roles:manage` | same |
| `GET` | `/auth/roles/available-permissions` | `roles:manage` | All permission strings |

Role permissions (`GET /auth/roles/available-permissions` returns the live list): `users:manage`, `roles:manage`, `settings:providers`, `settings:integrations`, `settings:secrets`, `agents:view_all`, `agents:manage_all`, `agents:create`, `metavizier`, `settings:api_keys`, `settings:password`, and the feature limits `agents:secrets`, `agents:integrations`, `agents:functions`, `agents:public_webhooks`, `agents:shell`, `agents:model_override`, `agents:share_conversations`. A retired name is refused with a `400` that names its replacement; `agents:shell_config` is accepted and stored as `agents:shell`. The built-in `superadmin` role is a *system* role that bypasses all checks. Per-agent access is described in [Ownership and sharing](../configuration/agents.md#ownership-and-sharing).

## Agents

All agent routes require auth. Visibility: owner, a sharee, `agents:view_all` or `agents:manage_all`. Editing, deleting and sharing: owner or `agents:manage_all`. A `403` names what is missing (`Your role doesn't include agents:secrets`, `Your share doesn't include memory:write`). Agent responses carry `access: { level, actions }` for the caller.

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/agents` | Summaries of agents you can see |
| `POST` | `/agents` | Create — body in [Agent Configuration](../configuration/agents.md) |
| `GET` | `/agents/health` | Process status of every agent |
| `GET` | `/agents/{id}` | Full config |
| `PUT` | `/agents/{id}` | Replace config (same body as create). Restarts the agent |
| `DELETE` | `/agents/{id}?delete_workspace=true\|false` | Delete; optionally wipe `agents/{id}/` on disk |
| `GET` | `/agents/{id}/ping` | Liveness of one agent |
| `POST` | `/agents/{id}/restart` | Restart the agent without changing its config |
| `GET` | `/agents/{id}/usage?start_date&end_date&activity` | Usage report: cost, tokens, activities, models, costliest conversations (see [Agents › Usage](../configuration/agents.md#usage)) |
| `GET` | `/agents/{id}/usage/conversation?channel&topic&…` | One conversation's model calls |
| `GET` / `PATCH` | `/agents/{id}/sharing` | `{ "add": [user_id], "remove": [user_id] }` |
| `GET` / `PUT` | `/agents/{id}/core` | **Deprecated** — the agent's Core. Use `/agents/{id}/memory/doc/core/soul`; same document, same shapes |
| `GET` / `POST` | `/agents/{id}/core/history` | **Deprecated** — version history of the Core, projected from its memory revisions |
| `GET` | `/agents/{id}/secrets` | Secret names, masks, last change and `used_by` — see [Secrets](../configuration/secrets.md#http-api) |
| `PUT` | `/agents/{id}/secrets/{name}` | Create (`201`) or replace (`200`) one secret; body `{ "value": "…" }` |
| `DELETE` | `/agents/{id}/secrets/{name}` | Delete one secret; `404` when absent |
| `GET` | `/agents/{id}/secrets/events?limit=20` | Secret change log (no values) |
| `POST` | `/agents/{id}/chat` | **Synchronous chat** (see below) |
| `POST` | `/agents/{id}/btw` | **Side chat**: one off-the-record question, never saved (see below) |
| `POST` | `/agents/{id}/action-review` | Judges an action of a [client tool](./client-tools.md) before the client takes it, against what the person said in that conversation: `{ channel_id, topic_id, action: { what, content, stopped_because, needs_request }, facts?, earlier?, files?, paused_at? }` → `{ verdict: "allow" \| "refuse" \| "ask", reason, asked_in?, reviewed, message? }`. Whatever goes wrong is `ask` with `reviewed: false`: ask the person |

### Synchronous chat

```http
POST /api/v1/agents/{id}/chat
{
  "channel_id": "my-integration",
  "topic_id": "ticket-42",
  "content": "Summarize the attached file",
  "attachments": [ { "filename": "a.pdf", "content": { "url": "https://…/a.pdf" } } ]
}
→ { "data": { "content": "…", "stats": { "total_tokens": 1234, … }, "attachments": [] } }
```

Blocks until the agent's final message. The session is `(agent, HTTP(username, channel_id), topic_id)` — the same sessions the WebSocket uses, so history is shared. Attachment `content` is one of `{ "url": "…" }`, `{ "base64": "…" }`, `{ "bytes": [..] }`, or `{ "local": "/api/v1/files/<id>" }` (from an upload).

### Side chat

```http
POST /api/v1/agents/{id}/btw
{
  "channel_id": "vizier-webui",
  "topic_id": "k3j9xq0a2b",
  "question": "Is the plan you just gave realistic for a team of two?",
  "turns": [ { "question": "What did you mean by 'phase two'?", "answer": "The migration of …" } ]
}
→ { "data": { "answer": "For two people it's tight but doable if …", "stats": { "model": "…", "input_tokens": 1234, … } } }
```

Asks the agent one side question beside one of **your own** conversations, and returns the answer. The session is `(agent, HTTP(username, channel_id), topic_id)`, so a caller can only ask beside their own conversations; the topic need not exist, and a side chat never creates it.

| Field | Rules |
|-------|-------|
| `question` | Trimmed; 1–4,000 characters |
| `turns` | Optional. The earlier turns of this side chat, oldest first, carried by the client: the server keeps none. Every `turns` entry plus `question` totals at most 32,000 characters |

| Status | Meaning |
|--------|---------|
| `403` | You cannot view the agent |
| `404` | No such agent |
| `408` | No answer within the agent's `prompt_timeout` |
| `422` | Invalid: empty or over-long question, or the side chat is full (start a new one) |
| `429` | More than 5 side-chat questions in 60 seconds for this user; carries `Retry-After` |
| `500` / `503` | The agent answered with an error, or its response channel closed (`503` when the agent is unavailable) |

A rejected request is refused before anything reaches the agent, so it costs no tokens.

Guarantees:

- **Nothing is saved.** No history entry, no title or topic, no turn record, no scratchpad, memory or notification, and the response has no history id. The only record is one usage row per answered call.
- **No tools.** The model is offered none, and any tool call it makes anyway is dropped: the answer is then a fixed "I can't use tools in a side chat" notice.
- **The agent answers as itself**: same system prompt, Core, owner profile and model as the conversation, and it sees the conversation as its next turn would, then `turns`, then `question`.
- **Not resumable.** A restart mid-answer fails the request; ask again.
- It queues behind a turn already running in the same conversation, like any message.

### Version history (memories, Core included)

Every save of a memory concept — by the agent (`memory_write`, …, in conversation or a dream cycle), the WebUI, the API, an import, or a rollback — appends a full-content revision tagged with who saved it and why. History is append-only; a rollback is just a new save.

There is one kind of document and one set of routes: `/agents/{id}/memory/history/{bundle}/{path}` (nested paths allowed, `.md` optional). The agent's Core is the document at `core/soul`, so its history is `/agents/{id}/memory/history/core/soul`. Access rules are the ones for reading the document.

The older `/agents/{id}/core/history` (list, one version, diff, rollback) still answers, with unchanged shapes, as a deprecated projection over those same revision rows — see [Agents → Core](../configuration/agents.md#core).

| Method | Path | Query / body | Returns |
|--------|------|--------------|---------|
| `GET` | `…/history` | `?offset=0&limit=50` (max 200) | Paginated list, newest first: `{ revisions: [ { seq, is_current, size_bytes, actor, trigger, created_at, deleted? } ], total, offset, limit }` — no content, so listing 1,000 versions is cheap |
| `GET` | `…/history` | `?seq=N` | One version with `content` (memory versions also carry parsed `title` / `tags`; a deletion entry has `content: null`, `deleted: true`) |
| `GET` | `…/history` | `?to=B` or `?from=A&to=B` | Line diff — the changes `to` introduced relative to `from` (`from` defaults to `to - 1`): `{ from_seq, to_seq, additions, deletions, hunks: [ { old_start, old_lines, new_start, new_lines, lines: [ { op: "equal"\|"insert"\|"delete", old_line, new_line, text } ] } ] }` |
| `POST` | `…/history` | `{ "seq": N }` | Restore version `N` as a **new** revision → `{ no_change, new_seq, restored_from }`. `no_change: true` when `N` is already identical to the current content. Restoring a content version of a deleted memory recreates it |

`actor` is `{ "type": "agent" }`, `{ "type": "user", "user_id", "username" }` or `{ "type": "system" }`; `trigger` is `{ "type": "conversation" | "reflection" | "dream" | "webui" | "api" | "import" | "baseline" }` or `{ "type": "rollback", "restored_from": N }`. A version a reflection wrote also has `learning_entry_id`, its [learning journal](../configuration/agents.md#learning-from-chats) entry, and one a dream wrote has `dream_cycle_id`. A document that pre-dates the feature gets a `system` / `baseline` `seq: 1` the first time it is saved or listed. Unchanged saves add no revision. Restoring a deletion entry is `400`; an unknown `seq` is `404`. History is removed with the agent and is **not** part of bundle export/import; edits made directly to the markdown files on disk are not versioned.

```sh
curl -H "Authorization: Bearer $TOKEN" "$BASE/agents/$AGENT/core/history?to=3"          # what v3 changed
curl -H "Authorization: Bearer $TOKEN" "$BASE/agents/$AGENT/memory/history/default/tea?seq=2"
curl -X POST -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
     -d '{"seq": 2}' "$BASE/agents/$AGENT/core/history"                                  # restore v2 as a new version
```

### Channel / topics (sessions)

Under `/agents/{id}/channel/{channel_id}`. The WebUI uses `channel_id = "vizier-webui"`; integrations can use any string.

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/topics` | Topics in this channel (`topic_id`, `title`, `is_thinking`) |
| `GET` | `/topic/{topic_id}/history?before=<ts>&limit=<n>` | History entries (requests, responses, tool calls, commands, checkpoints). A request sent by a signed-in person has `sender.user_id`, the id to ask [`/people`](#account) about; `user` is the username they had then, which may since belong to someone else |
| `GET` | `/topic/{topic_id}/detail` | Session detail |
| `DELETE` | `/topic/{topic_id}` | Delete the session and its history |
| `ANY` | `/topic/{topic_id}/chat` | **WebSocket** upgrade |

### Memory, tasks, skills, learning

| Prefix | Docs |
|--------|------|
| `/agents/{id}/memory/*` | [Memory → HTTP API](../configuration/memory.md#http-api) |
| `/agents/{id}/tasks[/ {slug}]` | [Agents → Tasks](../configuration/agents.md#tasks) |
| `/agents/{id}/skills[/ {slug}]` | [Skills → HTTP API](../configuration/skills.md#http-api) |
| `/agents/{id}/learning`, `/agents/{id}/learning/{entry_id}` | [Agents → Learning from chats](../configuration/agents.md#learning-from-chats) |
| `/agents/{id}/dream/{trigger,status,journal,journal/{entry_id},cycles,nights}` | [Agents → Dreams](../configuration/agents.md#dreams) |

## Integrations (channels, addons, MCP)

Discord and Telegram bots, addons (Shell, HTTP, Brave Search, Office) and MCP servers are **integrations**, each owned by one agent. Reads need view access to the agent; changes need the `agents:integrations` role permission and owning the agent (or `agents:manage_all`). Integrations are never shared.

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/integrations/kinds` | The catalogue of kinds and their settings fields; `turned_off` is true for one that is [off for every agent](#integrations-for-everyone) (`/integrations/kinds/{id}/icon` is public) |
| `GET` / `POST` | `/agents/{id}/integrations` | List / create `{ "kind", "name", "settings" }` |
| `PUT` / `DELETE` | `/integrations/{id}`, `/agents/{id}/integrations/{iid}` | Change settings / delete. Secret values come back masked, and sending the mask back keeps the stored value |
| `GET` / `PUT` | `/agents/{id}/integrations/grants` | Which families (`mcp`, `addon`, `channel`) the agent may manage for itself |
| `GET` | `/agents/{id}/integrations/events` | Who changed what (setting names, never values) |
| `GET` | `/agents/{id}/global-servers` | The global MCP servers the agent is connected to and, for someone who manages its integrations, those it could be: `{ can_manage, own_servers_on, items }`. Never an address or a setting |
| `PUT` | `/agents/{id}/global-servers/{server_id}` | Connect or disconnect it: `{ "connected" }` |

Changes apply from the agent's next turn and never restart it.

Creating or changing an integration whose kind this build left out (Discord without `channel-discord`, for example) is refused with `422`, `code: "capability_unavailable"` and `data: { "capability", "flag" }`; see [Build Flavours](../configuration/build-flavours.md#refusals).

### Integrations for everyone

What the whole install allows, for `settings:integrations`. See [Integrations for Everyone](../configuration/install-integrations.md).

| Method | Path | Purpose |
|---|---|---|
| `GET` | `/install-integrations/kinds` | Every channel and addon of this build, and `mcp` for agents' own MCP servers: `on`, the `agents` that use it, `turned_off_by`, `turned_off_at` |
| `PUT` | `/install-integrations/kinds/{kind}` | Turn it on or off for every agent: `{ "on" }` |
| `GET` / `POST` | `/install-integrations/servers` | List / add a global MCP server: `{ "name", "description", "settings", "enabled" }` |
| `PUT` / `DELETE` | `/install-integrations/servers/{id}` | Change / delete. Secrets come back masked, and sending the mask back keeps the stored value |
| `GET` | `/install-integrations/events?before=&limit=` | Who changed what, newest first. `limit` is 1–200 (default 50); pass `next` as `before` |

A server lists in `missing_secrets` the global secrets it names that do not exist. The secrets themselves are under `/global-secrets`, for `settings:secrets`; see [Global secrets](../configuration/secrets.md#global-secrets).

Refusals are a `409` with `data.error`:

| `error` | When |
|---|---|
| `turned_off` | Adding, changing or turning on an integration whose kind is off, or connecting to a global server that is off |
| `name_in_use` | There is a global server by that name |
| `name_in_use_on_agent` | The agent has an MCP server by that name |
| `name_in_use_on_agents` | Renaming a global server to the name of a server that `count` connected agents have |
| `attached` | Deleting a global server `count` agents are connected to. Repeat with `?confirm=true` |

## Functions (custom tools)

`GET /agents/{id}/custom-tools` (and `/{tool}`, `/{tool}/versions`, `/{tool}/diff`, `/events`), `PUT /agents/{id}/custom-tools/{tool}`, `…/{tool}/enabled`, `…/{tool}/rollback`, `DELETE …/{tool}` and `PUT /agents/{id}/custom-tool-categories/{name}`. Changes need `manage_functions`; there is no create or run route. See [Functions](../configuration/custom-tools.md).

## Conversation extras

Under `/agents/{id}/channel/{channel_id}/topic/{topic_id}`: `/subagents[/{id}[/history]]` (workers and consultations), `/detached-scripts[/{id}]` (background work), `/prompts` and `/pages/{page}[/versions/{n}]` (generative UI pages, see [Generative UI](./generative-ui.md)). All are read-only.

## Providers (`settings:providers`)

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/providers` | Connected providers (saved or from env): `[{ id, name, source, has_api_key, endpoint, base_url, migrated_from, used_by, reachable, … }]` — never a secret |
| `GET` | `/providers/{id}` | One connected provider |
| `PUT` | `/providers/{id}` | Save credentials: only the fields the provider uses (`api_key`, `endpoint`, `base_url`, `access_token`, `account_id`); an omitted field keeps its value, `""` clears it |
| `DELETE` | `/providers/{id}[?confirm=true]` | Remove saved credentials; `409` listing the agents that use it unless confirmed |
| `POST` | `/providers/{id}/test` | One cheap call with the saved (or given) credentials: `{ ok, model_count? , status?, error? }` |
| `GET`/`POST` | `/providers/custom` | List / create custom providers |
| `PUT`/`DELETE` | `/providers/custom/{id}` | Edit (id is fixed) / remove |
| `POST` | `/providers/custom/{id}/fetch-models` | Merge the server's model list |
| `POST` | `/providers/custom/test` | Test an unsaved custom provider |

`{id}` is a catalogue or built-in provider id; pre-catalogue names (`gemini`, `opencode_zen`, …) are accepted.

## Catalogue (any signed-in user)

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/catalogue` | Snapshot source, date and refresh state |
| `GET` | `/catalogue/providers?q=&kind=chat\|media\|local\|custom&connected=` | Selectable providers with connection state |
| `GET` | `/catalogue/providers/{id}/models?all=false` | Models, newest first; tool-capable and current only unless `all=true` |
| `GET` | `/catalogue/providers/{id}/models/{model}` | One model, or `404 "not in catalogue"` |
| `GET` | `/catalogue/logos/{id}.svg` | Logo (no auth) |
| `POST` | `/catalogue/refresh` | Check models.dev now (`settings:providers`) |

## Skills (global)

See [Skills → HTTP API](../configuration/skills.md#http-api).

## Files

| Method | Path | Auth | Description |
|--------|------|------|-------------|
| `POST` | `/files/upload` | required | A form (`multipart/form-data`) with the file in `file` → `{ file_id, filename, url }` where `url` is `/api/v1/files/{file_id}` |
| `GET` | `/files/{file_id}` | required | Download a file you uploaded, one in a conversation you may open, or the picture of an agent you may see; any other answers 404. `Range` supported. `?size=card` or `?size=screen` for a smaller copy of an image |

```sh
curl -H "Authorization: Bearer $TOKEN" -F file=@photo.jpg http://localhost:9999/api/v1/files/upload
```

The form is stored as it arrives, so a large file does not sit in the server's memory. The older JSON body, `{ "file": "<base64>", "filename": "a.png" }`, still works but is held in memory whole.

A file over the server's [limit](../configuration/main-config.md#uploads) (25 MB unless changed) is refused with `413` and `code: "file_too_large"`. `max_upload_bytes` in [`/utils/capabilities`](#misc) is the limit in bytes, or `null` when there is none.

Use the returned `url` as `{ "local": url }` in an attachment, or reference files the agent produced (TTS, image generation).

A stored file is never run by the browser. Files and artifact content come with `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer` and a `Content-Security-Policy` that sandboxes them. Raster images, audio, video, PDF and plain text are `inline`; everything else, HTML and SVG included, is an `attachment` and downloads when its address is opened. `<img>`, `<audio>`, `<video>` and `fetch` are not affected.

### Smaller copies and caching

`?size=` on a file or on artifact content gives a smaller copy of an image: `card` is at most 480 px on its longer side, `screen` at most 2560 px. An image that already fits, or an animation at `screen`, comes as it is. A file that has no smaller copy (not an image, damaged, or too large to open) answers `415` with `code: "no_preview"`; any other size name is a `400`.

An uploaded file never changes, so it may be cached for good. Artifact content may too when the request names the current version (`?v=3`); otherwise it is checked on each use. Every answer has an `ETag`, and a request with a matching `If-None-Match` gets `304`.

## Artifacts

Permanent, agent-owned files. Owners and `agents:manage_all` holders may read, promote and delete; `agents:view_all` holders may read; a sharee needs the `artifacts:read` or `artifacts:manage` grant. The system role bypasses.

| Method | Path | Description |
|---|---|---|
| `GET` | `/agents/{id}/artifacts` | List (`q`, `kind`, `from`, `to`, `cursor`, `limit`); returns items + `next` + filtered totals + the agent's unfiltered totals |
| `GET` | `/agents/{id}/artifacts/activity` | Change log, newest first (`cursor`, `limit`) |
| `GET` | `/agents/{id}/artifacts/{artifact_id}` | Detail: artifact, origin, references, events |
| `GET` | `/agents/{id}/artifacts/{artifact_id}/content` | Current bytes; stored MIME type; `Range`, `?size=` and `?v=` supported ([above](#smaller-copies-and-caching)); `404` when the content is unavailable |
| `DELETE` | `/agents/{id}/artifacts/{artifact_id}` | Delete (manage); returns `{ removed, references }` |
| `POST` | `/agents/{id}/channel/{channel}/topic/{topic}/files/promote` | Copy a session file into an artifact (`{ filename, name? }`) |
| `DELETE` | `/agents/{id}/channel/{channel}/topic/{topic}/files` | Clear the conversation's session files (refused with `409` while a turn is active) |

Message attachments use `{ "filename", "content": { "artifact": { "agent_id", "artifact_id", "available" } } }`. `available` is filled on reads and omitted on write. A person's request attachments must be uploads: a client-supplied `artifact` is refused with `422` (`invalid_attachment` over the WebSocket).

Memory attachments are removed: a memory cites an artifact with an entity link in its body (`[[artifact:name]]`). A memory create/update request that still carries `attachments` is accepted and the field is ignored.

## Embedding models

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/embedding-models/local` | The fastembed model list with size profiles |

## Home: overview and activity

Limited to the agents the signed-in person can see. Days follow the [instance's timezone](../configuration/time.md). The old `tz` offset parameter is still accepted and ignored.

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/overview` | `{ agents: { total, live, failed }, cost_today_usd, accounting_since }`. Cost is priced from the catalogue; models without a price add nothing |
| `GET` | `/overview/activity?rank=most_active\|mine\|live\|failed` | The last 24 hours: `hours` (24 hour starts, oldest first), `rows` (at most 6) of `{ agent_id, label, turns[24], live }`, an `all` row when there are 7 or more agents, `agent_total`, and `today_by_kind` when there is exactly one agent |
The Home page no longer carries a "Since you were away" feed: the notification inbox replaces it (see below).

## Notifications

In-app notifications, stored once per event and filtered by the agents the signed-in person can see. Read state is per person; unread is the absence of a read row. Everything is retained for 30 days.

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/notifications?filter=all\|unread\|read&category=&before=&limit=` | Newest first: `items` of `{ id, at, agent_id, category, tone, text, href, read, title?, excerpt? }`, `counts: { all, unread, read }` for the whole visible retained set (independent of `filter`), and `next` (the cursor for `before`, absent on the last page). `limit` 1–50 (default 20) |
| `GET` | `/notifications/count` | `{ all, unread, read }`, the badge's poll target. Keep the last known counts on failure: never treat it as zero |
| `PUT` | `/notifications/{id}/read` | `{ "read": true }` marks read, `false` marks unread. Returns the new counts. `400` for a missing/non-boolean body, `404` when the id is missing, invisible, deleted or expired |
| `POST` | `/notifications/read-all` | Marks every visible unread notification read (including pages not loaded) and returns the counts. With `category`, only those it names |

Every route here that answers with counts, and the live stream, takes `category`: one or more names separated by commas. A name is a category, or `failed` for anything whose `tone` is `failed` whatever its category, and a row matching any of them is included (`?category=chat_reply,failed`). The rows and the counts then cover those only; without it they cover everything, and an unknown name is a `400`. The bundled WebUI asks for `chat_reply,failed`, so it shows replies in the person's own chats and failures; everything else is still stored and served to a client that asks.

Categories are `agent_start_failure`, `agent_setup_ready`, `task_run`, `dream_cycle`, `background_work`, `integration`, `chat_reply`, `trigger_result`, `trigger_notice`, `app_driver_lost`, `app_schedule_failed` and `agent_changed`; `tone` is `default`, `failed` or `success`. Every category is visible to anyone who can see its agent except `chat_reply`: a WebUI conversation's reply is addressed to the one person whose conversation it is, and nobody else can list, count or read it. `agent_changed` (someone had an agent of yours changed by another agent) is addressed to that agent's owner the same way, and stays after the agent is deleted. `text` is plain text built from stored facts; render it as text, never HTML or Markdown. Notifications come from the event itself (a completed task run, dream cycle, background job, integration write, or an agent's ready/start-failure outcome). Activity on Discord and Telegram never creates a notification, including a background job launched from there (the report still posts in the channel).

`title` is the conversation's current title (a rename shows at once, "New conversation" before one exists) or the task's title; `excerpt` is a short plain-text preview of what the source said, at most 140 characters and an ellipsis, never tool arguments, tool results or reasoning. Both are omitted when there is none, and for a conversation that belongs to another person. Render both as text.

Live setup progress is not a notification. It arrives on the stream below; `GET /utils/setup-state` still answers the same data for older clients.

### Live stream

`GET /api/v1/inbox/stream` is a WebSocket that **only pushes**: notifications, read state and setup progress for the signed-in person, so no client needs to poll. Authenticate like the chat socket (an `Authorization` header, or `?token=`). The socket stays open while quiet (the server pings every 30 s), and closes when the token expires. In the desktop app the same frames arrive through the `inbox_open` command, with no port.

Every frame is a JSON object with a `type`; ignore types you do not know.

| `type` | Meaning |
|---|---|
| `hello` | First frame on every connection: `counts`, `latest_id` (the highest notification id you may see) and `setups`. It replaces what you hold. If `latest_id` is above the highest id you have seen, fetch `GET /notifications` and treat the rows above it as new |
| `notification` | A row was created: `item` (always unread) and `counts` |
| `activity` | Only on a stream opened with `category`: a row it does not name was created. `agent_id` and `category`, nothing of the row itself. A cue to re-read a page about that agent, not a notification |
| `read` | Your read state changed on any client: `id` (absent for mark-all), `read`, `counts` |
| `setup` | One agent's setup changed (`state`, the shape of `/utils/setup-state`). At most about four a second per agent while bytes move; a `ready` or `failed` entry is yours to drop a few seconds after it arrives |
| `setup_cleared` | That agent's setup is gone (`agent_id`) |
| `resync` | What you hold may be out of date (a conversation or agent was deleted, a title arrived): reload the first page and the counts |

Each frame is checked against the person's permissions when it is delivered, so losing access to an agent stops its frames at once. A dropped stream means "unknown", never "empty": reconnect with backoff, and read `hello` again. Missed rows are not replayed; the notification list is the record, and `latest_id` tells you whether to read it.

`GET /api/v1/overview/feed` was **removed** by this change (pre-1.0, deliberate): use `/notifications`.

## Conversations

`GET /agents/{id}/conversations?q=&channel=webui|discord|telegram&cursor=&limit=` lists the conversations a person can open with an agent, newest first: their own WebUI topics (one row per topic), and the agent's Discord and Telegram conversations (one row per channel). The response is `{ items, counts: { all, webui, discord, telegram }, total, next }`. `q` matches titles and message text (not tool output).

Read-only routes under `/agents/{id}/channel/{channel_id}` (`history`, `files`, `detail`) also accept a Discord or Telegram channel slug (`discord__123`, `telegram__-9`) as `channel_id`, with any `topic_id`, to read those conversations.

## Paged lists

A list endpoint answers with the plain array it always did. Add `limit` (1–100) and it answers `{ items, total, counts }` instead, with `q`, `filter`, `sort`, `order` and `offset`. `counts` has a count for `all` and for each filter, ignoring the current `filter`.

| Route | Filters | Sorts |
|-------|---------|-------|
| `GET /agents` | `mine`, `live`, `failed` | `last_active`, `name` |
| `GET /agents/{id}/tasks` | `active`, `last_run_failed` | `next_run`, `name`, `last_run` |
| `GET /skills`, `GET /agents/{id}/skills` | `agent`, `global` | `name`, `updated` |
| `GET /auth/users` | `role:<name>` | `created`, `username` |
| `GET /auth/roles` (adds `people` to each role) | `builtin`, `custom` | `people`, `name` |
| `GET /auth/api-keys` (adds `prefix` to each key) | none | `created`, `last_used` |
| `GET /agents/{id}/integrations?family=mcp` | `down`, `disabled` | `name`, `tools` |
| `GET /agents/{id}/memory/bundles` | none | `documents`, `updated`, `links` |

An unknown `filter` is a `400`.

## Agent changes

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/agent-changes?agent=&before=&limit=` | What agents with the [Metavizier addon](../configuration/metavizier-addon.md) changed on your agents, or because you asked, newest first; everything for `agents:manage_all`. `agent` keeps one agent's. `limit` is 1–100 (default 50). Answers `{ items, next }`; pass `next` as `before` for the next page, absent on the last one. A malformed `before` is a `422` |

An item is `{ id, at, action, agent_id, agent_name, agent_exists, via_agent_id, via_agent_name, asked_by_name, target?, fields }`. `action` is `created`, `edited`, `deleted`, `integration_added`, `integration_edited` or `integration_removed`. `fields` names the settings that changed, never their values, and `target` is the integration's name. Names are as they were at the time, and items outlive the agent.

## Misc

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/ping` | `"pong"`, no auth |
| `GET` | `/utils/timezone` | The server's timezone `{ name, offset }` |
| `GET` | `/inbox/stream` | WebSocket: live notifications and setup progress (frames `hello`, `notification`, `activity`, `read`, `setup`, `setup_cleared`, `resync`) |
| `GET` | `/status` | No auth. `{ online, version, setup_required }`: what the sign-in page shows before anyone has signed in |
| `GET` | `/utils/capabilities` | No auth. `{ features, version, flavour, max_upload_bytes }`: the sorted [capability names](../configuration/build-flavours.md#what-a-client-reads) of its build, and `full`, `default` or `custom`. A client hides what needs a capability that is not listed; a server that sends no `features` has them all |

## WebSocket chat

```
ws://localhost:9999/api/v1/agents/{agent_id}/channel/{channel_id}/topic/{topic_id}/chat?token=<jwt>
```

Text frames in both directions carry JSON. Ping/pong frames keep the connection alive; the server closes it after `ws_idle_timeout_secs` (default 300) of silence.

A request may also declare tools of the client's own (`client_tools`), which the agent can call during that turn; see [Client tools](./client-tools.md).

### Client → server: request

```json
{
  "timestamp": "2026-04-18T12:00:00Z",
  "user": "alice",
  "content": { "chat": "Hello!" },
  "metadata": {},
  "attachments": [],
  "expect_audio_reply": false
}
```

`timestamp` and `user` are required, but the server sets both itself: the time is when the message arrived, and the sender is the signed-in person (for an API key, the key's owner). A different `user` is ignored.

`content` is a tagged union with exactly one key:

| Key | Payload | Meaning |
|-----|---------|---------|
| `chat` | string | Normal message; persisted to history |
| `prompt` | string | Stateless prompt: answered with **no prior history, memory, or skill recommendations** (the exchange is still recorded) |
| `silent_read` | string | Passive observation; the agent replies only with `silent_read_initiative_chance` |
| `command` | `"abort"` \| `"checkpoint"` \| `"lobotomy"` | Session control (same as the Discord/Telegram slash commands) |
| `audio_chat` | `[attachment, transcript?]` | Voice message; transcribed with the agent's STT if `transcript` is null |
| `audio_prompt` | `[attachment, transcript?]` | Voice, stateless like `prompt` |
| `client_event` | `{ text, data?, source_call_id? }` | A message the client sends on the person's behalf, e.g. a click in a page the agent drew; starts a turn like `chat`. See [Client tools](./client-tools.md#5-client--server-a-client-event) |
| `task` | string | Used internally by the scheduler |
| `reaction` | `{ user_id, emoji, action }` | Used internally |

`attachments[]` items are `{ "filename", "content": { url | base64 | bytes | local } }`; they're uploaded into session files and the agent is told to use `read_document_file` / `read_image_file`. Artifact content is refused on requests; it is produced only by the agent (`send_attachment`). Set `expect_audio_reply: true` to get an `audio_reply` (requires the TTS tool).

### Client → server: reaction

```json
{ "reaction": { "message_uid": "…", "emoji": "👍", "action": "added" } }
```

Records a reaction on a reply of the agent's. Your own messages cannot be reacted to this way. The agent reads it on its next turn; a reaction never starts one.

### Server → client: reactions

```json
{ "reactions": { "message_uid": "…", "reactions": [{ "user_id": "aria", "user_name": "Aria", "emoji": "👀", "kind": "agent" }] } }
```

The full set of reactions on one message, sent whenever it changes. Agents react to the messages you send too, often while they are still working, so `message_uid` can name either side's message. `kind` is `person` or `agent`. History entries carry the same list in `reactions`.

An agent may react and say nothing more: the turn then ends with a reply whose `content` is empty.

### Server → client: response stream

Each frame:

```json
{ "timestamp": "…", "content": { "<type>": … }, "attachments": [] }
```

| `content` key | Payload | When |
|---------------|---------|------|
| `thinking_start` | `null` | The model began a turn |
| `thinking` | string | A thought the agent wrote down with its `think` tool. The model's own reasoning is a `Reasoning` step, below |
| `tool_choice` | `{ "name", "args" }` | About to call a tool |
| `tool_response` | `{ "response" }` | Tool result |
| `message` | `{ "content", "stats" }` | **Final answer**. `stats`: `input_tokens`, `cached_input_tokens`, `cache_creation_input_tokens`, `total_*`, `duration`, `current_context_size`, `context_window` |
| `audio_reply` | `[attachment, text?, stats?]` | Final answer as audio (when `expect_audio_reply`) |
| `checkpoint` | `{ "handover" }` | A checkpoint happened (auto or manual); `handover` is the summary, `null` for lobotomy |
| `error` | `{ "kind": "completion" \| "tool_timeout" \| "prompt_timeout", "message" }` | Request failed |
| `abort` | `null` | Response was aborted |
| `empty` | `null` | No response (e.g. ignored `silent_read`) |

### Server → client: a file was added (`session_file`)

`{ "type": "session_file", "file": SessionFileRecord }` is sent to every connection on a topic when a file is added to it (an upload, or one the agent attached). The WebUI shows it under the work that made it. Clients that don't know it ignore it.

### Server → client: saved steps (`history_entry`)

As a turn runs, each step it takes is saved to history and pushed as its own frame:

```json
{ "history_entry": { "uid": "…", "vizier_session": [ … ], "timestamp": "…", "content": { "ToolCall": { "call_id": "…", "name": "execute_python", "arguments": { … } } } } }
```

The payload has the shape of one element of `GET …/topic/{topic_id}/history`. It is sent for `Reasoning`, `AssistantMessage`, `ToolCall` and `ToolResult` entries, including the results that close a call a stop cut off (their text starts `Stopped:` or `Interrupted:`). The `thinking`, `tool_choice` and `tool_response` frames above are unchanged.

`Reasoning` is what the model was thinking, where its provider lets it be read: `{ "Reasoning": { "text": "…", "provider": "…", "model": "…" } }`. It comes before the text, calls or reply of its own step, and may be absent.

To build a turn's activity without gaps or repeats, **open the socket first, then read history, and merge the two by `uid`**: every step is then in the read, in a frame, or in both. Do the same after a reconnect.

### Requests survive restarts

A request is recorded when it is accepted and removed when its turn ends. If vizier restarts (or the agent is updated) while a turn runs, the turn resumes from its last saved step: a call that was cut off is closed with a `Stopped:`/`Interrupted:` result and not run again. Its final reply carries `"resumed": true`. Requests that were queued come back in order. `abort` discards all of it. A turn that brings vizier down repeatedly without making progress is given up on with an `error` reply.

Requests to a session that is already processing one are **queued** and run in order after it finishes. `command: "abort"` (and `checkpoint`/`lobotomy`) cancels the in-flight request (you receive `abort`) **and discards the queue**.

## Collections and limits

Collections are read and written under `/api/v1/collections` and listed by the catalogue as providers with `origin: "collection"`. Replies carry `stats.route` and `stats.also_used`. Roles carry `models`, and `POST /api/v1/auth/roles/{role_id}/model-check` previews which agents would stop. Agent responses include `stopped_work` when a role limit or missing collection stops work. Errors gain the kind `model_not_allowed`.