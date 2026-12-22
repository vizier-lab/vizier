# Contract: server HTTP changes

The server edition changes in two small ways, plus a CI check. Everything else the app needs is already served to the browser WebUI.

## 1. `GET /api/v1/utils/capabilities` gains `api_version`

Public, as today. Response `data`:

```json
{
  "api_version": { "major": 1, "minor": 0 },
  "version": "0.34.0",
  "features": ["addon/docker", "channel/discord", "…"],
  "flavour": "default",
  "apps": false
}
```

- `api_version`: `vizier_http::API_VERSION`, two integers.
  - `major` equals the `N` of `/api/vN`. It changes only with an overhaul of the API, the WebUI and the app together.
  - `minor` rises in the same change that adds a route, a response field, an optional request field, a socket frame type or a frame field.
  - Within a major nothing is removed, renamed or retyped, and no request field becomes required.
- The app accepts `major == REQUIRED_API.major && minor >= REQUIRED_API.minor`. Anything else, or a response without `api_version`, is refused with `incompatible_server` (contracts/ipc-accounts.md).
- `crates/vizier-http/api.lock.json` pins the OpenAPI description and the socket frame schemas for the current version; a test fails on any difference the version doesn't account for (research R3).
- The OpenAPI doc comment says what the number promises. `webui/app/api/schema.d.ts` is regenerated.

## 2. The Web browser addon kind is listed by every host

`GET /api/v1/integrations/kinds` includes:

```json
{ "id": "web_browser", "family": "addon", "name": "Web browser",
  "description": "Browse web pages on your computer while you chat in the desktop app", "fields": [] }
```

It contributes no tools in the engine. Settings are `{}` or null; anything else is `422`. Adding it to an agent works on any host. Its tools exist only on chat turns from a desktop app window that declares them (unchanged client-tool rules).

## What the app relies on, unchanged

| Route | Use |
|---|---|
| `POST /api/v1/auth/login` | sign in; `{ token }` |
| `GET /api/v1/auth/users/me` | `user_id`, `username`, `role_name` after sign-in and on every connect |
| every other `/api/v1/*` | forwarded as is, with `Authorization: Bearer <token>` |
| `GET /api/v1/agents/{agent_id}/channel/{channel}/topic/{topic}/chat` (WebSocket) | topics, bearer header on the upgrade |
| `GET /api/v1/inbox/stream` (WebSocket) | the inbox |
| `GET /api/v1/ui-frames/{ticket}/…` | app and reply frames (signed ticket, no token) |
| `GET /api/v1/agents`, `GET /api/v1/agents/{id}/integrations?family=addon` | the browser profile sweep |
