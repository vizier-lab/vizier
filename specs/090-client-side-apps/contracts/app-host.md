# Contract: the window and the app's host

## Routes (IPC `api`, answered locally)
`/apps` and below, as in `webui/app/api/endpoints/apps.ts`, minus `drivers` readiness, `schedules` and `functions/{name}/call`. Unknown or another account's app: `404`. `/apps/from-page` takes the same body and fetches the page from the active backend.

## Commands
| Command | Does |
|---|---|
| `app_tool_declarations(app_id, topic_id)` | tools, categories and client context notes for this request |
| `app_tool_call(app_id, topic_id, tool, args, call_id)` | run one call; a result may carry pictures to upload, as `browser_call` |

## Events
`apps://changed` with the app id and what changed (version, data, badge, driver, staged).

## Frames
`vizier-app://…/{ticket}/…` served by the host; tickets signed with a key of this install. The kit's `fn` ability is gone; `db`, `chat`, `conversation`, `tools`, files and state stay.

## Page-sent message
`client_event { text, data: { app: { id, name, version } } }` on the app's conversation, only within 10 s of a press, 20 a minute.

## Engine (generic)
- `MAX_TOOLS` 128; API 1.1.
- `vizier-http`: `ui_frame::document` and the kit reader public.
- `vizier-core`: the element reference texts public.
