# Contract: tools in a project chat

One per-turn source, `ProjectSource`, in the existing `coding` category. Offered only when `ToolContext.project` is set. Paths are relative to the session's folder (its worktree, or the project).

| Tool | Action | Notes |
|---|---|---|
| `read_file`, `list_files`, `glob`, `grep` | `read` | follow ignore rules; a secret file asks |
| `git_status`, `git_diff`, `git_log` | `read` | only with git |
| `write_file`, `edit_file` | `edit` | refuse a file changed since it was read (`stale_read`) |
| `run_command` | from the line | recorded as a run; returns `run_id`, `exit_code`, output |
| `project_attach_evidence` | none | [spec-format.md](spec-format.md) |
| `project_raise_question` | none | marks a requirement as needing the person; the question itself is `ask_question` |
| `project_propose_spec` | none | ends the turn; offered once per session |

The nine names that return leave `RETIRED_TOOL_NAMES`. `workspace_shell`, `propose_plan` and `lsp_*` stay retired, and their hint names no missing tool.

## Refusals

Data, never a failed call: `{ "status": "...", "message": "..." }`.

`needs_approval` (nobody answered in time, or nobody can; carries `approval_id`), `denied` (by the person or a rule; names which), `outside_project`, `stale_read`, `not_found`, `folder_missing`.

After `denied`, the agent is told not to try the same thing another way.

## Other tools in a project chat

Engine tools come from an allow list held by a test: memory, skills (reading), questions, scratchpad, subagents, detached scripts, session files, artifacts, history, time, think, web reading, custom tools. Not offered: `shell_exec`, `execute_skill_resource`. MCP and client tools count as `external`.

## Without a person

In a subagent, a detached script, a scheduled run or a woken turn, an ask is answered at once with `needs_approval` and no card.

## What the agent is told

Fixed for a session, in the system prompt: the folder, the instruction files' text (`AGENTS.md`, else `CLAUDE.md`, from the project root, with the old size cap), the project's skills, and how to propose a spec. For each message, in the context block: branch, preset, and paths attached with `@` or quoted.
