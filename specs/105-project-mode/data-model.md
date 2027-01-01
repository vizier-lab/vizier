# Data Model: Project Mode

Writes made for a running turn are fenced on `agent:{id}` and get a row in `fence_tests.rs`. Times are `Timestamp`, stored as the neighbouring tables do.

## Used again

**`project`**: `id`, `agent_id`, `name`, `folder` (canonical), `owner_id`, `created_at`, `removed_at`. One live row per agent and folder. `shell_enabled` and `lsp_enabled` stay in the table and are not read.

**`project_worktree`**: `id`, `project_id`, `agent_id`, `owner_id`, `owner_name`, `topic`, `name`, `branch`, `base_ref`, `path`, `created_at`. One worktree per session. Its folder is `<project>/.vizier/worktrees/<name>`; rows from before keep their path.

SQLite creates both with `IF NOT EXISTS`, since installs made after the removal lack them. `project_chat` (the old mode) is not read.

**A session** is a topic on `VizierChannelId::Project(user, project_id)`, with the history, title and unread state every topic has.

## New tables

**`project_trust`**: which settings the person accepted

| Field | |
|---|---|
| `project_id`, `file` | key; `file` is `shared` or `local` |
| `sha256` | of the accepted content |
| `content` | the accepted text, to work out what a change widens |
| `accepted_by`, `accepted_at` | |

**`project_approval`**: one request to the person

| Field | |
|---|---|
| `id`, `project_id`, `session` | |
| `action` | JSON, see below |
| `reason` | which rule asked, in words |
| `state` | `pending` → `allowed` / `denied` / `cancelled`; `allowed` → `used` |
| `created_at`, `answered_at` | |

An `allowed` row is good for one identical action in the same session. Deleting the session cancels its pending rows.

**`project_review`**: what the reviewer decided under `auto`

| Field | |
|---|---|
| `id`, `project_id`, `session`, `call_id`, `call_key` | |
| `kind`, `target`, `reason` | |
| `outcome` | `allowed` or `refused`; `refused` → `overruled` once, by **Allow once** |
| `asked_in` | the person's words it rested on |
| `run_id` | the command that ran on it |

**Allow once** also writes an `allowed` `project_approval` row for the same call, as a late yes does. A review that left the action to the person is not kept: the question is. The newest 500 of a session are kept, and go with it.

**`project_run`**: one command

| Field | |
|---|---|
| `id`, `project_id`, `session` | |
| `by` | `agent` or `person` |
| `command`, `cwd` | |
| `state` | `running` → `done` / `interrupted` |
| `exit_code`, `stdout`, `stderr`, `truncated`, `duration_ms` | |
| `head` | the commit it ran on, if any |
| `started_at` | |

The last 200 runs of a session are kept, and any run that is evidence. Output passes the turn's secret redactor before it is stored, and is encrypted where history is.

**`project_evidence`**: why a requirement holds

| Field | |
|---|---|
| `id`, `project_id`, `spec` | `spec` is the path of the file, from the project folder |
| `requirement` | `R1`, `FR-003` |
| `kind` | `run`, `confirmed`, `question` |
| `run_id` or `by` | |
| `check_sha256` | of the check's text when it was attached |
| `files` | JSON: path → SHA-256 at that time |
| `created_at` | |

## Values that are not stored

**Settings in force** = built-in preset, then the shared file, then the local file, cut down by trust and the ceiling. Worked out when a turn starts and again when a file's hash changes.

**Action**: `{ kind, target, detail }`. Kinds: `read`, `edit`, `test`, `shell`, `commit`, `external`, `destructive`, `outside`, `secret`, `settings`.

**Decision**: `allow`, `review { reason, needs_request }`, `ask { reason }` or `deny { reason }`.

**Requirement status**: see research R8. Order when several fit: `Needs you`, `Not true now`, `Proven`, `Building`, `Agreed`, `Draft`.

**Activity** (the strip): `working { step }` or `finished { summary }`. What waits for the person is not an activity: approvals, pending question sets and a settings change form a queue, in that order, shown in the strip's place. Made in the WebUI from the session's frames. A dismissal hides that state only; the next change shows it again.

## Kept by the client

Open review tabs, their mode, the active tab and the panel, per session, in local storage. Drafts and quote chips go through `stores/chatDrafts.ts`.
