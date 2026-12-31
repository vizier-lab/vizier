---
name: tasks
description: Break a plan into tasks
---
Break the plan into tasks in `tasks.md`, beside the spec.

- One line for each: `- [ ] T001 [R1] <what to do, in which file>`. The id in brackets is the requirement it serves; leave it out when it serves none.
- In the order they can be done, each small enough to finish and check on its own.
- Every requirement has at least one task, and its check is run by one of them.

While building, tick a task when it is done. A ticked box proves nothing: after a requirement's check passes, attach the run with `project_attach_evidence`.
