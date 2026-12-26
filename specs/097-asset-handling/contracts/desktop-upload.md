# Contract: Desktop Upload in Parts

Between `webui/app/api/transport/tauri.ts` and the shell. `Transport.upload(path, form, { onProgress, signal })` keeps its signature, so agent import gains progress too.

| Command | Input | Answer |
|---|---|---|
| `upload_begin` | path, text fields, file field name, file name, type, size | upload id |
| `upload_part` | upload id in a header, up to 4 MB of raw bytes | returns once the engine took the part |
| `upload_finish` | upload id | `{ status, body }`, as `api` answers |
| `upload_cancel` | upload id | nothing |

- Parts are sent in order, one at a time. `onProgress` is called after each.
- The shell streams the parts as one multipart request through `Backend::upload`: into the route table for the local engine, over HTTP for a server account.
- If the engine answers early (a refusal), the next `upload_part` fails and `upload_finish` returns that answer.
- Cancelling, closing the window or switching account ends the stream with an error, so nothing is stored.
- An upload with no part for 60 seconds is dropped.
- Calls from an agent's browser window are refused, like the asset scheme.
