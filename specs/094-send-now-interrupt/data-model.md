# Data model

Nothing is stored. In memory and in the page only.

## Waiting message (`steer::Queued`)

| Field | Meaning |
|---|---|
| `mode` | `Steer` or `Queue` (existing) |
| `urgent` | new: the person pressed Send now |

`queued (Queue)` → press → `Steer + urgent` → read into the turn
`waiting (Steer)` → press → `Steer + urgent` → read into the turn
If the turn ends first, it runs as its own turn. A restart forgets `urgent`.

The session queue also holds a `Notify`, signalled when an item becomes urgent. The flag is the truth; the signal only wakes the turn.

## `StopReason`

New variant `Interrupted`: "Interrupted: the person sent a message to be read now, so this call was cut off. It may not have run, or only partly. If it is a long process, run it again detached."

## Page (`QueuedMessage`)

| Field | Meaning |
|---|---|
| `sending` | new: pressed, not yet read; shows "Sending…" |
| `nowFailed` | existing |
