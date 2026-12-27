# Research

## Which steps can move

- **Decision**: only `execute_python`.
- **Rationale**: it is the only long-running tool the model calls directly. Shell, MCP and every other tool run inside a script, so moving the script moves them.
- **Alternatives**: a general "background job" for any tool; nothing would use it.

## How to move a run without restarting it

- **Decision**: the tool owns its run as a boxed future and gives that future to `DetachedScripts::launch`.
- **Rationale**: a future can go on in another task from where it was, so nothing runs twice. The interpreter thread and the shell process never notice.
- **Alternatives**: start again detached (repeats side effects); launch every script detached from the start and wait on it (writes a row and publishes frames for each short script).

## Who decides

- **Decision**: the loop asks, the tool offers, and nested calls can hold.
- **Rationale**: the loop stays free of tool names (constitution II). One lock removes the race between "the script asks a question" and "the script moves".

## What cannot follow the script

| Call | While it runs | After it succeeded |
|---|---|---|
| Client tool | script is cut off | may move |
| `ask_sensitive_input` | cut off, ask closed | may move |
| Turn-ending (`ask_question`, `ui_render`) | cut off | cut off, questions withdrawn |

- **Decision**: "needs the turn" means a detached script would not be offered it. It is read from the tools' own availability rules, not from a list of names.
- **After the move**: refused with "… is not available any more: this script was moved to the background".

## Time limit

- **Decision**: the larger of 600 s and the agent's tool timeout, from the script's start. A nested call in flight at the move gets the same limit.
- **Rationale**: a script moved shortly before the tool timeout would otherwise die moments later.
- **Known limit**: the sandbox's own CPU limit was set at the start and stays at the tool timeout. Waiting on tools does not count towards it.

## Permissions

- **Decision**: later calls use the detached context: nobody to ask, no acting person, one background level deeper.
- **Rationale**: the same rule every detached script has; it only removes rights (FR-010).

## How Stop tells moved scripts apart

- **Decision**: a mark in memory, on the live script entry.
- **Rationale**: a running script exists only in the process that runs its agent, which is also where Stop is handled. A restart interrupts every running script, so there is nothing to remember across one.
- **Alternatives**: a column on `detached_script`: a migration on both databases for a value nobody reads later.

## Stop at the moment of the move

- **Problem**: stopping a task is not immediate. A turn already handing its script over can register it just after Stop looked.
- **Decision**: cancel again when the aborted turn's task has ended. Cancelling twice is harmless, since only a running script can be cancelled.
- **Accepted**: a new turn that starts and moves a script of its own before the old task ends would lose it. That needs a model call and a press within the few milliseconds a task takes to end.

## Result ready when Stop is pressed

- **Decision**: a moved script that has already ended is still delivered. FR-011 covers running ones.

## What a stopped script says

- **Decision**: "Cancelled" in place of "Cancelled by the agent".
- **Alternatives**: name who cancelled it: `cancelled_by` is stored but not in the API, so that is an API and proto change for one word.

## From the prototype

- Moving, delivery once, the refusal after the move and the cut-off of a waiting ask passed end to end.
- `send_now_cuts_off_a_script_that_asked_questions` failed. The likely cause is its question: it sends `kind`, and the field is `type`. To confirm when the test is brought over.
- The test shell starts in the home folder, not the test's folder. The earlier "nothing survived" check looked in the wrong place and could not fail. Tests must use absolute paths.
