---
name: verify
description: Compare what was built with the spec
---
Compare the code with the spec this conversation works on. If there is none, say so.

1. Read the spec, its mockups, the plan with its checks, the contracts and the tasks.
2. For each scenario, find the code that makes it true and read it. Run its check, and attach the run with `project_attach_evidence` when it passes. Don't change a check to make it pass.
3. Do the same for each key decision of the plan: run its check, and look for signs that its `Wrong if` came true. Say where the code went another way than the plan decided.
4. Look at what the checks can't tell: a check that passes without testing its scenario, an edge case nothing handles, a contract that is not kept, a mockup that was not followed, something built that the spec leaves out of scope.
5. Add a task to `tasks.md` for each thing that is missing or wrong, under its story, with the requirement it serves. Untick a task that turns out not to be done.
6. Tell the person, worst first: what does not hold, what only they can confirm, and what was built and not asked for. Say it plainly when everything holds.

Do not fix anything in the same turn unless the person asked for that.
