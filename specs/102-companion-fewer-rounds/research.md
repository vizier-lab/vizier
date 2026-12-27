# Research: Companion Mode, Fewer Rounds

Read from the code on master at `c467d1f9`. Nothing here has been run yet.

## R1. A list of steps is a new tool

**Decision**: add `computer_do`. Keep `computer_act` and `computer_input`.
**Rationale**: `act` and `input` differ in inputs and consent, and `input` also covers places in a picture, dragging and scrolling, which have no name. A list covers what forms need: controls, text and keys.
**Alternatives**: a list on `act` (cannot send keys); replacing both tools (saved functions call them, and pictures still need `input`).

## R2. A failed list is an error, not a result

**Decision**: when a step stops the list, the call fails with a message that says which steps were done, which one stopped it and why, and which did not run.
**Rationale**: scripts and functions raise on a failed call. As an ordinary result, a function would carry on with its next call after a list that stopped halfway.
**Alternatives**: `{ok: false, …}` as a result (easy to overlook, and functions would go on blindly).

## R3. Finding a control by name

**Decision**: compare whole names, ignoring case, extra spaces and a trailing `…`, `...`, `:` or `*`. Narrow by `kind` and `in` (the name of a dialog, group or window part around it), then to controls that offer the action, then to those on screen. Exactly one left: use it. Otherwise fail with up to 10 candidates and their refs, or up to 5 similar names.
**Rationale**: "exactly one" is the only rule that never guesses. The narrowing removes the text inside a button and controls scrolled away, which are the usual false doubles.
**Alternatives**: part of a name or similarity (presses "Save as" for "Save").

## R4. Waiting for a control

**Decision**: look for up to 3 s, every 150 ms, while the control is missing or disabled. Two matches fail at once.
**Rationale**: a dialog opened by the step before needs a moment; reading takes about 0.06 s.

## R5. What changed

**Decision**: read the window just before the action, then again until two readings agree, for at most 1 s (300 ms when nothing has changed). Compare them as sequences of lines, by what they say and not by id. Report added, removed and changed controls; added and changed ones get refs. Cut at 60 lines or 4,000 characters.
**Rationale**: macOS gives a control a new id at every reading, so ids cannot be compared. Comparing with a reading made just before means the agent need not have looked, and other changes aren't blamed on the step. Today `act` waits a fixed 150 ms and answers yes or no.
**Alternatives**: always return the whole window (up to 20,000 characters a step); a diff crate (a few lines do it).

If a shared screen's front window becomes another one, the new window is named and outlined within the same limits, instead of being compared.

## R6. Borrowing without a second attempt

**Decision**: when a control doesn't offer the action and borrowing is allowed (consent given, level permits, system able), do it by borrowing: a click for `press`, `select` and `toggle`; for `set_text` on a text field, focus it, check that it has the keyboard, select all and type. Not for cells, `expand`, `collapse` or `scroll_to`. Only for "does not offer this", never after another failure.
**Rationale**: "not offered" means nothing was done, so nothing is done twice. Selecting all in a sheet would select the sheet.
A typed line break is still asked about, as `rules::before_typing` says.

**Also**: `computer_input` refuses a control until `act` failed on it. Instead, a left click is done in the background when the control offers it, and typing is still sent to `set_text` when the control offers that. Any other step has no background form and goes ahead. The mouse is still borrowed only for what can't be done without it.

## R7. Refs that no longer hold

**Decision**: when a ref's control is gone, use the one control of the same window, kind and name, if there was exactly one when the ref was read and there is exactly one now.
**Rationale**: programs redraw controls, which caused 5 of the measured failures. Asking for uniqueness both times keeps a "Delete" of one row from becoming the "Delete" of another.

## R8. A cancelled call stops the app

**Finding**: the server already sends `client_tool_cancelled` and the page already aborts the call's signal. `computer.ts` ignores the signal, so the app carries on. When the socket closes, the page aborts nothing.
**Decision**: `companion_call` takes the call's id and `companion_cancel` marks it. The mark is checked wherever Stop is checked, and an open question of that call is withdrawn. A closed socket cancels the conversation's calls that cannot be deferred.
**Rationale**: halting the session, as Stop does, would also block the agent's next step after "Send now".

**What the agent learns**: the answer of a cancelled call is thrown away, so the agent only reads that it was interrupted. The session therefore keeps what a cut-off list had done, and the next computer call of the conversation, whether it succeeds or fails, hands it over once as `cut_off`. A new list that is cut off replaces it; moving to another conversation or ending the session drops it.
**Alternatives**: letting the list go on in the background after "Send now" and leaving it to the agent to cancel. It would keep clicking for the seconds the agent needs to read and think, its questions would appear out of place, and it would share the window with the agent's new steps. A message sent without "Send now" already waits for the list to finish.

## R9. Time

**Finding**: a client call lasts at most 600 s and a question waits up to 9 min 50 s. The agent's own `tools.timeout` is 30 minutes unless it was changed, and bounds the whole script.
**Decision**: a list has 9 min 50 s in all. A question in it waits for what is left, then the list ends with `waiting` and says what was done.
**Consequence for the spec**: a wait inside a function lasts as long as one outside it, within the agent's step limit. It isn't unlimited.

## R10. Lent tools the engine remembers

**Finding**: confirmed in code. `ToolNames::of_router` leaves client tools out, so the published list the Functions page checks against never has them, and a dream or reflection has no client. A chat turn does include them (`router_names`), which is why saving works there.
**Decision**: when a turn resolves client tools, add their names to a per-agent set in `StateStorage` (`agent.{id}.lent_tools`), written only when a name is new, at most 500, removed with the agent. Calls to these names count as known. They do not take part in the check for a taken name.
**Rationale**: `StateStorage` exists on both databases. The published view expires after an hour, too short for a dream. Two turns adding names at once may lose one, which the next turn puts back.
**Alternatives**: a table (a migration for a set of names); reading past calls (gone when a conversation is deleted).

A call where the tool isn't available fails today as an undefined name. `RouterBridge` will say that it is available only in some conversations.

After an upgrade the set is empty until the agent's next conversation with client tools.

## R11. Unknown

- Why `look` failed 6 times and was refused 4 times. `not_allowed` is a missing system permission or level. Known causes of `failed` include two windows of a program that can't be told apart. To be answered in the baseline step, from error codes only.
- Whether a model picks the list by itself.
