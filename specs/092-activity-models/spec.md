# Feature Specification: Per-Activity Models, Thinking Effort and Saved Reasoning

**Feature Branch**: `092-activity-models`

**Created**: 2026-12-25

**Status**: Draft

**Input**: User description: "A user should be able to define the model for chat, learning (learning and dreaming combined), schedule and trigger individually, though by default they use the same model as chat. Also introduce thinking effort, so a user can set not only a model but its thinking effort in settings, and override it in the composer." Added later: "reasoning should be saved and shown as thought in activity trail."

**Mockups**: [agent settings](mockups/models-and-effort.html), [composer model picker](mockups/composer-picker.html)

## Terms

- **Activity**: what a run is for. There are four: **Chat**, **Learning** (reflections and dreams), **Scheduled tasks** and **Triggers**.
- **Thinking effort**: how hard a model thinks before answering. Higher levels usually take longer and cost more. Shown to people as "Thinking effort".
- **Model default**: no effort is chosen, so the model behaves as its provider does on its own.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Choose how hard the agent thinks (Priority: P1)

A person who manages an agent sets its thinking effort next to its chat model. Only the levels that model supports are offered.

**Why this priority**: Effort is the biggest new control over quality and cost, and it is useful on its own with a single model.

**Independent Test**: Set an agent's effort, send a message, and confirm the request used that level. Set it back to Model default and confirm the agent behaves as it did before the feature.

**Acceptance Scenarios**:

1. **Given** an agent whose model supports effort levels, **When** the manager opens its settings, **Then** the Thinking effort choice lists exactly Model default and that model's levels.
2. **Given** an agent with effort set to High, **When** someone sends it a message, **Then** the reply is produced at High effort.
3. **Given** a model that does not reason, **When** the manager opens settings, **Then** the effort choice is shown as not available on this model and cannot be set.
4. **Given** a model that only switches thinking on or off, **When** the manager opens settings, **Then** the choices are Model default, Off and On.
5. **Given** an agent that existed before this feature, **When** it is next used, **Then** its effort is Model default and its behaviour is unchanged.

---

### User Story 2 - Give each activity its own model (Priority: P1)

A manager gives Learning, Scheduled tasks or Triggers a different model, effort or both, for example a cheap model for frequent scheduled runs. Anything not set follows Chat.

**Why this priority**: This is the main request. Unattended work runs often, and its cost and quality needs differ from conversation.

**Independent Test**: Give Scheduled tasks a different model, run a task and send a chat message, and confirm each used its own model and that usage records show both.

**Acceptance Scenarios**:

1. **Given** an agent with nothing set for other activities, **When** any of them runs, **Then** it uses the chat model and chat effort.
2. **Given** Scheduled tasks set to another model, **When** a task runs, **Then** it uses that model, and chat still uses the chat model.
3. **Given** Triggers set to Low effort with no model of its own, **When** a trigger fires, **Then** the run uses the chat model at Low effort.
4. **Given** a Learning model, **When** a reflection or a dream runs, **Then** both use it, and the learning journal names it.
5. **Given** a person replies inside a scheduled run or a trigger run, **When** the agent answers, **Then** it uses that activity's model and effort.
6. **Given** a run that starts subagents or background work, **When** they run, **Then** they use the model and effort of the run that started them.
7. **Given** the manager changes the chat model, **When** an activity that follows Chat next runs, **Then** it uses the new chat model without being edited.

---

### User Story 3 - Change effort for one conversation (Priority: P2)

A person chatting with an agent raises or lowers effort for that conversation from the message box, alone or together with a model change.

**Why this priority**: It serves the hard question in an otherwise routine conversation. It builds on Story 1 and the existing model override.

**Independent Test**: In one conversation, change effort and send a message, then open another conversation and confirm it still follows the agent.

**Acceptance Scenarios**:

1. **Given** a person allowed to choose a model per message, **When** they open the model picker, **Then** it shows the selected model's effort levels with the one in force marked.
2. **Given** they pick another level, **When** they send messages in that conversation, **Then** those replies use it, and the choice is still there when they return.
3. **Given** a changed level, **When** they look at the message box, **Then** the level is visible without opening the picker, and one Reset in the picker returns both model and effort to the agent's.
4. **Given** a person not allowed to choose a model per message, **When** they use the agent, **Then** no effort choice is offered and a request that carries one is refused.
5. **Given** an effort override, **When** the agent's scheduled tasks, triggers or learning run, **Then** they are unaffected.
6. **Given** a phone or companion mode, **When** the person opens the model choice, **Then** the same effort control is available.

---

### User Story 4 - Keep existing setups working (Priority: P2)

Agents configured before the feature keep working with no edits, including those that already dream with a different model.

**Why this priority**: An upgrade must not break running agents or silently raise their cost beyond the one stated change.

**Independent Test**: Upgrade an install with an agent that has its own dream model, and confirm that model appears under Learning.

**Acceptance Scenarios**:

1. **Given** an agent with its own dream model, **When** the install is upgraded, **Then** that model is its Learning model, used by dreams and now by reflections too.
2. **Given** an agent exported before the feature, **When** it is imported, **Then** its dream model arrives as its Learning model.
3. **Given** an agent with no dream model, **When** the install is upgraded, **Then** every activity follows Chat.

---

### User Story 5 - See what the model was thinking (Priority: P2)

A person opens a turn's activity and reads the model's own reasoning beside its tool calls, while the turn runs and after they come back later.

**Why this priority**: Without it, more effort only looks like a slower and more expensive reply. It builds on the activity trail that already exists.

**Independent Test**: Ask a reasoning model something that takes a tool, open the activity, reload the page, and find the same thoughts in the same places.

**Acceptance Scenarios**:

1. **Given** a model that returns readable reasoning, **When** a step of a turn finishes, **Then** its reasoning appears in the activity trail as a thought, before the text or tool calls it led to.
2. **Given** that turn, **When** the person reloads or opens the conversation later, **Then** the same thoughts are there in the same order.
3. **Given** a reply that used no tool, **When** the model reasoned first, **Then** the reply still has an activity trail with that thought.
4. **Given** a shared conversation or its preview, **When** it is made with the activity trail on, **Then** the model's reasoning is left out and counted among what was removed.
5. **Given** a provider that requires earlier reasoning back, **When** the conversation continues, **Then** the next turn works.
6. **Given** a side question, **When** it is answered, **Then** nothing of its reasoning is saved.

### Edge Cases

- **A saved level the model does not offer** (after a model change, or an agent-wide level on an overridden model): the nearest lower level the model offers is used, or its lowest when none is lower. The screen says so, and the saved choice is kept.
- **A model whose effort options are unknown** (custom provider, typed model id, not in the catalogue): only Model default is available, and any saved level is ignored.
- **An activity's model becomes unavailable** (provider disconnected, model removed): runs of that activity fail with a message naming the activity and model. They do not move to another model on their own.
- **Limits typed for the chat model** (context window, longest reply): they apply only where the chat model is used. Another model uses its own limits.
- **A long chat with a smaller overridden or activity model**: the point where a fresh context starts follows the model doing that run.
- **Effort changed while a turn is running**: the running turn keeps its effort; the next turn uses the new one.
- **A provider that rejects effort together with tools**: the run does not fail because of the effort choice; effort is left out and, once that has been seen, the settings say it is not available on that model.
- **A model that only thinks when asked, left at Model default**: it isn't switched on just to have something to show. Some Claude models think by default but return no readable text; at Model default their trail has no thoughts, and any chosen level brings them.
- **A model that returns its short notes to the person as reasoning**: newer Claude models do this with most of what they write between tool calls. The notes show as thoughts, not as messages, so they stay out of shared conversations and channels like other reasoning.
- **The model changes in the middle of a conversation**: the earlier model's reasoning stays visible and is not sent to the new one.
- **A turn is stopped or resumed**: the reasoning of the steps already finished stays.
- **An imported agent whose activity uses a provider that isn't connected here**: the import goes through and says which activity needs the provider. Only the chat model's provider is required.

## Requirements *(mandatory)*

### Functional Requirements

**Activities and models**

- **FR-001**: Managers MUST be able to set, per agent, a model and a thinking effort for Chat, and optionally for Learning, Scheduled tasks and Triggers.
- **FR-002**: An activity with no model of its own MUST use the chat model, following later changes to it.
- **FR-003**: An activity with no model of its own MUST use the chat effort unless it sets its own. An activity with its own model MUST default to Model default, not to the chat effort.
- **FR-004**: Learning MUST cover both reflections and dreams.
- **FR-005**: The activity of a run MUST be decided by the conversation it belongs to, so that replies and follow-ups inside a task or trigger run stay on that activity.
- **FR-006**: Subagents MUST use the model and effort of the run that started them. Other background work (detached scripts, deliveries, reports) runs no model of its own; the turn that receives its result follows the activity of its conversation (FR-005).
- **FR-007**: Consultations and side questions MUST keep using the chat model. A summary made when a context fills up keeps today's behaviour: the run's own model when it happens mid-run, the chat model when a person asks for it. Trigger screening and picture reading keep their own model choices.
- **FR-008**: Usage, spend, the learning journal and reply details MUST record the model that actually ran.

**Thinking effort**

- **FR-009**: The levels offered MUST come from what is known about each model, without a hand-kept list for each new model.
- **FR-010**: Model default MUST send no effort choice, and MUST NOT change whether or how much a model thinks. Asking a provider to return the reasoning in readable form (FR-024) is not an effort choice.
- **FR-011**: A chosen level MUST be honoured on every supported provider where the model accepts it, including models that take only on/off or a thinking allowance.
- **FR-012**: An unsupported level MUST be replaced as described under Edge Cases, visibly where a person can see the run's settings, and MUST NOT make a run fail.

**Conversation override**

- **FR-013**: People who may choose a model per message MUST also be able to choose effort per conversation, with or without choosing a model. No new permission is introduced, and shares that allow model choice allow effort choice. A model override without an effort choice keeps the agent's chat effort. Live voice calls take no override today and keep using the agent's chat model and effort.
- **FR-014**: The server MUST refuse an effort choice from someone not allowed to make it.
- **FR-015**: An override MUST apply only to that person's conversation, persist like the model override, and be resettable in one action.
- **FR-016**: Channel connections (Discord, Telegram, WhatsApp) get no per-message effort choice.

**Settings, compatibility and other surfaces**

- **FR-017**: Agent settings MUST show each activity with what it currently uses, without needing to open it.
- **FR-018**: The separate dream model choice in the dreaming settings MUST be replaced by the Learning activity.
- **FR-019**: An existing dream model MUST become the Learning model automatically, without blocking startup, and older exported agents and older clients that send it MUST still be accepted.
- **FR-020**: Everything that can read or change an agent's model today (the API, agent export and import, the agent's own management tools, change history) MUST cover the per-activity models and efforts. So must what an agent's model gets when it is saved or loaded: capability warnings and the download of a local model.
- **FR-021**: New agents MUST need only a chat model; other activities follow Chat until set.
- **FR-022**: User documentation MUST explain the four activities, inheritance, effort levels and that reflections now follow the former dream model.

**Saved reasoning**

- **FR-023**: The model's own reasoning MUST be saved with the step it belongs to, wherever a turn's steps are saved today, and shown in the activity trail as a thought, live and after a reload. Thoughts an agent writes with its thinking tool keep working and look the same.
- **FR-024**: Where a provider returns readable reasoning only on request, it MUST be requested, unless that could change how the model thinks. A provider that refuses the request MUST NOT make the run fail. Reasoning that comes back empty or hidden is not shown.
- **FR-025**: Saved reasoning MUST be sent back only to the model that wrote it, and only where its provider requires reasoning from earlier turns.
- **FR-026**: Saved reasoning MUST stay out of shared conversations, search, notifications and an agent's own history lookup.
- **FR-027**: Channel connections MUST NOT start posting the model's reasoning; their thinking switch keeps today's meaning.

### Key Entities

- **Activity setting**: for one agent and one activity, an optional model (provider and model) and an optional effort. Chat always has a model.
- **Model effort options**: what a model accepts: a list of levels, on/off, a thinking allowance, or nothing known.
- **Reasoning entry**: a saved step of a turn: the reasoning text and the model that wrote it.
- **Conversation override**: one person's model and/or effort choice for one conversation.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A manager can give scheduled tasks a different model in under 30 seconds from the agent's settings.
- **SC-002**: After upgrading, 100% of existing agents run with no configuration change.
- **SC-003**: Every run's recorded model matches the model chosen for its activity or conversation.
- **SC-004**: No run fails because of an effort choice the model or provider does not accept.
- **SC-005**: A person can change effort for a conversation in two actions from the message box.
- **SC-006**: For every model that returns readable reasoning, a turn's thoughts are the same after a reload as they were live.

## Assumptions

- Settings are per agent. Choosing a model for an individual task or trigger is out of scope for this feature and can be added on top later.
- The effort levels offered are those the model catalogue publishes; the app adds no levels of its own.
- For models that take a thinking allowance and no named levels, Low, Medium and High map to fixed allowances chosen during planning.
- Which providers accept effort together with tools is verified during planning.
- What is shown is what the provider returns: a summary from some, the full text from others, nothing from a few. The app doesn't write summaries of its own.
- Reasoning appears when a step finishes, not word by word, like the rest of the trail.
- Conversations from before the feature have no saved reasoning and none is added.
- The existing "Most steps in one turn" setting is unrelated and keeps its meaning.
