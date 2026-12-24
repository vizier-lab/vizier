# Research

## How to cut off a step without ending the turn

- **Decision**: cooperative. `prompt_with` races the awaited future against "an urgent message is waiting" and drops the future.
- **Rationale**: abort kills the whole task; dropping one future leaves the loop, history and journal intact.
- **Alternatives**: abort and restart the turn (loses the in-memory round, spends resume attempts); let the step finish in the background like a detached script (needs a new lifecycle, and "stop" would not stop).

## What dropping each kind of step does

| Step | Effect |
|---|---|
| Model call | Request dropped, nothing was shown (replies are not streamed). The provider may still bill it, and it is not recorded in usage. |
| Python script | `CancelOnDrop` cancels the bridged call; the interpreter stops at its next host call. A pure CPU loop keeps a blocking thread busy until the Monty limit, but the turn moves on. |
| Local shell | `kill_on_drop` reaches only the direct child. **Needs a drop guard that kills the process group.** |
| Docker shell | The command may keep running in the container. Accepted for this feature. |
| MCP and client tools | The wait is dropped; the other side may finish. Accepted. |
| Detached scripts, subagent workers | Separate tasks: unaffected. |
| Checkpoint (summarizing history) | Not interruptible: the message is read after it. |

- **Chosen over moving to the background**: the person's "stop" really stops, and the change stays small. Moving a step to the background by hand is a separate spec.

## Remaining calls of the same round

- **Decision**: each gets the interrupted notice without running (a biased `select!` never polls them).
- **Rationale**: every tool call needs a result, and running them would delay the message.

## Making the step recognisable

- **Decision**: a notice starting `Interrupted:`; `webui/app/lib/trail.ts` already treats that prefix as a stopped step.

## Final-answer round

- **Decision**: do not interrupt the wrap-up round (tool budget used up); the message runs as its own turn.

## To verify while implementing

- That a `/queue` message and a plain one both carry the client name `send_now` uses.
- That a dropped client tool call leaves nothing waiting in the open tab.
