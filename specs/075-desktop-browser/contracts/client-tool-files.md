# Contract: Files on a client tool result

An addition to the client tools protocol (`docs/src/api-integration/client-tools.md`, §4). It is optional and additive: a client that never sends `files` sees no change (FR-037).

## Sending

1. Upload each file as a person's attachment is uploaded:

   ```http
   POST /api/v1/files/upload
   { "file": "<base64>", "filename": "page-3.png" }
   → 201 { "data": { "file_id": "…", "filename": "page-3.png", "url": "…" } }
   ```

   In the desktop app, the same request goes through the IPC `api` command.

2. Answer the call, naming the uploads:

   ```json
   { "client_tool_result": {
       "call_id": "6f1c0d6e-…",
       "ok": { "page": { "url": "https://fares.example/search", "title": "3 flights" } },
       "files": [ { "file_id": "9b2e…", "see": true } ]
   } }
   ```

| Field | Required | Meaning |
|---|---|---|
| `files` | no | At most 10 entries. Only with `ok`; ignored with `error`. |
| `files[].file_id` | yes | An upload from step 1. |
| `files[].see` | no, default `false` | Show the file to the agent in its next step, as an uploaded image is shown. Only image types are shown; other types are kept as files only. |

## What happens

- Each file becomes a conversation file sent by the agent, named after the upload. A name already taken by another file is numbered (`page-3 (2).png`).
- The agent's result gains `session_files_added: ["page-3.png", …]` with the names used, as for any tool that returns files.
- Files marked `see` reach the agent after the round, in the message that carries the round's loaded images, the same as `read_image_file`.
- The files appear in the conversation's file strip, under the trail of the turn that made them.

## Refusals

A refused result changes nothing. The call stays pending, and the client may answer again before its timeout, as with `result_too_large`.

| `code` | When |
|---|---|
| `invalid_file` | `files` is not an array of objects, has more than 10 entries, or an entry has no `file_id` |
| `invalid_file` | a `file_id` is not an existing upload, refers to an artifact, or is already a file of this conversation |

```json
{ "client_error": { "code": "invalid_file", "call_id": "6f1c0d6e-…", "message": "file 9b2e… is not an upload" } }
```

## Not changed

- The 1 MB limit on `ok` still applies, and the file bytes don't count toward it.
- `client_tool_outcome` broadcasts `ok` as before. Other tabs see the files through the conversation's file list.
- Deferred calls (`deferrable`) may also name files; they become conversation files, but their result is still not reported to the agent.
