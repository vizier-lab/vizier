# Feature Specification: Companion Mode, Fewer Rounds

**Feature Branch**: `102-companion-fewer-rounds`

**Created**: 2026-12-27

**Status**: Draft

**Input**: User description: "Make Companion mode faster with fewer rounds: several steps in one call that name controls directly, what changed returned after each action, fewer failed calls, and functions that use Companion no longer treated as broken. Everything keeps the existing consent, per-step question and Stop checks." A model-free fast path for typed and spoken commands was drafted and then left out to keep this feature simple.

**Builds on**: [091-companion-mode](../091-companion-mode/spec.md) and [100-send-now-background](../100-send-now-background/spec.md) (what "Send now" does to a running step).

## Where the time goes today

Measured from the local app's records (metadata only). The sample is small: 7 Companion turns, nearly all on one fast model. It is the baseline the success criteria compare against.

| Measure | Value |
|---|---|
| Total turn time | 485 s |
| Waiting on the model | 323 s (67%), about 2.4 s a round |
| In tools, including waits for the person's approval | 126 s (26%) |
| Model rounds / screen calls | 135 / 156 |
| Longest turn | 51 rounds |
| Typical time to read a window | 0.06 s |
| Failed calls | 33 of 156 (21%) |
| Failed background actions | 10 of 21 (48%) |
| Keyboard calls among borrowed-input calls | 37 of 47, one key combination each |

Reading and acting on the desktop is fast. The time goes into too many rounds: look, think, one action, look again.

Causes seen among the failures: guessed action names ("click", "activate", "choose"), borrowing refused because a background action had not been tried first (5), a control that cannot be acted on in the background (3), references to controls that no longer held (5), reading failures (6) and refusals (4) whose causes were not looked into.

The tasks that feel slow are filling in forms and spreadsheets and other multi-step work.

## User Scenarios & Testing *(mandatory)*

Each story can be built and tested on its own, in priority order.

### User Story 1 - Several steps in one go (Priority: P1)

A person asks the agent to fill in a form or a few cells and save. The agent sends the whole list of steps at once, naming each control the way a person would ("press Save", "set Quantity to 3", "press Tab, Tab, Enter"), instead of one step per round.

**Why this priority**: Multi-step work is what feels slow, and most of the time is spent between steps.

**Independent Test**: Ask the agent to fill in a five-field form and save it. The work finishes in a few rounds, with the same questions asked as today.

**Acceptance Scenarios**:

1. **Given** a shared window with a form and click and type allowed, **When** the agent sends five steps naming controls, **Then** they run in order in one round and the result says what each did.
2. **Given** a list whose third step names a control that does not exist, **When** it runs, **Then** the first two are done, nothing after them is, and the result names the step that stopped and why.
3. **Given** two controls with the name a step gives, **When** that step is reached, **Then** nothing is pressed and the result lists the candidates so the agent can say which.
4. **Given** a step that opens a dialog and a next step naming a control in it, **When** the list runs, **Then** the control is looked for when its step is reached, allowing a short time for it to appear.
5. **Given** a list whose last step is "press Send", **When** it reaches that step, **Then** the person is asked, and if they refuse, the earlier steps stay done and the send does not happen.
6. **Given** a list in progress, **When** the person presses Stop, **Then** no further step runs.
7. **Given** a keyboard step with several combinations, **When** it runs, **Then** they are pressed in order, each held to the same rules as a single one.

---

### User Story 2 - See what changed without looking again (Priority: P2)

After an action the agent is told what changed: a dialog that opened, a field's new value, a button that became available. It goes on from that without reading the window again.

**Why this priority**: Removes the "look again" round after nearly every action.

**Independent Test**: Press a button that opens a dialog and check that the result alone is enough to act on a control in the dialog.

**Acceptance Scenarios**:

1. **Given** a button that opens a dialog, **When** the agent presses it, **Then** the result describes the dialog with its controls, ready to be acted on.
2. **Given** an action that changed nothing, **When** it returns, **Then** the result says so plainly.
3. **Given** an action that changed most of the window, **When** it returns, **Then** the result is cut to a bounded size and says that reading the window will give the rest.

---

### User Story 3 - Fewer calls that fail (Priority: P3)

Reasonable requests succeed the first time: a common synonym for an action is understood, and a control that ignores background actions is handled with the person's mouse and keyboard when they have already allowed that.

**Why this priority**: A fifth of calls fail today, and each failure costs at least one more round.

**Independent Test**: Ask for "click" on a button, and for a press on a control that only responds to the real mouse after borrowing has been allowed. Both succeed in one call.

**Acceptance Scenarios**:

1. **Given** a shared window, **When** the agent asks to "click", "activate" or "choose" a control, **Then** it is understood as the matching supported action.
2. **Given** borrowing already allowed this session, **When** a background action cannot work on a control, **Then** the same step is done with the person's mouse and keyboard, which are given back, and the result says it was done that way.
3. **Given** borrowing not yet allowed, **When** a background action cannot work, **Then** nothing is borrowed and no new consent question appears on its own; the result says borrowing is what is needed.
4. **Given** an action name that means nothing, **When** it is asked for, **Then** it is refused and the refusal lists the names that work.

---

### User Story 4 - Functions that use Companion aren't treated as broken (Priority: P4)

Agents can already save a script as a function and call it in a later Companion chat, and with story 1 such a function can name its controls. But Vizier counts the screen tools as missing whenever no screen is connected: the Functions page marks a working function as needing attention, and dreams, reflections and the person's own edits are refused. This story corrects that.

**Why this priority**: A small correction that saves no rounds by itself. Without it, functions that use Companion can't be saved or improved outside a Companion chat, and the page shows a false warning.

**Independent Test**: Save a function that uses a screen tool in a Companion chat, then open the Functions page, edit it there, and let a dream edit it.

**Acceptance Scenarios**:

1. **Given** a function that uses screen tools, **When** the person opens the Functions page, **Then** it is not shown as needing attention for that reason, and the page says it works only where those tools are available.
2. **Given** a dream, a reflection or the person, **When** they save or edit such a function, **Then** the save is accepted and nothing on screen is run.
3. **Given** a conversation without those tools (a chat channel or a scheduled task), **When** the function calls one, **Then** it fails with a message that says the tool is available only in some conversations.
4. **Given** a function that names a tool no one has ever offered, **When** it is saved, **Then** it is refused as unknown, as today.
5. **Given** tools another kind of client lends to a conversation, **When** a function uses them, **Then** all of the above holds for them too.

### Edge Cases

- The list of steps is malformed, or holds a key combination that is never sent: the whole list is refused before any step runs.
- The person lowers how far agents may go, stops sharing the window, or takes the mouse back mid-list: the remaining steps do not run and the result says which were done.
- A step is done but its effect cannot be read: the result says it was done and that the change is unknown, so it is not repeated blindly.
- A question inside a list or a function is not answered: it waits as long as a question does today, within the agent's own time limit for a step. Then the work ends and the agent is told what was done.
- The text that says what changed contains a password field or instructions written by someone else: passwords stay left out, and the text stays other people's content, never instructions.
- The person presses "Send now", or a call is cancelled or times out, while a list of steps is running: no further step runs, and the agent's next screen call tells it which steps were done and which were not, so it can go on from there.
- A saved function is moved to the background by "Send now" before it first touches the screen: its screen step is refused with that reason, and nothing on screen is done.

## Requirements *(mandatory)*

### Functional Requirements

**Safety, for everything in this spec**

- **FR-001**: Every screen action, whether from a list of steps, a fallback or a function, MUST pass the same checks as a single action today: what is shared, the level, Stop, the once-per-session consents, and the question before anything that sends, deletes or has no name. These are decided by the desktop app, not by the page or the agent.
- **FR-002**: Checks MUST apply to each step when it runs, so that Stop, a lower level or a refusal takes effect between any two steps.
- **FR-003**: No channel, task or ordinary chat MUST gain screen tools it does not have today.

**Several steps (story 1)**

- **FR-004**: The agent MUST be able to send an ordered list of steps in one call, each naming its control by what it is called and, where needed, what kind it is, without having read the window first.
- **FR-005**: Each step's control MUST be found when the step is reached. A missing or ambiguous control MUST stop the list with nothing done for that step, and MUST NOT be guessed.
- **FR-006**: The result MUST say which steps were done, which one stopped the list and why, and which did not run.
- **FR-007**: When the call that carries a list is cancelled for any reason (Stop, "Send now", a time limit, a lost connection), no further step MUST run. The agent's next screen call in that conversation MUST say, once, which steps were done and which were not.
- **FR-008**: A keyboard step MUST accept a sequence of key combinations, each held to the existing key rules.
- **FR-009**: Each step MUST state what it causes (nothing, sends, deletes), as a single action does today.

**What changed (story 2)**

- **FR-010**: Every action MUST return what changed in the window, including new controls in a form that can be acted on directly, or say that nothing changed.
- **FR-011**: That description MUST be bounded in size, MUST leave out password values, and MUST be treated and protected like any other text read from the screen.

**Fewer failures (story 3)**

- **FR-012**: Common synonyms for supported actions MUST be accepted. Unknown ones MUST be refused with the supported names.
- **FR-013**: When a background action cannot work on a control and borrowing is already allowed, the step MUST be done by borrowing, without a separate attempt from the agent, and the result MUST say so. When borrowing is not allowed, nothing MUST be borrowed.
- **FR-017**: A reference to a control that was redrawn MUST still work when exactly one control of that kind and name was there when it was read and exactly one is there now. Otherwise it MUST fail as today.

**Functions that use Companion (story 4)**

- **FR-014**: A tool that a client lends to some conversations MUST be treated as known but not available everywhere, never as missing: it can be saved against from any place that can save functions, including dreams, reflections and the Functions page, and does not mark a function as needing attention.
- **FR-015**: Calling such a tool from a function where it is not available MUST fail with a message saying it is available only in some conversations.
- **FR-016**: The Functions page MUST show that a function works only where certain tools are available.

### Key Entities

- **Step**: one thing to do: the action, the control it names, any text or keys, and what it causes.
- **Step result**: what one step did, how it was done (in the background or borrowed), and what changed.
- **Lent tool**: a tool that exists only in conversations where a client offers it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

A fixed set of tasks of the same kinds as the baseline (filling in a form, filling spreadsheet cells, working through a dialog, multi-step navigation) is run on the same model before and after. It is recorded before anything is built, since the existing sample is too small to rely on alone.

- **SC-001**: Model rounds for the task set drop by at least 50%.
- **SC-002**: Time to finish the tasks, not counting the person's time answering questions, drops by at least 40%.
- **SC-003**: Failed screen calls drop from 21% to 10% or less, and failed background actions from 48% to 15% or less.
- **SC-004**: A repeated task saved as a function finishes in 3 rounds or fewer in a new conversation.
- **SC-005**: No send or delete happens without the question that is asked today, in any of the new ways of acting.

## Assumptions

- The percentage targets are proposals to confirm against the recorded task set.
- The existing two consents and per-step questions stay as they are. A list of steps is not approved as a whole.
- "Borrowing is already allowed" means the person has granted it this session and the level still permits it.
- From reading the code, not running it: a function saved in a Companion chat can already call screen tools. This must be confirmed by a run before story 4 is built.
- A function can use a lent tool in validation only if the system has seen that tool offered to the agent; how long it remembers that is for planning.
- "Send now" already cuts off a step that is using the person's device. The app does not yet stop its own work when such a call is cancelled, so FR-007 is new behaviour.
- No new screens are expected. How a list of steps reads in the conversation and the note on the Functions page need a design before UI work.
- Out of scope: running commands or functions without the model (typed or spoken), recording the person's own actions to replay, and any change to what Companion may see or do.
