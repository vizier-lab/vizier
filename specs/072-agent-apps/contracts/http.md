# Contract: HTTP routes

All routes are under `/api/v1` and behind `require_auth`. They are mounted **only** when the runtime runs with `RuntimeOptions.apps = true` (research D1), and they are served the same way through the network router (desktop web access) and the embedded dispatcher (the desktop window).

Errors use the existing envelope (`vizier-http/src/error.rs`). An app the caller does not own is **`404 not_found`**, the same as an app that does not exist (FR-002).

## Capabilities

`GET /utils/capabilities` → `200 {"apps": bool}`. This route is always mounted. The WebUI shows app surfaces only when `apps` is `true`.

## Apps

| Method & path | Body | Response | Notes |
|---|---|---|---|
| `GET /apps` | | `[AppSummary]` | The caller's apps |
| `POST /apps` | `{"name", "icon"?, "driver": agent_id?}` | `201 AppDetail` | Creates a **draft** with the person's name for it (1 to 60 characters). `driver` defaults to the caller's most recently used agent the caller may chat with |
| `POST /apps/from-page` | `{"agent_id", "channel_id", "topic_id", "page_id", "version", "name", "icon"?}` | `201 AppDetail` | Add to rail: copies that ui_page version as v1, with the page's agent as driver. The caller must own the conversation |
| `GET /apps/{id}` | | `AppDetail` | |
| `PATCH /apps/{id}` | `{"name"?, "icon"?, "description"?, "locked"?: bool}` | `AppDetail` | Rename etc. by the owner. `locked: true` on a draft is `422 draft_cannot_lock`. Locking publishes `AppEvent::LockChanged` so open tabs and the driver's next turn see it; a name, icon or description change publishes `AppEvent::DetailsChanged`. `"icon": ""` takes the icon away |
| `DELETE /apps/{id}` | | `200` | Publishes `AppEvent::Removed`; the name is kept and notification links into its conversations are rewritten (see Notifications) |
| `GET /apps/{id}/removed` | | `{"name"}` | What a removed app of the caller's was called, for its conversations. `404` for a live app, another person's, or an unknown id |
| `GET /apps/{id}/versions` | `?before&limit` | `[VersionSummary]` | |
| `POST /apps/{id}/current` | `{"version": n}` | `AppDetail` | Rollback / forward. Data untouched (FR-017) |
| `GET /apps/{id}/frame-ticket` | `?version` | `{"path", "expires_at"}` | `path` is `/ui-frames/{ticket}`, as for a page in a reply |
| `GET /apps/{id}/drivers` | | `[DriverOption]` | Every agent the caller may chat with, each with its `Report` (research D8) |
| `PUT /apps/{id}/driver` | `{"agent_id": string\|null}` | `AppDetail` | Opens a new conversation with the new driver |
| `GET /apps/{id}/schedules` | | `[ScheduleSummary]` | With last runs and open episodes |

```jsonc
// AppSummary (rail tiles, lists)
{"id":"ap_…","name":"Habits","icon":"square-check","draft":false,
 "driver":{"agent_id":"archivist","name":"Archivist"} /* or null */,
 "badge":3,"locked":false,"status":"ready" /* ready | no_driver | missing */,
 "created_at":1764400000000,"updated_at":1764400000000}

// AppDetail = AppSummary + 
{"description":"…","current_version":4,"latest_version":4,"locked_at":null,
 "database_bytes":40960,
 "former_driver":{"name":"Scout","deleted":true} /* only with no driver, when it had one */,
 "conversations":{"channel_id":"app__ap_…","last_topic":"…"},  // list/open through the existing topic routes with this channel id
 "abilities":["state","send","files","worker","db","fn","chat","tools"],
 "manifest":{ /* contracts/manifest.md, current version */ },
 "report":{"ready":false,
   "gaps":[{"requirement":"secret:CAL_TOKEN","reason":"not set","fix":{"kind":"secrets","agent_id":"quill"},
            "functions":["sync"] /* off until it is met */}],
   "met":["tool:app_query"] /* what the agent does have, by the same keys */}}

// DriverOption
{"agent_id":"quill","name":"Quill","current":false,"report":{ /* as above */ }}
```

## Page abilities (called by the host for the frame)

| Method & path | Body | Response | Rules |
|---|---|---|---|
| `POST /apps/{id}/db/query` | `{"sql", "params": [..], "mode": "read"\|"write"}` | `{"columns", "rows", "changes"?}` | DDL refused. Max 2 s and 5,000 rows. A write publishes `app_data_changed` |
| `GET /apps/{id}/db/tables` | | `[{"name", "rows"}]` | Owner view (FR-018b) |
| `GET /apps/{id}/db/download` | | `application/vnd.sqlite3` | A consistent snapshot (`VACUUM INTO` a temp file) |
| `POST /apps/{id}/functions/{name}/call` | `{"input": {..}}` | `{"status":"ok","output"}` \| `{"status": "not_callable"\|"unavailable"\|"no_driver"\|"rate_limited"\|"error", "reason"}` | Runs in the driver's host through `AgentsClient::app_function`. 30 a minute |
| `POST /apps/{id}/chat` | `{"text", "files": [file ids], "topic"?, "gesture_at_ms"}` | `202 {"topic"}` | Gesture window (10 s) and 20 a minute: `422 no_gesture`, `429`; `409 no_driver`. Becomes a `Chat` with `app_origin` (research D12) |
| `GET /apps/{id}/files` | `?topic` | `[AppFileEntry]` | App files + the uploads of that conversation (FR-021) |
| `POST /apps/{id}/files` | JSON `{"name", "content": base64, "to"?: "app"\|"conversation", "topic"?}` | `AppFileEntry` | `conversation` adds a session file to that conversation. `422 too_large`\|`empty` |
| `POST /apps/{id}/files/{fid}/keep` | `?topic` | `AppFileEntry` | Copies an upload of the conversation into the app |
| `POST /apps/{id}/files/{fid}/share` | `?topic` | `AppFileEntry` | Copies an app file into the conversation; the entry is the new upload |
| `GET /apps/{id}/files/{fid}` | | `{"name", "media_type", "content": base64}` | An app file. Base64 in the envelope, so the page host needs no second path on desktop |

`AppFileEntry` is `{"id", "name", "media_type", "size", "scope": "app"|"conversation"}`. A person deletes an app file by asking the driver (`app_files`); there is no delete route.

## Socket frames (topic socket of an `app__…` channel)

These are server-to-client and added to the existing set:

- `app_data_changed {"app_id", "tables":[..]}` relays `AppEvent::DataChanged`.
- `app_version_saved {"app_id", "version"}` makes the open app reload its frame.
- `app_driver_changed {"app_id", "driver"}`
- `app_badge {"app_id", "badge"}`
- `app_lock {"app_id", "locked"}`
- `app_changed {"app_id"}` relays `AppEvent::DetailsChanged`: the tab reads the app again.
- `app_removed {"app_id"}` relays `AppEvent::Removed`: the app's page says it is gone.

The inbox stream carries the same events to the owner for rail tiles, as one frame: `{"type": "app", "event": AppEvent}`.

**Page tools on an app channel** (FR-033): of the client tools a tab declares on a request, only those named in the running version's manifest are kept, in category `app`, with the manifest's own definitions in place of the tab's, and only for the current driver. Everything else the tab declares is dropped. A message the page sends (`POST /apps/{id}/chat`) is offered the manifest's tools too, answered by the latest tab open on that conversation; with no tab open it is offered none.

## Notifications

No new route. A reply in an app conversation is an ordinary `chat_reply` row: `href` `/apps/{app_id}/{topic}`, title `<app name> · <conversation title>` (filled on read), audience the owner. `GET /notifications/chats` lists app conversations like any other, and `POST /notifications/chats/read` with that href marks them read when opened.

Once the app is removed, its conversations are ordinary conversations of their agents: rows (old and new) link to `/{agent_id}/chat/{topic}?channel=app__{app_id}`, rows linking to the app itself are deleted, the title reads `<app name> (removed) · …`, and `GET /agents/{id}/conversations` lists them with `place: "App: <name> (removed)"` and `removed: true`. The WebUI opens such a link in the agent's ordinary chat on that channel, naming the app through `GET /apps/{id}/removed`.
