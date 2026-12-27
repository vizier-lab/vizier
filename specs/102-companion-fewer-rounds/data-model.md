# Data Model: Companion Mode, Fewer Rounds

Everything but the last entry lives in the app's memory and ends with the session.

## Step

| Field | Rule |
|---|---|
| `do` | an action or a synonym of one |
| `on` or `ref` | the control: a name, or a ref. One is needed, except for `keys` and `type` |
| `kind`, `in` | narrow a name; not used with `ref` |
| `text` | required for `set_text` and `type` |
| `keys` | required for `keys`: 1 to 30 combinations |
| `effect` | required: `none`, `sends` or `deletes` |
| `harmless` | why Enter, Delete or a line break sends and deletes nothing |

A list has 1 to 30 steps for one shared item. All of it is checked before the first step runs.

**A step's course**: waiting → found → checked and asked → done, or stopped. After a stop, every later step is *not run*.

## Known control (extended)

| New field | Meaning |
|---|---|
| `only_one` | no other control of the window had its kind and name when it was read |

## Change

| Field | Meaning |
|---|---|
| kind | added, removed or changed |
| line | the control as `computer_look` writes it, with its ref unless removed |
| was | the earlier value or state, for a changed one |

Passwords appear without a value, as in a reading.

## Running call

The id the server gave the call, and whether it was cancelled. Removed when the call returns. A cancel for an unknown id does nothing.

## Cut-off list

What a cancelled list had done: the steps done, the one it was on, and those not run. At most one, kept in the session until the next computer call hands it over. Dropped with the session or when it moves to another conversation.

## Lent tool names (engine, stored)

Key `agent.{id}.lent_tools`: a JSON list of the names a client has lent this agent. Grows only, at most 500, deleted with the agent.
