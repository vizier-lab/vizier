# Contract: send_now and abort

Frames and routes are unchanged.

## `send_now`

`{"send_now": {"request_timestamp": "<client name>"}}`

| The agent is | Effect |
|---|---|
| running a script that can move | it moves; a `detached_script` frame with `running` follows |
| running a script that needs its turn | it is cut off, as in spec 094 |
| waiting for the model | that call is dropped and made again with the message, as in spec 094 |

In every case the message is read next, in the same turn.

## What the agent reads

In place of the script's report, before the person's message:

```json
{
  "detached": true,
  "id": "d_k3x9a1b2",
  "state": "running",
  "timeout_secs": 600,
  "note": "The person sent a message to be read now, so this script was moved to the background and is still running: do not run it again. Its result arrives later as a `[Background work finished]` message. If their message makes it unnecessary, stop it with `cancel_detached_script`."
}
```

The first four fields are what `detached: true` answers. `note` is new and only on a moved script.

When it is cut off, the agent reads a text starting with `Interrupted:`. If recording the move failed, that text gives the reason.

## `abort`

| Running in the conversation | Effect |
|---|---|
| the turn and its step | stopped, as today; never moved |
| scripts `send_now` moved | cancelled, with what they launched; nothing delivered; a `detached_script` frame with `cancelled` follows |
| scripts the agent detached itself, workers | keep running, as today |

It applies whether or not a turn is running.
