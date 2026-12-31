# Feature Specification: Model Collections

**Feature Branch**: `104-model-collections`

**Created**: 2026-12-29

**Status**: Draft

**Input**: User description: "Virtual models: several models behind one name, with fallback when one fails and routing by what the prompt is about, both in the first version. Virtual providers: a provider of your own, holding models picked from any provider, later used as the list of what a role may use." Later the same day: "Do the same for image models." and "If the exported agent has collections, and the importer has the permission, recreate the collections that don't exist yet."

**Builds on**: [015-provider-catalog](../015-provider-catalog/spec.md) (providers and models), [068-catalogue-sources](../068-catalogue-sources/spec.md) (prices), and [087-agent-export-import](../087-agent-export-import/spec.md) (moving an agent).

**Mockup**: [mockups/model-collections.html](mockups/model-collections.html), approved by the maintainer on 2026-12-29 (Providers, Collection, Role, Chat).

## Words used here

- **Collection**: a named set of models an administrator puts together. Everywhere a provider can be chosen, a collection can be chosen too.
- **Collection model**: one named entry in a collection. It has a **usual model**, and optionally **fallbacks** and **rules**.
- **Real model**: a model of a connected provider, as today.
- **Chat model** and **image model**: a chat model answers in words, and may be able to look at images. An image model draws or edits pictures. Every collection model is one or the other, and holds only real models of that kind.
- **Able**: a chat model is able to take a message when it can read what is attached and the chat fits in its context. An image model is able to take a request when it accepts as many reference images as the request has.

## User Scenarios & Testing *(mandatory)*

All seven stories belong to the first version. The order is the order to build them in.

### User Story 1 - Put chosen models under one name (Priority: P1)

An administrator makes a collection called "Team models", adds "Everyday", "Deep work" and "Quick", and picks a real model for each from any connected provider. People then choose "Everyday" for an agent or a chat just as they choose any model today.

**Why this priority**: Everything else rests on it, and it is useful alone: the model behind "Everyday" can be changed in one place.

**Independent Test**: Make a collection with one model, choose it for an agent, and get a reply. Change the real model behind it; the next reply comes from the new one without touching the agent.

**Acceptance Scenarios**:

1. **Given** two connected providers, **When** an administrator makes a collection with a model from each and saves, **Then** the collection appears beside the providers wherever a chat model is chosen, listing only its own models.
2. **Given** an agent using "Everyday", **When** the administrator changes its usual model, **Then** the agent's next reply uses the new one and the reply being written is not disturbed.
3. **Given** an agent using "Everyday", **When** the collection or the model is renamed, **Then** the agent keeps using it under the new name.
4. **Given** a collection used by five agents, **When** the administrator deletes it, **Then** they are first told that five agents need another model.
5. **Given** a person who may not manage providers, **When** they open the settings, **Then** they cannot make, change or delete a collection.

---

### User Story 2 - Keep answering when a model fails (Priority: P1)

The provider behind "Everyday" goes down or its key stops working. The person still gets a reply, from the next model in the list.

**Why this priority**: Today a failing provider means no answer at all.

**Independent Test**: Give a collection model a usual model that always fails and a fallback that works. Send a message and get the fallback's reply; send another at once and see that the failing model is not tried.

**Acceptance Scenarios**:

1. **Given** a usual model and two fallbacks, **When** the usual model is unavailable, over its limit, has a rejected key or has no credit left, **Then** the fallbacks are tried in order until one answers.
2. **Given** a model that failed a moment ago, **When** the next message arrives, **Then** that model is passed over without waiting for it, and it is tried again once its pause ends.
3. **Given** every model is paused, **When** a message arrives, **Then** they are tried in order anyway.
4. **Given** a fallback that cannot read images, **When** the message has an image, **Then** that fallback is skipped.
5. **Given** a reply that has already used tools, **When** its model fails, **Then** the next model continues from the work done and no finished tool call runs again.
6. **Given** every able model fails, **When** the last one does, **Then** the person sees one error that names the models tried and why each failed.
7. **Given** the person stops the reply, **When** a model is being tried, **Then** no other model is tried.

---

### User Story 3 - Send each message to the model that suits it (Priority: P1)

An administrator adds rules to "Everyday": messages about writing or reviewing code go to a stronger model, messages with images to one that reads them well. Everything else goes to the usual model.

**Why this priority**: Routing by content is part of the first version by decision, not a later addition.

**Independent Test**: With one rule about code and one about images, send a code question, an image and small talk. Each is answered by the expected model.

**Acceptance Scenarios**:

1. **Given** a rule "the message is about writing or reviewing code", **When** someone asks for a code review, **Then** the rule's model answers.
2. **Given** two rules that both fit, **When** a message arrives, **Then** the first in the list wins.
3. **Given** a code question answered by the rule's model, **When** the person writes "ok, go on", **Then** the same model answers.
4. **Given** the reader is unsure, fails or is too slow, **When** a message arrives, **Then** the usual model answers and the person sees no error.
5. **Given** a rule that fits but whose model is not able to take the message, **When** it is checked, **Then** the rule is passed over and the next one is checked.
6. **Given** a rule's model that fails or is paused, **When** its rule fits, **Then** the usual model and its fallbacks are tried in order.
7. **Given** a message whose rule was chosen, **When** the reply takes many steps, **Then** the model does not change between steps unless it fails.
8. **Given** a collection model with only image and long-chat rules, **When** a message arrives, **Then** no extra model call is made to choose.

---

### User Story 4 - Limit what a role can use (Priority: P2)

An administrator sets the Member role to "Only these" and turns on "Team models". Members choose from that collection only, and agents of theirs that use something else stop until their model is changed.

**Why this priority**: It is the reason for collections in shared installs, and it needs collections to exist first.

**Independent Test**: Limit a role to one collection. A person with it sees only that collection, cannot set another model by any route, and their agent on another model refuses to run until it is changed.

**Acceptance Scenarios**:

1. **Given** a role limited to one collection, **When** a person holding it opens any model picker, **Then** they see that collection and nothing else.
2. **Given** the same role, **When** the person sets another model without the picker, **Then** it is refused with the reason.
3. **Given** a member's agent on a model outside the list, **When** the administrator is about to save the limit, **Then** they see which agents will stop, and which of each agent's work, before they save.
4. **Given** the limit is saved while that agent is replying, **When** the reply ends, **Then** it was finished normally, and the next message is refused with the reason and a way to choose another model.
5. **Given** an agent whose chat model is allowed and whose learning model is not, **When** the limit is saved, **Then** chat goes on and only learning stops.
6. **Given** an agent shared by an owner whose role allows its model, **When** a person with a stricter role chats with it, **Then** it answers.
7. **Given** that same person, **When** they pick a different model for the chat, **Then** only the models their own role allows are offered and accepted.
8. **Given** an allowed collection whose models come from a provider that is not allowed, **When** a member uses it, **Then** all of it works, fallbacks and rules included, and the provider's other models stay unavailable.
9. **Given** a stopped agent, **When** its model is changed to an allowed one, or the role allows its model again, **Then** it runs again with nothing else to do.

---

### User Story 5 - See which model answered (Priority: P3)

When a rule or a fallback decided the model, the reply says quietly which one answered and why. Usage and cost count the real model.

**Why this priority**: It explains surprises and keeps costs honest, but replies work without it.

**Independent Test**: Trigger a rule and a fallback, then reload the chat. Both replies still show who answered and why, and usage shows the real models.

**Acceptance Scenarios**:

1. **Given** a fallback answered, **When** the person reads the reply, **Then** it says which model answered, with the reason available.
2. **Given** the usual model answered, **When** the person reads the reply, **Then** nothing extra is shown.
3. **Given** a rule read by a small model, **When** an administrator opens usage, **Then** the reader's own use is counted too, under its real model.

### User Story 6 - Make pictures through a collection (Priority: P3)

An administrator adds an image model called "Pictures" to "Team models": a usual image model, a fallback, and a rule that sends logos and posters to one that draws text well. An agent set to draw with "Pictures" keeps drawing when a provider is down.

**Why this priority**: It reuses everything before it, for the other kind of model people choose by hand today.

**Independent Test**: Give an agent an image collection model whose usual model always fails. Ask for a picture and get one from the fallback, saved once, with its cost under the model that drew it.

**Acceptance Scenarios**:

1. **Given** a collection with chat and image models, **When** someone chooses an agent's chat model, **Then** only the chat models are listed; **When** they choose who draws, **Then** only the image models are.
2. **Given** the usual image model is unavailable, over its limit, has a rejected key or has no credit left, **When** the agent draws, **Then** the fallbacks are tried in order and one picture is saved.
3. **Given** a rule "the picture is about logos or posters with text", **When** the agent asks for a logo, **Then** the rule's model draws it.
4. **Given** a rule "reference images are given", **When** the agent edits a picture, **Then** the rule's model does it.
5. **Given** a fallback that takes no reference images, **When** the agent edits a picture, **Then** that fallback is skipped, and the references are never left out silently.
6. **Given** an image model refuses the request because of its content, **When** it answers so, **Then** no other model is tried and the agent is told.
7. **Given** a role that does not allow the image model an agent draws with, **When** the agent tries to draw, **Then** it is refused with the reason, and the agent's chat goes on.

### User Story 7 - Take collections along with an agent (Priority: P3)

An administrator exports Nancy, who uses "Everyday" from "Team models", and imports her on another install. That install has no "Team models", so it is made there with everything in it, and Nancy uses it at once.

**Why this priority**: Without it an agent still moves, but someone has to rebuild the collection by hand.

**Independent Test**: Export an agent that uses a collection. Import it on an install without that collection as someone who may manage providers: the collection is there and the agent answers through it. Import it again: nothing new is made, and the second agent uses the same collection.

**Acceptance Scenarios**:

1. **Given** a file whose agent uses a collection this install does not have, **When** a person who may manage providers imports it, **Then** the page says before Create which collection will be made and what is in it, and Create makes it.
2. **Given** an install that already has a collection of that name with that model, **When** the agent is imported by anyone whose role allows it, **Then** the agent uses the one that is here, and it is not changed.
3. **Given** a person who may not manage providers, and no such collection, **When** they import the agent, **Then** nothing is made, and they are told why and asked to choose another model.
4. **Given** a collection with models from providers that are not connected here, **When** it is made, **Then** they stay in it, marked as not connected, and work once the provider is connected.
5. **Given** the person chooses other models for everything that used the collection, **When** they press Create, **Then** the collection is not made.
6. **Given** an import that fails, **When** it is undone, **Then** a collection it made is gone too.

### Edge Cases

- **A provider in a collection is disconnected**: its models are marked as not connected in the collection and skipped. If none is left, the collection model fails with a reason that says so.
- **A model disappears from its provider**: treated as a failure, so the next one is tried.
- **A model is removed from a collection, or the collection is deleted, while agents use it**: the work that used it stops as in story 4, with "no longer exists" as the reason. No other model is chosen for them.
- **No model is able to take the message**: images are replaced by a note, as today, and the usual model answers. A chat too long for every model is shortened as today.
- **A rule that can never apply**, such as "images are attached" with a model that cannot read them: the editor says so.
- **A follow-up when the earlier model has since been removed**: the message is judged afresh.
- **The first message of a chat is "ok, go on"**: there is no earlier model, so the usual model answers.
- **A message is added to a running reply**: it is answered by the model already chosen, or by the next able model if that one cannot take it.
- **An agent changes owner, or its owner changes role**: the new role's limit applies from the next run.
- **A role that allows nothing**: its people cannot choose a model, and the role page says so.
- **A size the next image model does not understand**, such as "2K": that model draws at its own default size.
- **No image model takes the reference images**: the agent is told so and nothing is drawn.
- **A provider answers too late**: the picture it may still make is not used, though the provider may charge for it.
- **The collection here has the same name but not the model the agent needs**: it is not changed. The person is told and chooses a model.
- **The collection was renamed here after an earlier import**: it is no longer recognized, so a new one is made under the name in the file.
- **None of the models an imported agent's chat would use is connected**: as with any model that is not connected, the person connects a provider or chooses another model before Create.
- **The importer may manage providers, but their role allows only some**: a new collection would not be allowed for the agent, so it is not made, and they choose a model.
- **An agent used a collection that no longer exists when it was exported**: there is nothing to take along; the person chooses a model on import.

## Requirements *(mandatory)*

### Functional Requirements

**Collections**

- **FR-001**: People who may manage providers MUST be able to create, rename, change and delete collections. Nobody else may.
- **FR-002**: A collection model MUST have a name unique in its collection, one usual model, and any number of ordered fallbacks and ordered rules. A real model appears at most once among the usual model and fallbacks.
- **FR-003**: A collection model MUST be either for chat or for images, chosen when it is made, and MUST hold only real models of that kind. It never holds another collection, or speech or embedding models. One collection may have both kinds.
- **FR-004**: A collection MUST be offered wherever a chat model is chosen today: an agent's own model, its models for learning, scheduled tasks and triggers, the models that look at images and sort a trigger's events, and the model of a chat. Its image models MUST be offered where the model an agent draws with is chosen. Each place lists only its own kind.
- **FR-005**: Renaming a collection or a collection model MUST NOT affect who uses it.
- **FR-006**: A saved change MUST apply from the next message. Replies in progress finish as they started.
- **FR-007**: Before a collection, or a model in it, that agents use is deleted, the administrator MUST be told how many agents need another model.

**Fallback**

- **FR-008**: When a model is unavailable, too slow to respond, over its limit, no longer exists, or has a rejected key or no credit, the next able model MUST be tried, after the retries made today where a retry can help.
- **FR-009**: A refusal by the model to answer, a stopped reply, and a reply out of time MUST NOT cause a fallback.
- **FR-010**: The order is: the model a rule chose, if any, then the usual model, then the fallbacks. Each is tried at most once per failure, and those not able are skipped.
- **FR-011**: The reply's existing time limit MUST cover all attempts together, and one unresponsive model MUST NOT use up all of it while another is left to try.
- **FR-012**: When a model fails partway, the next MUST continue from the finished steps without repeating them, and unfinished text of the failed step MUST NOT remain in the reply. The rest of the reply stays on the new model.
- **FR-013**: A model that failed this way MUST be paused for 5 minutes for all collection models. A paused model is passed over; if every able model is paused, they are tried in order anyway.
- **FR-014**: Changing the provider's credentials MUST end the pause of its models. Pauses need not outlive a restart.
- **FR-015**: A pause MUST NOT affect people who chose that real model directly.

**Rules**

- **FR-016**: For chat, three conditions MUST be available: the message is about a topic written in plain words; images are attached to the message; the chat has passed 200,000 tokens or no longer fits the usual model. Each rule names one real model.
- **FR-017**: Rules MUST be checked in order and the first that fits, and whose model is able, wins. If none does, the usual model is used.
- **FR-018**: Topic rules MUST be judged by a reader model the administrator chooses, from the message and a few messages before it. The reader is asked at most once per message, and only when the outcome depends on it.
- **FR-019**: When the reader judges a message to be a follow-up, the choice made for the message before it MUST be kept. A collection model without topic rules judges every message afresh.
- **FR-020**: If the reader is unsure, fails, or takes longer than 5 seconds, the usual model MUST be used.
- **FR-021**: The choice MUST be made once per message and kept until the reply ends, except for a failure (FR-012).
- **FR-022**: For scheduled tasks and triggers the task's text counts as the message. Work without a message, such as reflections, dreams, shortening a chat, looking at an image for a tool and sorting a trigger's events, MUST use the usual model and its fallbacks only.
- **FR-023**: A long-chat rule MUST be able to take effect: between replies, a chat is not shortened while it still fits the model of that rule. A reply that outgrows the model writing it shortens the chat as today.
- **FR-024**: A chosen thinking level MUST carry over to whichever model answers, as the nearest level it offers.
- **FR-025**: The editor MUST say when a fallback or a rule's model will be skipped, and for what.

**Roles**

- **FR-026**: A role MUST allow either every provider, including ones added later, or only the collections and providers turned on. Existing and new roles start with every provider. System roles always have every provider.
- **FR-027**: An agent's own models, including those for learning, scheduled tasks and triggers, MUST follow the role of the agent's owner, whoever is chatting or editing. An agent without an owner is not limited.
- **FR-028**: A model chosen for a chat MUST follow the role of the person who chose it. When that person is not known, the owner's role applies.
- **FR-029**: The limit MUST hold for every way of setting a model and MUST be checked again when work starts.
- **FR-030**: Work whose model is not allowed MUST stop until the model is changed or allowed again. Other work of the same agent goes on, and a reply in progress is finished.
- **FR-031**: Every refusal MUST say which model is not allowed. People who may change the agent get a way to choose another; others are told to ask its owner. A chat platform gets a short message, and a scheduled or triggered run is recorded as failed with the reason.
- **FR-032**: Before saving a limit, the administrator MUST see which agents will stop and which of their work. Afterwards the role page lists those that are stopped.
- **FR-033**: Allowing a collection MUST allow everything in it, reader, fallbacks and rules included, and nothing else of the providers behind it.
- **FR-034**: Limits cover every setting that takes a chat model, including the one that looks at images and the one that sorts a trigger's events; both follow the owner's role and may use a collection. They cover the model an agent draws with in the same way. Speech and embedding models are chosen as today.

**Seeing it**

- **FR-035**: A reply answered through a rule or a fallback MUST show the real model and the reason, also after a reload. One by the usual model shows nothing extra.
- **FR-036**: Usage and cost MUST be recorded under the real model that did the work, for each attempt that used any, and for the reader.

**Images**

- **FR-037**: FR-008 to FR-015 MUST hold for image models, with these differences: a call is tried once per model, as today; the time limit is that of the tool call; and a request refused for its content never goes to another model.
- **FR-038**: For images, two conditions MUST be available: the picture asked for is about a topic written in plain words; reference images are given. The topic is judged by the reader from the request alone, and nothing is carried over from an earlier picture. FR-017, FR-018 and FR-020 hold.
- **FR-039**: A model that takes fewer reference images than given MUST be skipped where that is known. References MUST NOT be dropped to make a model able.
- **FR-040**: One request MUST save at most one picture, however many models were tried.
- **FR-041**: The result the agent gets MUST name the real model and the reason when a rule or a fallback decided it. The agent's step in the chat shows it with the rest of the result.

**Moving an agent**

- **FR-042**: An exported agent MUST carry every collection used by what is in the file, whole: names, kinds, usual models, fallbacks, rules and readers. It MUST NOT carry keys, the collection's identity on its install, or the roles that allow it. The export's review MUST name the collections that go along.
- **FR-043**: On import, a collection here with the same name, regardless of case, that has a model of the same name and kind MUST be used as it is. An import MUST NOT change or add to an existing collection.
- **FR-044**: When no collection here has that name, it MUST be made from the file if the person may manage providers, their role would allow it, and something in the new agent still uses it. Otherwise the person MUST be told why and choose another model.
- **FR-045**: Before Create, the person MUST see which collections will be made, with their models and which of those are not connected here, and which existing ones will be used. A dry run from the command line MUST report the same.
- **FR-046**: A new collection MUST follow the rules of FR-002 and FR-003, except that its models need not be connected. It MUST NOT be added to any role's limit. It is part of the import's all or nothing.

### Key Entities

- **Collection**: a name and an ordered list of collection models. Its identity does not change when it is renamed.
- **Collection model**: a name, its kind (chat or image), a usual model, ordered fallbacks, ordered rules, and a reader when a rule needs one.
- **Rule**: a condition, its topic when it has one, and the real model to use.
- **Pause**: a real model that failed recently and when it may be tried again.
- **Role limit**: every provider, or a list of collections and providers. Belongs to a role.
- **Answer record**: which real model wrote a reply, and whether a rule or a fallback led to it, with the reason. Belongs to the reply.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An administrator can make a collection with a fallback and a rule, and have an agent answer through it, in under 3 minutes.
- **SC-002**: With the usual model down and a working fallback, 100% of test messages get a reply, and none is lost or answered twice.
- **SC-003**: While a failed model is paused, replies start no more than 1 second later than if the fallback had been chosen directly.
- **SC-004**: On an agreed set of 50 messages with clear topics, at least 90% go to the intended model, and unclear ones go to the usual model.
- **SC-005**: Choosing by topic adds at most 5 seconds to a reply in the worst case. Without topic rules there is no noticeable delay.
- **SC-006**: No route lets a person with a limited role run a model outside it, checked for every place a model can be set and every kind of work.
- **SC-007**: No agent stops because of a role change without having been shown to the administrator first, apart from agents changed after that list was shown.
- **SC-008**: Agents and roles that use no collection and no limit behave exactly as before the update.
- **SC-009**: The cost shown for a reply equals the cost of the real models that worked on it, the reader included.
- **SC-010**: With the usual image model down and a working fallback, 100% of test requests give exactly one saved picture, with its cost under the model that drew it.
- **SC-011**: An agent that uses a collection, moved to an install with the same providers connected and imported by an administrator, answers through that collection with nothing set up by hand.

## Assumptions

Decided with the maintainer on 2026-12-29:

- The name is "Collections". "Custom provider" already means a server address of one's own.
- Fallback and routing are both in the first version.
- An agent on a model its role no longer allows stops until it is changed. The owner's role decides.
- A model that just failed is paused for a few minutes.
- A rule whose model cannot take the message is passed over and the next one is checked.

Defaults chosen here, open to change in clarification:

- The pause is 5 minutes, the reader's limit 5 seconds, and the long-chat mark 200,000 tokens. None is a setting.
- When an install runs on several machines, each may keep its own pauses.
- "Image models" was read as models that draw. Models that look at images are chat models and were already covered.
- Collections are recognized by name when an agent is moved, and a whole collection travels, so a second agent from the same install finds what it needs. Anyone who may export an agent can therefore read what its collections hold: model names and rule topics, never keys.
- A stopped agent shows its state where it is used; no new kind of notification is added.

Out of scope: collections for embedding or speech models; collections inside collections; collections made by people who may not manage providers; spending limits; choosing by price or speed; checking the quality of an answer to try another model; exporting a collection without an agent; updating an existing collection from a file.
