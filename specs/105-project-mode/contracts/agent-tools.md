# Contract: tools in a project chat

All project tools are **client tools** declared by the desktop window (`webui/app/lib/clientTools/project.ts`, category `project`, marked `device: { label, remote: true }` for Remote Mode compatibility) and executed locally by `app/src-tauri/src/projects/tools/` behind the deterministic policy engine.

| Tool | Action | Notes |
|---|---|---|
| `project_read_file`, `project_list_files`, `project_glob`, `project_grep` | `read` | follow ignore rules; a secret file asks |
| `project_git_status`, `project_git_diff`, `project_git_log` | `read` | only with git |
| `project_write_file`, `project_edit_file` | `edit` | refuse a file changed since it was read (`stale_read`) |
| `project_run_command` | from the line | recorded as a run; returns `run_id`, `exit_code`, output. `intent` says what it is for, for the person who is asked; it is not checked, and not part of what makes two calls the same |
| `project_read_run` | none | what an earlier run printed: how an `@` mention of a run is read |
| `project_read_skill` | none | a project skill's text, or a built-in one's (`specify`, `clarify`, `plan`, `tasks`, `implement`, `verify`); `specify` comes with `next_number`, for the new spec's folder |
| `project_attach_evidence` | none | [spec-format.md](spec-format.md) |
| `project_raise_question` | none | marks a requirement as needing the person; the question itself is `ask_question` |
| `project_propose_spec` | none | offered once per session; tells the agent to ask with `ask_question` |

All `project_*` tools are lent in Remote Mode only when the desktop window is hosting the conversation and the requester matches `VizierRequest.borrower`; revoking Remote Mode cancels in-flight calls immediately.

## Refusals

Data, never a failed call: `{ "status": "...", "message": "..." }`.

`needs_approval` (nobody answered in time, or nobody can; carries `approval_id`), `denied` (by the person or a rule; names which), `cancelled`, `outside_project`, `stale_read`, `text_not_found`, `text_repeated`, `not_found`, `folder_missing`, `invalid`, `failed`.

A call waits four minutes for an answer. After that the question stays, and a later yes starts a turn in which the agent makes the same call once more.

After `denied`, the agent is told not to try the same thing another way.

## What the agent is told

Delivered via `client_context` on each project turn (same pattern as Apps): the folder name, active branch, active permission preset, active instruction files (`AGENTS.md`, else `CLAUDE.md`), discovered project skills, and paths attached with `@` or quoted.
