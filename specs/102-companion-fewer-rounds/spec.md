# Feature Specification: Companion Mode, Fewer Rounds and Instant Commands

**Feature Branch**: `102-companion-fewer-rounds`

**Created**: 2026-12-27

**Status**: Draft

**Input**: User description: "Make Companion mode faster, in one spec. Part A: fewer rounds (several steps in one call that name controls directly, what changed returned after each action, fewer failed calls, saved functions working with Companion). Part B: a fast path that runs simple commands such as 'scroll down', 'press Save' or 'switch to tab 2' without the model, and later runs saved functions the same way. Everything keeps the existing consent, per-step question and Stop checks."

**Builds on**: [091-companion-mode](../091-companion-mode/spec.md), [100-send-now-background](../100-send-now-background/spec.md) (what "Send now" does to a running step) and [101-on-device-speech](../101-on-device-speech/spec.md) (where speech is recognised).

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

The tasks that feel slow are filling in forms and spreadsheets and other multi-step work, so Part A comes first.

## User Scenarios & Testing *(mandatory)*

Stories 1 to 4 are Part A (fewer rounds). Stories 5 and 6 are Part B (the fast path). Each can be built and tested on its own, and Part A can be measured before Part B is started.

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

### User Story 4 - Saved functions work with Companion (Priority: P4)

A person asks the agent to remember how to do something on screen. The agent saves it as a function, and later runs the whole task in one call, in a new conversation, even though the controls were never read there.

**Why this priority**: It turns a repeated task into one round. It builds on story 1, since a saved function can only name controls, and it replaces a separate "replay learned tasks" feature.

**Independent Test**: Save a function in a Companion chat, start a new one, share the same program and run it. Then check the Functions page and let a dream save or edit such a function.

**Acceptance Scenarios**:

1. **Given** a function that acts on named controls, saved in one Companion chat, **When** it is called in another with the program shared, **Then** it does the task, with the same questions and Stop as when the steps are sent directly.
2. **Given** such a function, **When** the person opens the Functions page, **Then** it is not shown as needing attention only because no screen is connected.
3. **Given** a dream or reflection, **When** it saves or edits a function that uses screen tools, **Then** the save is accepted and nothing on screen is run.
4. **Given** a conversation without those tools (a chat channel or a scheduled task), **When** the function is called, **Then** it fails at once with a message that says it works only where those tools are available.
5. **Given** a function that names a tool no one has ever offered, **When** it is saved, **Then** it is refused as unknown, as today.
6. **Given** tools another kind of client lends to a conversation, **When** a function uses them, **Then** all of the above holds for them too.

---

### User Story 5 - Simple commands happen at once (Priority: P5)

A person types or says "scroll down", "press Save" or "switch to tab 2", and it happens right away, without waiting for the agent. Anything less clear goes to the agent as before.

**Why this priority**: Makes one-off commands feel instant. Multi-step work matters more, so it follows Part A.

**Independent Test**: With a window shared, type and then say each command and see it done with no model use. Then give near-misses ("don't press Save", "press Save and close", "press the save thing") and see each go to the agent with nothing done on screen.

**Acceptance Scenarios**:

1. **Given** a shared window with exactly one control named Save, **When** the person types "press Save", **Then** it is pressed without a model round, and the conversation shows what was asked and what was done.
2. **Given** a live voice call, **When** the person says the same words as a complete sentence, **Then** the same happens, and the agent does not also answer that sentence.
3. **Given** two controls named Save, or none, **When** the person says "press Save", **Then** nothing is done by the fast path and the words go to the agent as an ordinary message.
4. **Given** words that only partly match the grammar, or add or negate anything, **When** they are sent, **Then** they go to the agent unchanged.
5. **Given** "press Send", **When** it matches, **Then** the person is still asked before it is sent.
6. **Given** a command was done this way, **When** the person next asks the agent something, **Then** the agent knows what was done.
7. **Given** the agent is working, or waiting for an answer to a question it asked, **When** the person sends words that would match, **Then** they go to the agent.
8. **Given** speech is recognised on the person's computer, or on the server, **When** they say a command, **Then** it behaves the same in both.
9. **Given** words said that are not a command, **When** the fast path lets them go, **Then** they reach the agent in the order they were said, as a spoken message with its recording, as today.

---

### User Story 6 - Run a saved function by name (Priority: P6)

A person says the name of a function, or a phrase they set for it, and it runs at once without the agent.

**Why this priority**: The latest step. It depends on stories 4 and 5, and is worth building only after simple commands have proved reliable. It can be dropped without affecting the rest.

**Independent Test**: Set a phrase for a function with no required inputs, say it with the program shared, and see the function run with no model use.

**Acceptance Scenarios**:

1. **Given** an enabled function with no required inputs, **When** the person gives its exact name or phrase, **Then** it runs without a model round and the conversation records it.
2. **Given** a function with required inputs that the command words fill completely, **When** they are given, **Then** it runs with those values.
3. **Given** inputs that are missing or unclear, or a name matching more than one function, **When** it is given, **Then** the words go to the agent.
4. **Given** a function that reaches a model, **When** its name is given, **Then** the words go to the agent.

### Edge Cases

- The list of steps is malformed, or holds a key combination that is never sent: the whole list is refused before any step runs.
- The person lowers how far agents may go, stops sharing the window, or takes the mouse back mid-list: the remaining steps do not run and the result says which were done.
- A step is done but its effect cannot be read: the result says it was done and that the change is unknown, so it is not repeated blindly.
- A question to the person inside a function waits longer than a function is normally allowed to run: the wait for the person is not cut off.
- The text that says what changed contains a password field or instructions written by someone else: passwords stay left out, and the text stays other people's content, never instructions.
- Several windows are shared and a command names a control that is in more than one, or "scroll down" does not say which: the words go to the agent.
- The person presses "Send now", or a call is cancelled or times out, while a list of steps is running: no further step runs, and the agent is not left believing the rest happened.
- A saved function is moved to the background by "Send now" before it first touches the screen: its screen step is refused with that reason, and nothing on screen is done.
- The window changes between matching a command and acting on it: nothing is done to a different control; the words go to the agent.
- A command is matched but fails before anything changed: the words go to the agent with what happened. If something may already have changed, the person is told and nothing is retried.
- Speech is misheard: only an exact match acts, and sends and deletes are still asked about.
- Speech can't be recognised (the model isn't downloaded, recognition fails, or speech is unavailable for this agent): there are no spoken commands, the person is told as today, and typed commands still work.
- A sentence is said while an earlier one is still being recognised or has gone to the agent: it does not act ahead of the earlier one.
- A message has attachments or other things added to it, or is a skill or queued command: it is never treated as a fast command.
- Click and type is not allowed by the level, or nothing is shared: the fast path does nothing and the words go to the agent.
- The server is too old to record a fast command: the fast path is off and everything goes to the agent.

## Requirements *(mandatory)*

### Functional Requirements

**Safety, for everything in this spec**

- **FR-001**: Every screen action, whether from a list of steps, a fallback, a function or the fast path, MUST pass the same checks as a single action today: what is shared, the level, Stop, the once-per-session consents, and the question before anything that sends, deletes or has no name. These are decided by the desktop app, not by the page or the agent.
- **FR-002**: Checks MUST apply to each step when it runs, so that Stop, a lower level or a refusal takes effect between any two steps.
- **FR-003**: No channel, task or ordinary chat MUST gain screen tools it does not have today.

**Several steps (story 1)**

- **FR-004**: The agent MUST be able to send an ordered list of steps in one call, each naming its control by what it is called and, where needed, what kind it is, without having read the window first.
- **FR-005**: Each step's control MUST be found when the step is reached. A missing or ambiguous control MUST stop the list with nothing done for that step, and MUST NOT be guessed.
- **FR-006**: The result MUST say which steps were done, which one stopped the list and why, and which did not run.
- **FR-025**: When the call that carries a list is cancelled for any reason (Stop, "Send now", a time limit, a lost connection), no further step MUST run.
- **FR-007**: A keyboard step MUST accept a sequence of key combinations, each held to the existing key rules.
- **FR-008**: Each step MUST state what it causes (nothing, sends, deletes), as a single action does today.

**What changed (story 2)**

- **FR-009**: Every action MUST return what changed in the window, including new controls in a form that can be acted on directly, or say that nothing changed.
- **FR-010**: That description MUST be bounded in size, MUST leave out password values, and MUST be treated and protected like any other text read from the screen.

**Fewer failures (story 3)**

- **FR-011**: Common synonyms for supported actions MUST be accepted. Unknown ones MUST be refused with the supported names.
- **FR-012**: When a background action cannot work on a control and borrowing is already allowed, the step MUST be done by borrowing, without a separate attempt from the agent, and the result MUST say so. When borrowing is not allowed, nothing MUST be borrowed.

**Saved functions (story 4)**

- **FR-013**: A tool that a client lends to some conversations MUST be treated as known but not available everywhere, never as missing: it can be saved against from any place that can save functions, including dreams and reflections, and does not mark a function as needing attention.
- **FR-014**: Calling such a function where the tool is not available MUST fail with a message saying so, before anything is done.
- **FR-015**: The Functions page MUST show that a function works only where certain tools are available.

**Fast path (story 5)**

- **FR-016**: The system MUST run a command without the model only when the whole of the words match a small, fixed set of command forms and name exactly one thing on screen. Matching by similarity of meaning MUST NOT decide what runs.
- **FR-017**: The first set MUST cover pressing a named control, scrolling up and down, and switching to a tab by number or name.
- **FR-018**: The fast path MUST apply to both typed messages and complete live voice sentences, with the same rules, for agents on this computer and on a server, and wherever their speech is recognised.
- **FR-026**: A spoken sentence MUST NOT reach the agent before it is known whether it is a command. One that runs as a command MUST keep its recording and words in the conversation and MUST NOT start or join an agent turn; any other MUST be sent as today.
- **FR-019**: Anything that does not match exactly MUST reach the agent unchanged, with no noticeable added delay.
- **FR-020**: A fast command and its outcome MUST be recorded in the conversation, visible to the person on every device and known to the agent from its next turn.
- **FR-021**: The fast path MUST NOT act while the agent is working or has a question open.
- **FR-022**: The first release MUST understand English. Adding a language MUST only mean adding its command forms, with no change to how matching or acting works.

**Functions by name (story 6)**

- **FR-023**: A person MUST be able to set a phrase for a function, and only that person's exact phrase or the function's exact name MUST run it without the model.
- **FR-024**: Only an enabled function that reaches no model, with every required input filled by the command, MUST run this way, under the same checks and recording as other fast commands.

### Key Entities

- **Step**: one thing to do: the action, the control it names, any text or keys, and what it causes.
- **Step result**: what one step did, how it was done (in the background or borrowed), and what changed.
- **Fast command**: the person's words, what they matched, what was done and how it ended; part of the conversation.
- **Function phrase**: words a person set that run a particular function.
- **Lent tool**: a tool that exists only in conversations where a client offers it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

A fixed set of tasks of the same kinds as the baseline (filling in a form, filling spreadsheet cells, working through a dialog, multi-step navigation) is run on the same model before and after. It is recorded before Part A is built, since the existing sample is too small to rely on alone.

- **SC-001**: Model rounds for the task set drop by at least 50%.
- **SC-002**: Time to finish the tasks, not counting the person's time answering questions, drops by at least 40%.
- **SC-003**: Failed screen calls drop from 21% to 10% or less, and failed background actions from 48% to 15% or less.
- **SC-004**: A repeated task saved as a function finishes in 3 rounds or fewer in a new conversation.
- **SC-005**: A typed fast command takes effect within 1 second of being sent; a spoken one within 1 second of its words being recognised. Neither uses the agent's model, and a spoken sentence that is not a command reaches the agent no more than 0.2 seconds later than today.
- **SC-006**: On a test set of at least 50 near-miss phrases (negations, additions, ambiguous names, ordinary talk), the fast path acts on none.
- **SC-007**: No send or delete happens without the question that is asked today, in any of the new ways of acting.

## Assumptions

- The percentage targets are proposals to confirm against the recorded task set.
- The existing two consents and per-step questions stay as they are. A list of steps is not approved as a whole.
- "Borrowing is already allowed" means the person has granted it this session and the level still permits it.
- The person's own command is still subject to the send and delete question, even though they named the action.
- Where the system cannot borrow the mouse (Linux on Wayland), commands that need it go to the agent.
- From reading the code, not running it: a function saved in a Companion chat can already call screen tools. Planning must confirm this before building story 4.
- A function can use a lent tool in validation only if the system has seen that tool offered to the agent; how long it remembers that is for planning.
- Spoken commands mean sentences in a live voice call. A voice message recorded and then sent is an ordinary message.
- Speech is recognised either on the server (by the agent's worker) or on the person's computer, as set for the deployment. In both, the sentence is sent to the agent by whoever holds the call, without asking the screen first. Planning must settle how it is held back in each; with recognition on the computer the words are known there first, on the server they are not.
- "Send now" already cuts off a step that is using the person's device. The app does not yet stop its own work when such a call is cancelled, so FR-025 is new behaviour.
- No new screens are expected for stories 1 to 3 and 5 beyond how steps and fast commands read in the conversation. Those, the Functions page note and the function phrase setting need a design before UI work.
- Out of scope: matching by similarity of meaning, recording the person's own actions to replay, commands in languages other than English, and any change to what Companion may see or do.
