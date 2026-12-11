# Feature Specification: Home as a Starting Page, and Simpler Agent Setup

**Feature Branch**: `080-home-and-agent-setup`

**Created**: 2026-12-12

**Status**: Draft

**Input**: User description: "metavizier is merged to master, pull and proceed to spec". The feature itself was settled beforehand in discussion and a mockup: Home becomes a quiet starting page; the first run happens on Home ([#236](https://github.com/vizier-lab/vizier/issues/236)); an agent is created either Guided (three short pages) or Custom (every setting); and Custom and an agent's Config become the same page.

## Context

Home today shows cards for the most recent agents and an activity panel. It repeats what the rail already offers and gives a person nothing to do. On a new install it shows three setup cards that send them elsewhere, and then a five-step form that asks for provider, models, addons and a prompt before they have seen anything work. Changing an agent afterwards is a third layout, with tabs, that shares neither order nor wording with the form that made it.

This feature does three things:

1. **Home is where a person starts.** What is waiting for them, what they were last doing, and a box to write in.
2. **The first run happens on Home.** Connect a provider, create an agent, and its chat opens.
3. **Setting up an agent is simpler.** Guided asks a few plain questions. Custom shows everything on one page, and that same page is where the agent is changed later.

Words used here:

- **Guided** and **Custom**: the two ways to create an agent.
- **Self-management**: letting an agent change its own addons, channels and MCP servers from a conversation. People see it as "Change its own connections".
- **Face**: the agent's picture, either drawn in one of four styles or uploaded.
- **Addon**: an optional set of tools an agent can be given. Each addon declares its own settings.
- **Dreaming**: the agent rereading the day's conversations and keeping what matters. People see it as "Learn from the day's conversations".
- **Metavizier**: the addon that lets an agent create and manage agents for the person talking to it, within what that person may do. Only people whose role includes it may add it.

Per the constitution this was mocked up and reviewed before this spec. [`mockups/home-and-agents.html`](mockups/home-and-agents.html) shows every screen and state, in light and dark, on desktop and phone. Where this text and the mockup disagree, this text wins.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - From a new install to a first conversation (Priority: P1)

A person has just installed Vizier and made their account. Home shows two steps. They pick a provider and give its key, choose Guided, answer three short pages, and the agent's chat opens by itself.

**Why this priority**: Nothing else in Vizier is worth anything to a person until this works, and it is what issue #236 asks for.

**Independent Test**: On an install with no providers and no agents, sign in and follow Home until the new agent's chat is open, without visiting any other page. Send a message.

**Acceptance Scenarios**:

1. **Given** no provider and no agent, **When** a person who may add providers and create agents opens Home, **Then** they see two steps, "Connect a model provider" and "Create your first agent", with the first one ready to fill in right there.
2. **Given** the first step, **When** they pick a provider that needs a key, **Then** they are asked for the key, and the key is checked before it is saved. A key that fails is not saved, and the reason is shown beside it.
3. **Given** the first step, **When** they pick a provider that runs on their own machine, **Then** they are told no key is needed and can connect directly.
4. **Given** a provider is already connected, **When** they open Home with no agents, **Then** the first step is shown as done and the second is ready.
5. **Given** the second step, **When** they choose Guided, **Then** three pages follow: "Who is it?", "Which model?" and "What can it do?".
6. **Given** they finish Guided, **When** they create the agent, **Then** Home says what is being prepared (with progress when something is being downloaded) and the agent's chat opens as soon as it is ready.
7. **Given** creating the agent fails, **When** Home reports it, **Then** the reason is shown and every answer is still there to correct and try again.

---

### User Story 2 - Create an agent by answering a few questions (Priority: P1)

A person who already has agents presses + and chooses Guided. They name the agent, say what it should help with, pick its model, tick what it can do, and create it.

**Why this priority**: It is the heart of the first run and the usual way to add an agent later.

**Independent Test**: With a provider connected, press +, choose Guided, complete the three pages, and check the agent exists with that name, face, prompt, model and those abilities.

**Acceptance Scenarios**:

1. **Given** a person presses +, **When** the dialog opens, **Then** it offers Guided ("Three short steps") and Custom ("Every setting").
2. **Given** "Who is it?", **When** they give a name and say what it should help with, **Then** they can continue. Example answers fill the text in one press, and the text becomes the agent's prompt.
3. **Given** "Which model?", **When** the page opens, **Then** no model is chosen for them, the provider's default is marked as such, and models that can't see pictures say so. With several providers connected they can switch between them.
4. **Given** "What can it do?", **When** the page opens, **Then** it lists in plain words: read the web, work with documents, listen and speak, draw pictures, learn from the day's conversations, change its own connections, look after your other agents, run commands. Only the first two are ticked.
5. **Given** an ability is ticked, **When** there is something worth knowing about it, **Then** one line says it: a download and its size, that it uses tokens, or that it gives full access to the machine.
6. **Given** "Draw pictures" is ticked, **When** they choose who draws, **Then** they also choose the model, with that provider's usual one filled in. A provider that isn't connected can be connected there.
7. **Given** a person who may not add Metavizier or Shell, **When** they reach this page, **Then** "Look after your other agents" or "Run commands" is not listed.
8. **Given** "Change its own connections" is ticked, **When** its line appears, **Then** addons, channels and MCP servers are ticked under it and each can be unticked, and it says that local MCP servers run commands on the machine Vizier runs on.
9. **Given** "Look after your other agents" is ticked, **When** its line appears, **Then** it carries the same warning Metavizier shows everywhere else.
10. **Given** something required is missing, **When** they press Continue or Create, **Then** they stay on the page and are told what is missing.

---

### User Story 3 - Home shows what needs me and where I left off (Priority: P1)

A returning person opens Home. They see what is waiting for them, their latest conversations whichever agent they were with, and a box to write in.

**Why this priority**: This is the request that started the work: today's Home is "pretty much useless".

**Independent Test**: With several agents, leave one question unanswered, hold two conversations with different agents, and open Home. Check the question is under "Waiting for you", the conversations under "Recent", and that writing in the box opens a new chat with the chosen agent.

**Acceptance Scenarios**:

1. **Given** an agent asked them something they haven't answered, **When** they open Home, **Then** it is listed under "Waiting for you" on one line with the agent's face and the question, and pressing it opens the conversation at that question.
2. **Given** an agent or one of its scripts is waiting for a secret, or an agent failed to start, **When** a person who can act on it opens Home, **Then** it is listed there too, and pressing it opens the place to act.
3. **Given** more than three things are waiting, **When** they open Home, **Then** three are shown and "N more" shows the rest. **Given** nothing is waiting, **Then** the section is absent.
4. **Given** they have conversations with several agents, **When** they open Home, **Then** "Recent" lists the five latest they may read, across all agents and channels. Unread ones are bold, one being worked on says "Working", and one already listed as waiting isn't repeated.
5. **Given** the box at the foot of the page, **When** they write and send, **Then** a new chat opens with the chosen agent and the message is sent. Files and voice messages work as they do in a chat.
6. **Given** the box, **When** Home opens, **Then** it is addressed to the agent they last used. The agent is changed from the control under the box, which has a search.
7. **Given** activity in the last 24 hours, **When** they look at the dots beside the greeting, **Then** there is one row per agent (the six most active) and one column per hour, a bigger dot means more turns, and what is running now stands out. Pointing at or focusing a dot says in words what it is.
8. **Given** "All N agents" is pressed, **When** the list opens, **Then** it has every agent they can use, with a search and a way back.

---

### User Story 4 - Change an agent on one page (Priority: P2)

A person opens an agent's Config. Everything is on one page in plain sections. They change the model; a bar appears saying that saving restarts the agent; they save.

**Why this priority**: People change agents less often than they chat with or create them, and today's Config works. It must come before or together with Custom, which is the same page.

**Independent Test**: Open Config for an agent, change only the face and save, then change the model and save. Check what the bar says each time, then change something and try to leave.

**Acceptance Scenarios**:

1. **Given** an agent they may edit, **When** they open Config, **Then** one page shows, in order: Who it is, Model, What it can do, Who can use it, Advanced (folded), and Delete last. There are no tabs.
2. **Given** nothing has changed, **When** they look at the page, **Then** there is no save bar. **When** they change something, **Then** it appears with Discard and Save and says whether saving restarts the agent.
3. **Given** only the face or self-management changed, **When** they save, **Then** the agent doesn't restart, and the bar said so.
4. **Given** unsaved changes, **When** they go to another page, close the window or reload, **Then** they are asked first and can keep editing.
5. **Given** "What it can do", **When** they tick listen and speak, draw pictures, learn from the day's conversations, or change its own connections, **Then** a summary of its settings appears beside it and opens the settings behind it.
6. **Given** they look for an addon, **When** they read "What it can do", **Then** a link takes them to the agent's Addons page. Addons are not listed on Config.
7. **Given** they change who can use the agent, **When** they pick a person or an access level, **Then** it is saved at once, as today, and the page says so.
8. **Given** the server refuses a change, **When** they save, **Then** the reason is shown, their changes are still on the page, and the agent keeps running as it was.

---

### User Story 5 - Create an agent with every setting (Priority: P2)

A person chooses Custom. They get the Config page for an agent that doesn't exist yet: the same sections, plus a list of addons to start with. Only a name and a model are needed.

**Why this priority**: It replaces today's five-step form and keeps its full reach, but most people will use Guided.

**Independent Test**: Choose Custom, give a name and a model only, and create. Then start in Guided, switch to Custom halfway, and check the answers came along.

**Acceptance Scenarios**:

1. **Given** Custom, **When** it opens, **Then** it shows the sections of Config in the same order with the same words, with Addons added and without Who can use it or Delete.
2. **Given** only a name and a model, **When** they press Create agent, **Then** the agent is created.
3. **Given** a name is typed, **When** the ID hasn't been edited, **Then** the ID follows the name. The page says the ID is fixed once created.
4. **Given** something is missing or wrong, **When** they press Create agent, **Then** the section holding it opens, the field is focused, and they are told what to do.
5. **Given** Guided answers, **When** they press "Switch to Custom", **Then** every answer is already filled in: name, face, prompt, model, abilities and addons.
6. **Given** the server refuses the new agent, **When** it reports why, **Then** the page comes back with everything they had entered.

---

### User Story 6 - Pick addons from a catalogue that can grow (Priority: P2)

In Custom, a person sees only the addons they have added. "Add addon" opens the whole catalogue with a search. An addon that needs settings asks for them before it is added.

**Why this priority**: More addons are coming, each with its own settings. A checkbox for each would not last.

**Independent Test**: In Custom, search the catalogue, add one addon without settings and one with a required setting left empty, then filled. Check the list, edit one, remove one, create the agent, and check its Addons page matches.

**Acceptance Scenarios**:

1. **Given** Custom, **When** it opens, **Then** HTTP and Office are already in the list, and the list holds only added addons.
2. **Given** "Add addon", **When** it is pressed, **Then** a dialog lists every addon the person may add, with a search by name and description, and marks those already added.
3. **Given** an addon with no settings and no warning, **When** they press Add, **Then** it is added and the catalogue stays open for another.
4. **Given** an addon with settings, **When** they press Set up, **Then** one form shows what the addon declares, what is needed first, and the finer settings folded under "More settings".
5. **Given** a required setting is empty, **When** they try to add it, **Then** it is not added and the form says what is missing.
6. **Given** an addon with a warning, such as Metavizier, **When** they set it up, **Then** the warning is shown and nothing is added until they confirm.
7. **Given** an added addon, **When** they press it, **Then** its settings open again and can be changed, and it can be removed from there or from the list.

---

### User Story 7 - Give an agent its face (Priority: P3)

Pressing the agent's face opens one small panel: four drawn styles, nine colors, another pattern, or a picture of their own. It is the same panel in Guided, Custom and Config.

**Why this priority**: It is pleasant and makes agents easier to tell apart, but every agent already gets a drawn face without it.

**Independent Test**: In Guided, change style and color and ask for another pattern. In Custom, upload and crop a picture and create the agent. In Config, go back to a drawn face. Check the rail each time.

**Acceptance Scenarios**:

1. **Given** a face anywhere an agent is set up, **When** it is pressed, **Then** the panel opens and changes show on the face at once.
2. **Given** another pattern was drawn, **When** they press "Back to the first", **Then** the original pattern returns.
3. **Given** a new agent that doesn't exist yet, **When** they choose a picture, **Then** they can crop it and the agent is created with it.
4. **Given** a file that isn't a usable picture, **When** they choose it, **Then** they are told, and the face stays as it was.

---

### Edge Cases

- **Can't add providers, none connected**: the person is told they can create agents once an admin connects a provider, and sees no step they can't take.
- **Can't create agents, none shared with them**: they are told to ask whoever runs this Vizier to share one.
- **Can create agents but not add providers**: anywhere a provider would be connected in passing (who draws pictures), only connected ones can be used, and the page says whom to ask.
- **Exactly one agent**: Home hides faces, the agent control under the box and "All agents", since there is nobody to tell apart. The dots stack that agent's hours into columns instead of one thin row.
- **Agents but no conversations**: "Recent" says in one line what will appear there.
- **Part of Home can't be loaded**: the rest still works. The part that failed says so quietly; the box is always usable.
- **The last used agent has failed or is gone**: the box is addressed to the most recently used agent that can answer. Agents that can't are shown as failed in the control and can't be chosen. If none can answer, the box says so and can't send.
- **Something waiting is answered elsewhere** (another window or device): it leaves "Waiting for you" without a reload. Questions an agent asks in a Discord, Telegram or WhatsApp chat are answered there and are never listed.
- **An addon or self-management can't be set after the agent was created**: the agent stays, and the person is told what is missing and can set it on the agent's Addons page.
- **Leaving Guided or Custom halfway**: pressing outside, Escape or close discards the answers, after asking once something has been entered. Nothing is saved until Create.
- **Two people edit one agent**: the last save wins, as today.
- **A person who can see Config but not change it**: the page reads as today for them, with nothing editable and no save bar.
- **An agent saved with a provider or model no longer offered**: it stays shown and chosen until the person picks another.
- **A memory search provider that has no usual model**: the model must be named before saving. Changing the provider or the model says that memory will be indexed again.
- **Old links**: links that open agent creation or a Config tab still land in the right place.

## Requirements *(mandatory)*

### Functional Requirements

**Home**

- **FR-001**: Home MUST show, for a person with at least one agent: a greeting with the last 24 hours of activity, "Waiting for you" when something is, "Recent", and a message box at the foot of the page. The agent cards and activity panel of today's Home MUST be gone.
- **FR-002**: "Waiting for you" MUST list unanswered questions put to the person, requests for a secret they may give, and failed agents they may configure. Each MUST be one line that opens the place to act. At most three MUST show (two on a phone) until the person asks for the rest.
- **FR-003**: "Recent" MUST list the person's five latest conversations across all agents and channels. It MUST NOT list scheduled runs, dreams or side chats, and MUST NOT repeat one shown as waiting.
- **FR-004**: Home MUST show a person only conversations, questions and agents they are allowed to see, enforced by the server for every client.
- **FR-005**: The message box MUST start a new conversation with the chosen agent, MUST accept the files and voice messages a chat accepts, and MUST default to the agent the person last used that can answer.
- **FR-006**: The agent MUST be chosen from a control below the box, with a search. It MUST NOT be inside the box.
- **FR-007**: Activity MUST show as dots with no frame, axis, labels or filters, one row per agent for at most six agents, and MUST be readable in words by pointer, keyboard and screen reader.
- **FR-008**: With exactly one agent, Home MUST leave out faces, the agent control and "All agents", and MUST show the agent's hours as stacked columns.
- **FR-009**: "All agents" MUST list every agent the person can use, with a search, their state, and a way back to Home.
- **FR-010**: Home MUST stay current while open: new questions, answers, replies and agent states appear without a reload.
- **FR-011**: On a phone, Home MUST remain the list of agents and apps, with "Waiting for you" above it.

**First run**

- **FR-012**: With no agents, Home MUST guide the person through connecting a provider and creating an agent without leaving Home, and MUST open the agent's chat when it is ready.
- **FR-013**: A provider's key MUST be checked before it is saved, and a failed check MUST say why and save nothing.
- **FR-014**: The first run MUST offer only steps the person is allowed to take, and otherwise say whom to ask.
- **FR-015**: While the new agent is being prepared, Home MUST say what is happening, with progress for downloads when it is known.
- **FR-016**: The first run MUST be the same in the server and desktop editions.

**Creating an agent**

- **FR-017**: Wherever a person can create an agent they MUST be offered Guided and Custom, and be able to move from Guided to Custom keeping every answer.
- **FR-018**: Guided MUST be three pages: who it is (name, face, what it should help with), which model, and what it can do. It MUST need a name, what it helps with, and a model.
- **FR-019**: Guided MUST NOT choose a model for the person.
- **FR-020**: Guided's abilities MUST be a short fixed list in plain words, with "read the web" and "work with documents" ticked at the start. It MUST NOT grow with the addon catalogue.
- **FR-021**: Abilities and addons a person's role doesn't let them add MUST NOT be offered, in Guided or in Custom, and MUST be refused by the server regardless.
- **FR-022**: An addon that carries a warning MUST show that same warning before it is added, in Guided, in Custom and on the Addons page.
- **FR-023**: Custom MUST need only a name and a model. Everything else MUST have a working default.
- **FR-024**: An agent created in the WebUI without changing its limits MUST get the same limits as one created any other way. In particular a turn MUST stop after the server's default of 60 minutes, not 10. Existing agents MUST NOT change.
- **FR-025**: Nothing MUST be saved until the person creates the agent. If creation is refused, everything they entered MUST still be there.

**One page for Custom and Config**

- **FR-026**: Custom and Config MUST be the same page: the same sections, order, fields and wording, differing only where the agent not existing yet requires it.
- **FR-027**: "What it can do" MUST hold only what belongs to the agent itself: listening and speaking, drawing pictures, learning from the day's conversations, and changing its own connections (self-management). Nothing that is an addon may appear there.
- **FR-028**: Wherever a provider is chosen its model MUST be chosen beside it: the agent's model, listening, speaking, drawing, dreaming, reading pictures and memory search. Where the provider has a usual model it MUST be filled in; where it has none, naming one MUST be required.
- **FR-029**: Every setting Config and today's creation form offer MUST still be reachable, except the memory indexer menu, which has a single choice, and those named in Assumptions.
- **FR-030**: The save bar MUST appear only when something changed and MUST say whether saving restarts the agent, in place of a second confirmation. Changing only the face or self-management MUST NOT restart it.
- **FR-031**: Leaving Config with unsaved changes MUST ask first, whether by moving within the app, reloading or closing.
- **FR-032**: A problem MUST be reported in words at the field that has it, and that field's section MUST open.
- **FR-033**: Delete MUST be the last thing on Config, and MUST ask for confirmation as today.

**Self-management**

- **FR-041**: Guided, Custom and Config MUST each offer self-management as one row under what the agent can do, in the same words. It MUST start off for every new agent.
- **FR-042**: Turning it on MUST show addons, channels and MCP servers, all allowed, each of which can be turned off on its own. Turning the last one off MUST turn self-management off. The MCP choice MUST say that local servers run commands on the machine Vizier runs on.
- **FR-043**: Only a person who may manage the agent's integrations can change self-management. In Guided and Custom it MUST NOT be offered to someone whose role doesn't allow that; in Config they MUST see it without being able to change it. The server MUST refuse it regardless.

**Addons in Custom**

- **FR-034**: Custom MUST list only the addons added so far, and offer the full catalogue in a searchable dialog.
- **FR-035**: One form MUST draw any addon's settings from what the addon declares, here and on the Addons page, so that a new addon needs no new screen.

**Face**

- **FR-036**: The same face panel MUST be used in Guided, Custom and Config, with four styles, nine colors, another pattern, back to the first pattern, and an uploaded picture with cropping.
- **FR-037**: A picture MUST be possible before the agent exists.

**Throughout**

- **FR-038**: Every dialog, panel and menu MUST have a visible close, and MUST close on Escape and on a press outside. Closing one opened from another MUST leave the outer one open.
- **FR-039**: Every screen MUST work in light and dark, on desktop and phone, and by keyboard alone.
- **FR-040**: The user documentation for creating a first agent MUST describe the new first run, Guided and Custom.

### Key Entities *(include if feature involves data)*

- **Waiting item**: something that needs the person. Which agent, what kind (question, secret, failure), one line of text, since when, and where acting on it happens. It exists only as long as the thing is unresolved; it is not stored on its own.
- **Recent conversation**: a conversation the person may read, with its agent, title, last activity, whether it is unread and whether the agent is working on it.
- **New agent draft**: the answers given in Guided or Custom before the agent exists, including its addons and face. It lives only while the person is setting the agent up.

No new information is kept about people or agents.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A person with a provider key at hand gets from signing in on an empty install to sending a first message in under 3 minutes, not counting downloads, and without leaving Home.
- **SC-002**: The first agent needs no more than three pages and four decisions (provider, name, purpose, model). Today's form has five steps.
- **SC-003**: From Home, a person resumes any of their five latest conversations or anything waiting for them in one press, and starts a new conversation by writing and sending.
- **SC-004**: Home's greeting and message box are usable within 1 second of opening, however many agents and conversations there are; the lists may follow.
- **SC-005**: In a usability check, 9 of 10 people who have never used Vizier create a working agent with Guided without help.
- **SC-006**: Every setting in Custom is found under the same heading with the same name in Config: no exceptions, apart from addons, sharing and deletion.
- **SC-007**: No unsaved change to an agent is lost without the person having been asked.
- **SC-008**: With 50 addons in the catalogue, Custom is no longer than with five, and a person finds a named addon in under 10 seconds.
- **SC-009**: Nobody sees a conversation, question or agent on Home that they couldn't open otherwise.

## Assumptions

- The mockup was reviewed with the user before this spec, including that Guided keeps its short fixed list of checkboxes. Model names, prices and the long addon catalogue in it are samples.
- The self-management switches on the agent's Addons page stay, as a second way to the same setting. There each switch applies at once, as today; in Config it is saved with Save. What an agent may do with it does not change.
- **Delivery order**: first run and Guided, then Home, then Config and Custom together. Guided stands on its own; until Custom is rebuilt, "Custom" opens today's form with the answers carried over.
- The account creation page shown on a new server stays as it is. The first run begins after it.
- The old filters on the full agent list (Mine, Running, Failed) are dropped in favor of search: failures show under "Waiting for you", and running agents say so on their row.
- Filtering activity, cost totals and turn counts are not on Home. They remain on the Usage page.
- Apps are not part of "Recent" or the box; they stay in the rail and the phone's list.
- Waiting and recent across all agents need information the server doesn't offer in one place today. Nothing new is stored for it.
- The default of 60 minutes per turn applies to new agents only; an agent already saved with 10 minutes keeps it.
- Out of scope: a ready-made guide agent, which addons come built in ([#235](https://github.com/vizier-lab/vizier/issues/235)), new addons, changes to what Metavizier may do, redesigning the Addons, Channels or MCP pages, and changing the default media models.
- Depends on the Metavizier addon and its permission and warning ([#249](https://github.com/vizier-lab/vizier/pull/249)) and agent profiles ([#244](https://github.com/vizier-lab/vizier/pull/244)), both in master.
