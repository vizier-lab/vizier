---
name: tasks
description: Break a plan into tasks
---
Break the plan into `tasks.md`, beside the spec. If there is no plan, say so and stop.

The reply that brought you these instructions has `spec.decisions`: the plan's key decisions, and whether the person approved each. If one is `waiting` or `asked`, name it, say that it is approved in the plan, and stop.

```markdown
# Tasks: <Title>

## Setup

- [ ] T001 [AD1] <Find out whether the decision holds>
- [ ] T002 <What several stories need, in `path/to/file`>

## US1 - <The story's title>

Done when FR-001 and FR-002 are proven.

- [ ] T003 [FR-001] <What to do, in `path/to/file`>
- [ ] T004 [P] [FR-002] <…>

## Finish

- [ ] T009 Run every check in the plan
```

- One group for each story, in the spec's order, so the work can stop after any of them and be worth having.
- In the order they can be done, each small enough to finish and check on its own. A failing test comes before what makes it pass.
- A key decision whose check has not passed yet comes first of all, tagged with its id: the rest may change with it.
- The id in brackets is the requirement or decision a task serves; leave it out when it serves none. `[P]` marks tasks that touch different files and can be done side by side.
- Every requirement has at least one task. A task that changes what people see names the approved mockup it follows.

While building, tick a task when it is done. A ticked box proves nothing: after the check of a scenario or a decision passes, attach the run with `project_attach_evidence`.

When a decision's check fails, or you find that its `Wrong if` came true, stop the work that rests on it. Tell the person what you saw and what you would do instead, and change the plan only once they answer.
