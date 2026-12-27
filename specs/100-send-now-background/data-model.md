# Data model

Nothing new is stored.

## Handoff (in memory, one per tool call)

| State | Meaning |
|---|---|
| In turn: `offered`, `holds` | the tool can hand its run over; nested calls that need the turn |
| Moving | the loop asked; not yet recorded |
| Moved: script id, deadline | it is a background script |

```text
in turn --request (offered, no holds)--> moving --recorded--> moved
in turn --request (otherwise)----------> refused: the call is dropped
```

- A hold is released when its call ends, except after a turn-ending call that succeeded: that one stays.
- No hold can be taken once moving.
- Only a turn a person can steer has a handoff. Elsewhere the default can never move.

## Detached script (existing row)

| Field | For a moved script |
|---|---|
| `created_at` | when the script started in the turn |
| `timeout_secs` | the larger of 600 and the tool timeout |
| `cancelled_by` | `person:<user>` when Stop cancelled it |
| others | as for any detached script |

States are unchanged: `running` to `succeeded`, `failed`, `timed_out`, `interrupted` or `cancelled`.

## Live script (in memory, one per running script)

| Field | Meaning |
|---|---|
| `session` | new: the conversation Stop is for |
| `moved` | new: "Send now" moved it, so Stop cancels it |
