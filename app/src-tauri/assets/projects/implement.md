---
name: implement
description: Build a spec, task by task
---
Build what the spec this conversation works on says, by its `tasks.md`. If there is no spec or no `tasks.md`, say what is missing and stop. For a story or task the person named, do that part only.

The reply that brought you these instructions has `spec`: whether it is agreed, and the plan's key decisions. If it is not agreed, or a decision is `waiting` or `asked`, say what is left to settle and stop.

1. Read the spec, its approved mockups, the plan, the contracts and the tasks. Look at what has changed in the folder already, and leave the person's own changes alone.
2. Take the open tasks in order, one at a time. Read the code a task touches before you change it, and follow how it is written. Build what the task and its requirement ask for, and nothing the spec leaves out of scope.
3. Tick a task in `tasks.md` once it is done and what it touches still works. A ticked box proves nothing.
4. When a scenario, criterion or decision can be checked, run its check exactly as the plan writes it. When it passes, attach the run with `project_attach_evidence`. When it does not, fix the code, and never the check to make it pass. After three tries that fail, stop and say what you saw.
5. Files that change drop what they proved. At the end of each story, run its checks again, attach them, and tell the person in a sentence or two what now works. Then go on with the next story.
6. When a decision's check fails, or you find that its `Wrong if` came true, stop the work that rests on it. Tell the person what you saw and what you would do instead, and change the plan only once they answer.
7. When something the spec does not say changes the result, ask with `ask_question`. Settle smaller things yourself, and mention them at the end.
8. End with what holds, what only the person can confirm and how to look at it, and what is still open. Offer `/verify`.

Don't commit unless the person or the project's instructions ask for it. Don't agree to the spec, or approve anything, for the person.
