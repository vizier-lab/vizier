# Contract: specs the workspace can read

## Finding them

`specs/<name>/spec.md`, with `plan.md` and `tasks.md` beside it when they exist, and `specs/<name>.md`. The Spec tab shows the one the session works on: the one it created or opened last, otherwise none, with a list to choose from.

## Requirements

A list item that begins with a bold id. Two forms are read:

```markdown
- **R1**: A turn finishes even when a client stops reading.
  - Check: `cargo test -p vizier-core evicts_stalled_subscriber`
  - Files: `crates/vizier-core/src/agents/stream.rs`

- **FR-003**: The composer MUST stay visible across all tabs.
```

- The id is `R<n>` or `FR-<n>`, once per file. A repeated id is shown as a problem and is never Proven.
- `Check:` holding only one code span is a command. Anything else is words, which a person confirms.
- Without `Check:`, the row says "No check written" and the requirement cannot be Proven by a run.
- Without `Files:`, freshness is judged on every tracked file, so any change makes it stale.

`Status: Agreed` or `Status: Draft` in the head of the file says whether the requirements are agreed. Spec Kit files are read as they are.

## Tasks

`- [ ] T001 [R1] text`. The box and the requirement id are read. A ticked box shows as done and proves nothing.

## The Structured view

For each requirement: id, text, status, **How we will know** (the check), and **Why <status>**:

| Status | What is said |
|---|---|
| Proven, by a run | command, when, exit code, commit, and "files unchanged since" |
| Proven, confirmed | who and when |
| Not true now | the failing run, or which files changed since it last held |
| Needs you | the question, with a way to answer it |
| Building, Agreed, Draft | that the check has not run yet |

A file the reader finds no requirements in opens in Markdown, with the toggle off and a line saying why.

## Attaching evidence

`project_attach_evidence { spec, requirement, run_id }` is refused with a `status` when:

| Status | When |
|---|---|
| `unknown_run` | not a run of this project |
| `not_finished`, `failed` | no exit code, or not 0 |
| `other_command` | the run's command is not the check |
| `other_folder` | it ran in another worktree |
| `stale` | the files changed between the run and now |
| `no_check` | the requirement has no command to check it |

Comparing commands ignores repeated spaces only. A run with `|| true` added is another command.
