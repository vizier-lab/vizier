# Contract: send_now

The frame is unchanged: `{"send_now": {"request_timestamp": "<client name>"}}`, refused with `send_now_failed`.

Changed behaviour:

- Applies to a message waiting plain as well as one queued.
- The running step is cut off; the message is read next, in the same turn.
- Ignored, as before, when the message was already read, is spoken or is a skill or command.
- A second press does nothing.

## UI

| State | Where a sent message has its time |
|---|---|
| Waiting, can join | Send now |
| Pressed | Sending… |
| Cannot join | nothing |
| Failed | Send now, with the failure line under the bubble |
