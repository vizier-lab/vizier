# Contract: window ↔ shell, and driver tools

## `/apps` requests (answered by the shell, never the server)

| Request | Change |
|---|---|
| `POST /apps` | `name` may be empty ("Untitled app") |
| `PATCH /apps/{id}` | adds `picture`: base64 PNG, or `""` to drop it. A `name`, `icon` or `picture` sent here is the person's |
| `POST /apps/from-page` | adds `picture` |
| `GET /apps`, `GET /apps/{id}` | add `picture` (`data:` URL or null) |
| `GET /apps/{id}/versions` | each adds `summary` |
| `GET /apps/{id}/export/summary` | `{ filename, rows, files, bytes_without_data, bytes_with_data }`; 422 for a draft |
| `POST /apps/{id}/duplicate` | `{ name, data }` → the new app's detail; 422 for a draft |
| `GET /apps/{id}/export?data=0\|1` | through `save_file` only: writes the app file to the chosen place |

## Commands

| Command | Does |
|---|---|
| `app_file_begin { size } → id` | opens a temporary file |
| `app_file_part` (raw bytes, `x-upload-id`) | appends |
| `app_file_inspect { id } → preview` | checks 1–5 of the app file |
| `app_file_add { id, driver } → app detail` | checks 6–7 and adds; all or nothing |
| `app_file_discard { id }` | removes the temporary file |
| `save_file` | now answers `{ status: "saved", folder }` or `{ status: "cancelled" }`, or the server's refusal as today; takes a `ticket` |
| `save_cancel { ticket }` | stops that save and removes what was half written |

## Driver tools (category `app`)

| Tool | Change |
|---|---|
| `app_details` | adds `asked_by_person: bool`. A name or icon the person set is kept without it, and the result lists what was kept. On a draft, name and icon apply at once |
| `app_save` | adds `summary`: one line saying what changed for the person. A save without it succeeds |
| `app_test_read` | also returns the sidebar's description |
| `app_test_act` | adds the action `sidebar`, with the event to send |

Client notes of an unnamed draft add: "The app has no name yet: suggest a name and icon with app_details."
