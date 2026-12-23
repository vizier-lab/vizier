# Data model: Companion mode

Everything here lives in memory in the desktop app, apart from the last two.

## Companion session

| Field | Notes |
|---|---|
| `agent_id`, `topic_id` | the conversation in the island |
| `account_key` | the account it belongs to; a switch ends the session |
| `shared` | list of shared items; empty at the start |
| `control` | `none`, `allowed` or `refused` |
| `borrowing` | `none`, `allowed` or `refused`; separate from `control` |
| `borrowed_now` | true while a borrowed step runs; shown in the island |
| `state` | see below |
| `halted` | set by Stop; checked right before every action |

At most one exists (FR-008). Ending it drops all fields.

```text
           open                 a call starts            needs the person
  (none) ───────▶ ready ◀────────────────────▶ working ◀────────────────▶ waiting
                    │                             │                          │
                    └──────────── end, account switch, lock, quit ───────────┘──▶ (none)
```

- Hiding is not a state: it is whether the window is shown.
- Stop: `working` or `waiting` to `ready`; `control`, `borrowing` and `shared` stay (FR-025). The person taking over ends only the borrowed step.
- Choosing another agent ends the session and opens a new one (story 3, scenario 4).
- `control` goes from `none` to `allowed` or `refused` by the person only. After **Just show me**, `refused` lasts until the session ends or the person asks for the work to be done.

## Shared item

| Field | Notes |
|---|---|
| `id` | `w1`, `w2`, … or `screen`; what the agent uses. Never reused in a session |
| `kind` | `window` or `screen` |
| `title`, `app` | shown in the island and to the agent |
| `handle` | the system's own id; never sent to the agent or the window |
| `visible` | false when minimised |

`screen` excludes windows and the other way round. An item whose window is closed is removed.

## Outline and refs

An outline is a list of controls read from one shared item: `ref`, `role`, `name`, `value`, `states`, `actions`, and `password` in place of a value.

- A ref (`c12`) belongs to one read of one item, and is never reused in a session.
- An action checks, in this order: the ref is known, its item is still shared, the control still exists, and its role and name are what was read. Otherwise nothing is done, and the result is `stale_ref` or `not_shared`.
- At most 400 controls and 20,000 characters unless more is asked for, as in the browser.

## Mark

`item`, `ref`, `label` (at most 60 characters). At most 5 at a time. Removed when its control is gone, its item is no longer shared, the agent marks something else, or the session ends.

## Computer connection (engine, stored as other integrations)

Kind `computer_use`; settings `{ "click_and_type": bool, "borrow_input": bool }`, both default true. `borrow_input` has no effect without `click_and_type`. Unknown fields are refused.

## Companion settings (`desktop.json`)

`companion.shortcut`: text such as `Ctrl+Alt+Space`. Absent means the default. An invalid one is refused and the old one kept.
