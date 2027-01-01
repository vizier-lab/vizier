# Contract: specs the workspace can read

A spec is product documentation: what people get and how anyone can tell. How it is built and proven is written beside it.

| File, in `specs/<number>-<short-name>/` | Written by | Holds |
|---|---|---|
| `spec.md` | `/specify`, `/clarify` | stories, requirements, scenarios, success criteria, open questions |
| `mockups/*.html` | `/specify` | what a story will look like |
| `research.md` | `/plan`, when something had to be found out | one entry for each question: what is true, and the source |
| `contracts/*.md` | `/plan`, when other code relies on something new | one file for each interface |
| `plan.md` | `/plan` | design, key decisions, files that change, checks, risks, project rules |
| `tasks.md` | `/tasks`, `/implement`, `/verify` | tasks by story |

The number has three digits (`002-survive-dropped-clients`) and is one more than the highest in the project, its worktrees included. The app works it out; `/specify` is told it. A spec without a number still works, and keeps its name.

`specs/<name>.md` is a spec on its own. The Project tab shows the one the conversation works on: the one chosen last, otherwise the one named as its branch, otherwise the newest. A list finds another by its number or its words.

## `spec.md`

```markdown
# Dark mode

Status: Draft

People who work at night find the app too bright.

## US1 - Keep my theme (P1)

Someone picks a theme once and never thinks about it again.

Mockup: [Theme picker](mockups/us1-theme-picker.html)

- **FR-001**: The app MUST open in the theme the person last chose.
  1. GIVEN a person chose dark, WHEN they open the app again, THEN it opens dark
  2. GIVEN a person never chose a theme, WHEN they open the app, THEN it matches their computer

## Success criteria

- **SC-001**: Switching feels instant: under a tenth of a second.

## Open questions

- **Q1** [FR-001]: Should the theme follow a person to their other devices?
```

- A requirement is a list item that begins with a bold id: `FR-<n>`, `SC-<n>` or `R<n>`, once per file. A repeated id is shown as a problem and is never Proven.
- Its numbered list holds its **scenarios**. `FR-001.2` is the second one. Each is proven on its own, and a requirement holds once all of them do. One without scenarios is proven as a whole.
- `Mockup:` holds one or more links: a path from the spec's folder, or a web address.
- `Status: Agreed` or `Draft` in the head. Any other `##` section is kept as it is.
- **Also read**: Spec Kit files, and a spec that writes `- Check:` and `- Files:` under a requirement or scenario. Those are shown with their checks.

## What must be settled before agreeing

Every open question; every requirement (not success criterion) with neither a scenario nor a check, where the spec uses stories or scenarios at all; every mockup that is not approved. `POST …/spec/agree` is refused with `not_settled` while there is one, and otherwise writes `Status: Agreed`.

## Mockups

An approval is recorded by the app, for the file as the person saw it: the page with the style sheets, scripts and pictures in the same folder. A change to any of them cancels it. A link is approved by its address, so a change behind it is not noticed. No tool can approve one.

## `plan.md`

A few words, then `## Design` (how it works today, how it will, a Mermaid diagram), and what the spec rests on:

```markdown
## Key decisions

### AD1 - Drop a slow client and let it catch up

- Serves: FR-001, FR-003
- Options:
  - **Drop it, then replay** (chosen)
    - Good: One slow client can't hold up a turn.
    - Bad: Events need numbers, and we keep a buffer.
  - Wait for everyone
    - Good: Nothing is ever missed.
    - Bad: This is the stall we're fixing.
- Why: FR-001 can't hold while a turn waits for any client.
- Costs us: Up to 500 events in memory for each conversation.
- To undo: Hard. Every client will rely on the numbers.
- Wrong if: Replaying 500 events takes more than a second.
```

- A decision is a key one when a requirement fails if it is wrong, or when it is hard to change later. A plan without any says `None.` and why. `## Smaller choices` holds the rest, in a line each.
- **The person approves each one**, in the window and by no tool, for the words as they were read. Another word in it takes the approval back. Choosing another option, or asking for a change, tells the agent and approves nothing.
- Its check is in the same table as the others, and proves it as a run proves a scenario. Without files of its own in `What changes`, it rests on those of the requirements it serves.
- **Its check fails**: the decision is said not to have held, and the conversation needs the person. Files that only changed say to look again.
- `/tasks` stops while one is not approved. `project_read_skill` tells it, with `spec: {path, agreed, decisions: [{id, state, asked}]}`.

`## What it must stand up to` is a table of `Concern`, `Answer` and `Rests on`. Two more tables are read:

```markdown
## What changes

| File | Change | Serves |
|---|---|---|
| `src/theme.ts` | New. Reads and saves the theme. | FR-001, FR-002 |

## Checks

| Proves | Check |
|---|---|
| FR-001.1 | `npm test -- theme-persist` |
| FR-001.2 | Person: look at both themes |
| AD1 | `npm run bench -- theme` |
```

- A check that is only one code span is a command. Anything else is words, which a person confirms.
- A check for `FR-001` is for each scenario of it that has none of its own.
- The files that serve a requirement are the ones its proof rests on. Without any, freshness is judged on every tracked file outside `specs/`.

## `tasks.md`

`- [ ] T001 [P] [FR-001] text`, under a `##` for each story. The box, `[P]` (can be done beside others) and the requirement, or decision (`[AD1]`), are read. A ticked box proves nothing.

## What is said to be missing

On the plan: a scenario or requirement without a check. Where it has checks: that no key decisions are named, nor that there are none; a decision with one option, without a `Wrong if`, or with no check for it; a requirement no file and no decision serves. On the tasks: a requirement without a task, a task for a requirement the spec does not have.

## Statuses

| Status | What is said |
|---|---|
| Proven, by a run | command, when, exit code, commit, and that its files are unchanged since |
| Proven, confirmed | when |
| Not true now | the failing run, or which files changed since it last held |
| Needs you | the question, or that only a person can say |
| Building, Agreed, Draft | that the check has not run yet |

A requirement with scenarios takes the worst of theirs, and says how many are proven. Changing the words of a scenario, or its check, is another thing to prove.

## Attaching evidence

`project_attach_evidence { spec, requirement, run_id }` is refused with a `status` when:

| Status | When |
|---|---|
| `has_scenarios` | it names a requirement whose scenarios are proven one at a time |
| `unknown_run` | not a run of this project |
| `not_finished`, `failed` | no exit code, or not 0 |
| `other_command` | the run's command is not the check |
| `other_folder` | it ran in another worktree |
| `stale` | the words, the check or the files changed between the run and now |
| `no_check` | there is no command to check it |

Comparing commands ignores repeated spaces only. A run with `|| true` added is another command.

## How files are shown

| File | First | Then |
|---|---|---|
| A spec and the documents beside it | Structured | Markdown, Diff |
| Any other Markdown | Rendered | Markdown, Diff |
| Any HTML | Rendered | HTML, Diff |
| The rest | File | Diff |

HTML is rendered in a frame of its own (`vizier-project`): an opaque origin, no network, and only files of the project that are not credentials, settings or git's own.
