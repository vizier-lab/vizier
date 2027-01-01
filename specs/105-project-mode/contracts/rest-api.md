# Contract: REST and socket

Requests of the desktop window under `/projects`, answered on this computer by `app/src-tauri/src/projects/routes.rs` and never sent to a server. They keep the API's envelope; a refusal has its `code`. Changes arrive as the event `projects://changed`: `{type: "changed" | "run" | "approval", projectId, topicId?, paths?, run?}`.

| Method | Path | |
|---|---|---|
| GET, POST | `/?agent=` | list; open `{agent_id, folder, name?}` |
| PATCH, DELETE | `/{id}` | rename; remove (files stay) |
| GET, POST | `/{id}/sessions` | list; start `{topic_id, branch?}` |
| DELETE | `/{id}/sessions/{topic}` | the conversation was deleted |
| GET | `/{id}/state` | branch, changed files with counts, preset, settings problem, instruction files |
| GET | `/{id}/tree?path=` | one folder |
| GET, PUT | `/{id}/file?path=` | text, hash, changed lines; save with `expected_sha256` |
| GET | `/{id}/diff?path=` | against `HEAD` |
| GET | `/{id}/suggest?q=` | for `@` |
| GET, POST | `/{id}/branches` | list; create or switch `{name, create, worktree}`; `worktree` gives the session a folder of its own |
| POST | `/{id}/settings/accept` | `{sha256}`; 409 when the file has changed since |
| GET | `/{id}/approvals` | the ones waiting |
| POST | `/{id}/approvals/{approval}` | `{answer: "once" \| "always" \| "deny"}`; `resume` when no call waited any more |
| GET, POST | `/{id}/runs` | list; the person runs `{command}` |
| POST | `/{id}/runs/{run}/stop` | |
| GET | `/{id}/specs`, `/{id}/spec?path=` | parsed, with status and reasons |
| POST | `/{id}/spec/confirm` | `{path, requirement}`, by a person only; `requirement` may be a scenario, `FR-001.2` |
| POST | `/{id}/spec/agree` | `{path}`, by a person only; 409 `not_settled` while something is open |
| POST | `/{id}/spec/mockup` | `{path, target, sha256, note?}`: approve the mockup as seen, or ask for changes with `note`; 409 `changed_on_disk` |
| POST | `/{id}/spec/decision` | `{path, decision, sha256, note?}`: the same for a decision of the plan; `path` is the spec's |
| POST | `/{id}/frame` | `{ticket}`: an HTML file is then at `http://vizier-project.localhost/{ticket}/{path}` |
| POST | `/{id}/reveal` | `{path}`: shows it in the system's file manager |
| POST | `/{id}/open-outside` | `{path}`: opens an HTML file in the person's own browser; `invalid` for any other |
| GET | `/{id}/page-address?path=` | `{url}`: the same file as a page of the conversation's browser |
| GET | `/{id}/skills` | |
| POST | `/{id}/watch` | `{open}`: someone looks at the folder, with these files open |

`{id}` operations on files, git and runs take `?session=` and use that session's worktree.

**Saving** answers 409 `changed_on_disk` when the hash differs. Saving a settings file by this route also accepts it. A binary file, or one over 2 MB, is described and not sent.

**Switching a branch** answers 409 while a call works in that folder (the window also refuses during a turn), and when git refuses because of uncommitted changes. Nothing is stashed or discarded.

## Requests

`metadata.replying_to` gains `{path, lines?, quote}` beside today's `{quote}` and `{file}`, and `{page, quote}` for the browser. `metadata.mentions` holds `[{path}]` or `[{run, command}]`: a folder's path ends in `/`, and `command` is what the run ran, so the message still says it once the run is gone.
