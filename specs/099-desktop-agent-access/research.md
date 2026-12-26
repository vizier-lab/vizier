# Research

## R1. Where a spoken sentence loses its extras

**Finding**: `useLiveVoice` attaches the client's tools and notes only when its caller passes `before`; `ChatView` passes none, the island does. The model, effort, files and references have no field in the voice frames, so they are lost in both places. `send_turn` builds its own `VizierRequest` with `..Default::default()`, so a field that is missing there goes unnoticed.

**Decision**: one source on each side.
- Client: `messageExtras({ agentId, topicId, choice, attachments, references })`. `request()` in `stores/turns.ts` and the voice outbox both use it.
- Server: `admit(&mut VizierRequest) -> Result<(), refusal>` holds what the receive loop does now between stamping and sending: the model's permission and availability, the notes, the tools, the borrower, attachments. A sentence is turned into a `VizierRequest` when it ends and goes through the same function.

**Alternatives**: passing `before` from the chat fixes the tools in one line but leaves the model, files and references, and the next field would be forgotten again.

## R2. What is kept on the call, and what belongs to a sentence

**Decision**: extras belong to one sentence. `UtteranceEnd` carries them all. What a call keeps is only the tools and notes from its newest frame, for two cases: a sentence closed by the length limit, which has no end frame, and older clients, which send nothing with a sentence.

**Rationale**: a kept file would go with every later sentence, and a kept model would outlive the person's change of mind.

## R3. Files waiting in the message box

**Finding**: the message box uploads files when Send is pressed, not when they are attached. Uploading at the end of a sentence would hold the sentence, and everything behind it, for as long as the file takes.

**Decision**: while a call runs, a file is uploaded as soon as it is in the box. When a sentence ends, files that are stored go with it, and others stay. The box is emptied when the server confirms the sentence (R4), not when it is sent.

**Alternatives**: waiting for the upload (silence of unknown length); never sending files with speech (not parity).

## R4. When the message box lets go

**Finding**: whether a sentence was understood is known only after recognition. A sentence closed by the length limit is submitted without the end frame's extras, and the client can't tell the two apart.

**Decision**: the `transcript` control gains `carried: bool`: this sentence was submitted with the extras of its end frame. The client removes exactly the files and references it sent, and only then. An older server never says it, so there the box keeps them and the person can send them by hand.

## R5. Handing the browser back

**Decision**: on `transcript` with `submitted: true`, not when the sentence ends. A cough or a word to someone in the room must not take the browser from a person who is typing a password. The agent needs a model call before it can use the browser, so the hand-back arrives first.

## R6. Saying aloud what the agent needs

**Finding**: a turn that ends with a tool (`ends_turn`) answers with the text the agent wrote in that step. When it wrote none, the call is silent.

**Decision**: `SPOKEN_TURN_NOTE` also says that when the agent hands something to the person, it must say in words what it needs in the same step, because they may not be looking.

**Alternatives**: having the server speak the call's `reason` argument would tie the engine to certain tools' arguments; a fixed sentence would be in the wrong language. Real model behaviour is checked with a live provider in the quickstart.

## R7. Where the switches live, and who enforces them

**Decision**: `agent_access` in `desktop.json`: `browser`, `companion`, `level`. Its own commands, not `desktop_settings_set`, which rewrites web access and may refuse for want of a password. A change is announced to both windows.

Enforcement is in Rust: `browser_call` refuses with `not_allowed`; `companion_begin` and `companion_message` read the record in place of the server. Calls lent by remote mode pass through `browser_call` too. Turning the browser off closes every agent browser. Turning Companion off ends the session. Lowering the level applies at once, and stops the step in progress when the mouse is borrowed.

**A damaged file**: `DesktopSettings::load` falls back to defaults, which would now mean on. In that branch alone, `agent_access` is loaded as off.

**Before the page has read the record**, both count as off, so nothing is declared that Rust would refuse.

## R8. The first level

The spec: after an update, the level is the lowest that any of the active account's agents had.

**Decision**: `level` is optional. While it is unset, the first use (the page, or opening the island) reads the Companion addons of the active account's agents, with the parsing that `Allowed::among` has today, and stores the lowest. Without any it is `borrow`, which also covers new installs. An addon that was switched off limited nothing and is skipped. If the account can't be asked, nothing is stored: the page says the level isn't known yet and lets the person choose, and the island says the server didn't answer, as today.

**Alternatives**: a startup migration would run before a server account is reachable, and would need its own retry.

## R9. The old addons

**Decision**: both kinds stay registered. Stored agents, agent files, old apps and the reserved names keep working. They now answer `agents_may_install() = false`, so agents and the agent-management tools can't add them. People stop seeing them because the WebUI hides the two ids, in Connections, agent creation and the administrator's list.

The hiding is in the client, because a new app may be connected to an old server, which would still list them. Old apps must still be able to add them, so the server's list and create route do not change.

**For #82**: the two kinds; the WebUI's hidden ids; reading the first level from the addons (R8); sentences without extras (R2).

**Alternatives**: a `retired` flag on the kinds' list would change the REST API and still not cover old servers.

## R10. Saved browsers

**Finding**: each agent's profile is a folder named for the account and the agent. The sweep, which runs a few minutes after start, removes the sign-ins of agents without the addon.

**Decision**: the sweep removes only the profiles of deleted agents. `Backend::browser_agents` becomes `agent_ids`, which also saves one request per agent. A new command lists the active account's agents that have a profile. "Last used" is the newest change time among the profile folder and what is directly inside it, shown by the day.

**To check on each system**: that Chromium touches one of those on every use. If not, the app writes a small file of its own when a browser opens.

**Alternatives**: naming the sites. The app does not know them, and cookies do not show that someone is signed in.

## R11. Companion without the addon

**Decision**: the island offers every agent the person may chat with. "No agent can see your computer yet" becomes "no agent to chat with", and "needs an update" goes, since nothing is needed from the server. `computer_request` and the companion button follow the switch: the tool is offered only when it is on, the button is always there.

## R12. The page

**Decision**: `/settings/agent-access`, in the Desktop group, for local and server accounts; also found by search ("browser", "companion", "sign-ins"). It uses the parts Settings already has: `Section`, `EntryList`, `EntryRow`, `Switch`, `ConfirmDialog`, `FilterTabs`. The one variant to add in `design/` is a strip that fills its row.
