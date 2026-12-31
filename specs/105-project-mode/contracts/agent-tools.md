# Contract: tools in a project chat

All project tools are **client tools** declared by the desktop window (`webui/app/lib/clientTools/project.ts`, category `project`, marked `device: { label, remote: true }` for Remote Mode compatibility) and executed locally by `app/src-tauri/src/projects/tools/` behind the deterministic policy engine.

| Tool | Action | Notes |
|---|---|---|
| `project_read_file`, `project_list_files`, `project_glob`, `project_grep` | `read` | follow ignore rules; a secret file asks |
| `project_git_status`, `project_git_diff`, `project_git_log` | `read` | only with git |
| `project_write_file`, `project_edit_file` | `edit` | refuse a file changed since it was read (`stale_read`) |
| `project_run_command` | from the line | recorded as a run; returns `run_id`, `exit_code`, output |
| `project_attach_evidence` | none | [spec-format.md](spec-format.md) |
| `project_raise_question` | none | marks a requirement as needing the person; the question itself is `ask_question` |
| `project_propose_spec` | none | ends the turn; offered once per session |

All `project_*` tools are lent in Remote Mode only when the desktop window is hosting the conversation and the requester matches `VizierRequest.borrower`; revoking Remote Mode cancels in-flight calls immediately.

## Refusals

Data, never a failed call: `{ "status": "...", "message": "..." }`.

`needs_approval` (nobody answered in time, or nobody can; carries `approval_id`), `denied` (by the person or a rule; names which), `outside_project`, `stale_read`, `not_found`, `folder_missing`, `host_offline`.

After `denied`, the agent is told not to try the same thing another way.

## What the agent is told

Delivered via `client_context` on each project turn (same pattern as Apps): the folder name, active branch, active permission preset, active instruction files (`AGENTS.md`, else `CLAUDE.md`), discovered project skills, and paths attached with `@` or quoted.
