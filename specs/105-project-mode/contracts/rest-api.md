# Contract: REST and socket

Under `/api/v1/agents/{agent_id}/projects`. Authorization is in `service/projects.rs`: using a project needs access to chat with the agent and to be its owner; opening one also needs the desktop app's own person. A project one may not see answers 404. Each operation gets its gRPC handler; the API minor version rises.

| Method | Path | |
|---|---|---|
| GET, POST | `/` | list; open `{folder, name?}` |
| PATCH, DELETE | `/{id}` | rename; remove (files stay) |
| GET, POST | `/{id}/sessions` | list; start |
| GET | `/{id}/state` | branch, changed files with counts, preset, settings problem, instruction files |
| GET | `/{id}/tree?path=` | one folder |
| GET, PUT | `/{id}/file?path=` | text, hash, changed lines; save with `expected_sha256` |
| GET | `/{id}/diff?path=` | against `HEAD` |
| GET | `/{id}/suggest?q=` | for `@` |
| GET, POST | `/{id}/branches` | list; create or switch |
| POST, DELETE | `/{id}/worktrees[/{name}]` | |
| GET | `/{id}/settings` | in force, waiting changes in words |
| POST | `/{id}/settings/accept` | `{sha256}`; 409 when the file has changed since |
| GET | `/{id}/approvals?state=pending` | |
| POST | `/{id}/approvals/{approval}` | `{answer: "once" \| "always" \| "deny"}` |
| GET, POST | `/{id}/runs` | list; the person runs `{command}` |
| POST | `/{id}/runs/{run}/stop` | |
| GET | `/{id}/specs`, `/{id}/spec?path=` | parsed, with status and reasons |
| POST | `/{id}/spec/confirm` | `{path, requirement}`, by a person only |

`{id}` operations on files, git and runs take `?session=` and use that session's worktree.

**Saving** answers 409 `changed_on_disk` when the hash differs. Saving a settings file by this route also accepts it. A binary file, or one over 2 MB, is described and not sent.

**Switching a branch** answers 409 while a turn runs in that folder, and when git refuses because of uncommitted changes. Nothing is stashed or discarded.

## Socket frames

On the session's topic socket, in `TopicFrame`:

| Frame | |
|---|---|
| `project_approval` | made or answered |
| `project_run` | started, output so far (at most 4 a second), ended |
| `project_changed` | `{branch?, files, settings?}`: read again what is on screen |

`project_watch {open: [paths]}` from the client says it is looking; it lapses after 30 seconds without a repeat.

## Requests

`metadata.replying_to` gains `{path, lines?, quote}` beside today's `{quote}` and `{file}`, and `{page, quote}` for the browser. `metadata.mentions` holds `[{path}]` or `[{run, command}]`: a folder's path ends in `/`, and `command` is what the run ran, so the message still says it once the run is gone.
