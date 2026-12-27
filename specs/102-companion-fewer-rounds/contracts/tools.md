# Contract: the computer tools

## `computer_do` (new)

Offered whenever `computer_act` is. Call limit 600 s.

```json
{
  "item": "w1",
  "why": "Shown to the person if the mouse and keyboard are needed",
  "steps": [
    { "do": "set_text", "on": "Quantity", "text": "3", "effect": "none" },
    { "do": "press", "on": "Options", "effect": "none" },
    { "do": "press", "on": "Save", "kind": "button", "in": "Options", "effect": "none" },
    { "do": "keys", "keys": ["Tab", "Tab", "Enter"], "effect": "none", "harmless": "moves to the next field" }
  ]
}
```

- `item` may be left out when one thing is shared.
- `do`: `press`, `set_text`, `toggle`, `select`, `expand`, `collapse`, `scroll_to`, `type`, `keys`.
- `effect` may be left out for `set_text` only. `name`, `control` and `target` are read as `on`. A press on a control that offers no press but toggle, select or expand does that, and is asked about as a press.
- `type` and `keys` need the mouse and keyboard; the usual consent is asked when the step is reached. `on` or `ref` gives that control the keyboard first.

**All steps done**

```json
{
  "steps": [{ "step": 1, "did": "set_text \"Quantity\"" }, { "step": 2, "did": "press \"Options\"", "borrowed": true }],
  "changes": "~ c41 edit \"Quantity\" = \"3\" (was \"1\")\n+ c42 text \"Saved\""
}
```

`now` in a step is the state it left a switch or choice in, or the text that is there when it is not the one asked for.

`changes` covers the whole list, from before the first step to after the last.

**Stopped**: the call fails.

```text
not_found: step 3 (press "Savee"): no control has that name. Similar: "Save" (c57 button).
Done: 1 set_text "Quantity"; 2 press "Options". Not run: 4.
Changes so far:
+ c55 window "Options"
```

| Code | When |
|---|---|
| `unsupported` | the list is malformed; no step ran |
| `not_found`, `ambiguous`, `disabled` | the control, after waiting up to 3 s (two matches: at once) |
| `cannot_act` | not offered in the background, and borrowing isn't allowed or can't do it |
| `declined`, `no_control`, `no_borrowing` | the person said no |
| `waiting` | the person did not answer in the time left |
| `interrupted` | the person took the mouse back |
| `cancelled` | the call was cancelled |
| `password`, `not_shared`, `not_allowed`, `stopped`, `ended` | as today |

A key combination that leaves the window refuses the whole list with `not_allowed` before any step runs.

## After a list was cut off

The next computer call of the conversation, whichever tool it is, carries once:

```json
{ "cut_off": "Your last list was cancelled. Done: 1 set_text \"Name\"; 2 set_text \"Email\". Not run: 3 press \"Next\"; 4 press \"Save\"." }
```

A step that was under way is listed as "may have been done". If that next call fails, the same sentence is added to its error.

## Changed tools

**`computer_act`**: keeps `changed` and `now`, and adds `changes` and, when it was done with the mouse, `borrowed: true`. A window still changing after 1 s adds `"settled": false`.

**`computer_input`**: adds `changes`. `keys` takes a list; one string still works. A left click on a control that offers `press` is done in the background and says `"borrowed": false`.

**Synonyms**, in all three: `click`, `activate`, `tap`, `open` → `press`; `choose`, `pick` → `select`; `fill`, `write`, `enter_text` → `set_text`; `check`, `uncheck`, `switch` → `toggle`. In `computer_input`, `click` is a real click as before. An unknown action is refused with the list of names.

`uncheck` on something already off would switch it on, so `check` and `uncheck` do nothing when the control already has that state.

**Category description**: do several steps in one `computer_do`; name controls; read `changes` instead of looking again.

## App commands

| Command | Input | Result |
|---|---|---|
| `companion_call` | adds `call_id` | as today |
| `companion_cancel` | `call_id` | returns once nothing more of that call can happen. Only from the island |
