# Contract: files in the delegation tools

All fields are optional. Calls and results without files are unchanged.

## Sending

```json
spawn_subagents    { "tasks": [ { "task": "…", "files": ["sales.xlsx"] } ] }
consult_agent      { "consultations": [ { "agent": "beta", "request": "…", "files": ["sales.xlsx"] } ] }
reply_subagent     { "id": "s_…", "text": "…", "files": ["v2.xlsx"] }
reply_consultation { "id": "c_…", "text": "…", "files": ["v2.xlsx"] }
ask_main_agent       { "question": "…", "files": ["draft.png"] }
ask_consulting_agent { "question": "…", "files": ["draft.png"] }
```

`files` holds names as `list_session_files` gives them, at most 10 per message. Text is still
required.

### Refusals

Nothing starts and nothing changes state.

| Status | When |
|---|---|
| `unknown_file` | One or more names are not in this conversation. The result has `files` with those names. |
| `invalid_input` | More than 10 files in one message |

Existing refusals come first: a consultation the person may not have says `unknown_agent`, and a
helper that is not waiting says `not_asking` or `not_waiting`. The two ask tools raise an error
instead of returning a status, as they do today, so the helper's turn goes on.

## What the receiver of a request reads

The usual frontmatter and text, then the existing block:

```text
# Attached Files
- sales.xlsx (application/vnd.openxmlformats-officedocument.spreadsheetml.sheet)
The following files were added to your session files.
```

## Returning

A helper attaches files with `send_session_file` or `send_attachment` before its final answer. In a
helper's conversation an eleventh file is an error saying the limit.

`wait_*`, `get_*` and `list_*` give, per helper:

```json
{
  "state": "answered",
  "result": "…",
  "files": [ { "filename": "chart (2).png", "mime_type": "image/png", "size": 48211 } ],
  "files_missing": [ { "filename": "raw.csv", "reason": "it is no longer available" } ]
}
```

`filename` is the name in the caller's conversation, ready for `read_image_file`,
`send_session_file` or `promote_artifact`.

A `[Subagent update]` or `[Consultation update]` adds, after the result or question:

```text
files added to this conversation: chart (2).png (image/png)
files that could not be handed over: raw.csv (it is no longer available)
```

Each line appears only when it has something to list.

## Descriptions must say

- `spawn_subagents`, `consult_agent`: the helper sees only the files named; what it attaches arrives
  in this conversation.
- `consult_agent`, `reply_consultation`: people who may read the consulted agent's consultations can
  see the files sent.
- `WORKER.md` and the consultation section: attach files with `send_session_file`; naming one in the
  text does not send it.

## API

`SubagentSnapshot` gains the optional `files` and `files_missing` in the existing subagent reads and
the `subagent` session frame. No operation is added.
