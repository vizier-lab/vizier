# Feature Specification: User Profile

**Feature Branch**: `108-user-profile`

**Created**: 2027-01-01

**Status**: Draft

**Input**: User description: "Everyone who uses this Vizier has a name, a short bio and an avatar of their own (a drawn Lorelei face or a photo), shown wherever they appear, with a card on hover like an agent's."

**Approved design**: [`design/mockups/user-profile.html`](../../design/mockups/user-profile.html), source in `design/mockups/user-profile/`. The "In a room" screen only illustrates later use and is not in scope.

## Where things stand today

Checked in the code on this branch:

- A person has a username, a role and a small profile holding other names and hand-typed platform ids. There is no display name, bio, notes or chosen avatar.
- People are drawn with an avatar generated from their username.
- An agent's prompt carries its **owner's** username, other names and proven platform accounts. About anyone else who talks to it, an agent only gets the username attached to the message. Giving every agent the sender's notes is therefore new behaviour, not an extension of the owner block.
- The owner block is part of every turn of that agent, whoever is talking.
- No screen shows a person's @mention yet; the message box's @ menu is for project files and commands.
- The desktop app only connects to servers that speak at least its own API version, so a newer app never meets a server without profiles.
- The app offers no way to change a username. The user-management interface behind it does let an administrator rename anyone but the first owner.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A name and a face of my own (Priority: P1)

A person opens their profile, sets the name they go by, and draws a face or uploads a photo. From then on, people on this Vizier see that name and face wherever the person appears. Anyone who has chosen nothing already has a calm drawn face of their own.

**Why this priority**: It is the feature's core. The card and the new-user step show or change what this story creates.

**Independent Test**: Sign in as one person, change name and avatar, sign in as another and confirm the new name and face appear wherever the first person is shown.

**Acceptance Scenarios**:

1. **Given** a person who has never chosen anything, **When** any screen shows them, **Then** it shows their username and a drawn face on grey that is the same on every screen, device and visit.
2. **Given** the profile page, **When** the person types in Name or Bio, **Then** the card beside the form follows as they type and stays in view while the page scrolls.
3. **Given** the avatar editor, **When** the person presses Shuffle and then Undo, **Then** the face from before the shuffle returns.
4. **Given** the avatar editor, **When** the person changes a part or a color and saves, **Then** every place showing them uses the new face.
5. **Given** a person using a drawn face, **When** they upload a photo, crop it and save, **Then** the photo is shown everywhere; **When** they switch back to Drawn and save, **Then** the face they drew before is still there.
6. **Given** an editor with unsaved changes, **When** the person presses Cancel, Escape, the close button or outside it, **Then** nothing changes.
7. **Given** a name that is empty or only spaces, **When** saved, **Then** the username is shown instead.
8. **Given** a window too narrow for the card column, **When** the profile page opens, **Then** the card is hidden and a small face with a pencil beside Name opens the editor.

---

### User Story 2 - Agents know me (Priority: P1)

A person writes a short public bio and, separately, what agents should know about them. Every agent they talk to uses it, including agents that belong to someone else, and no other person is shown the notes.

**Why this priority**: "Write it once, and every agent knows" saves repeating oneself to each agent. It also carries the feature's main privacy obligation, so it belongs in the first slice.

**Independent Test**: Write notes, talk to an agent owned by another person and confirm the agent received them; have a second person talk to the same agent and confirm it received nothing of the first person's notes.

**Acceptance Scenarios**:

1. **Given** a person with notes, **When** they send a message to an agent someone else owns, **Then** that agent receives their name, bio and notes with the message.
2. **Given** an agent's owner with notes, **When** a different person talks to that agent, **Then** the agent receives the other person's name, bio and notes, and none of the owner's notes.
3. **Given** saved notes, **When** the person changes or clears them, **Then** the next message uses the new text, without restarting anything and without the old text being replayed from the conversation.
4. **Given** notes or a bio containing text that looks like instructions to the agent, **When** the agent receives it, **Then** it is presented as something the person wrote about themselves, and grants no permission and changes no identity.
5. **Given** a run nobody sent (scheduled task, trigger, reflection, dream), **When** it runs, **Then** it carries no one's notes.
6. **Given** a person who linked a Discord or Telegram account, **When** they message an agent from there, **Then** the agent receives the same three things; an unlinked sender gets nothing from any profile.

---

### User Story 3 - A card that says who this is (Priority: P2)

Resting the pointer on a person's face, name or mention shows a card the size and look of an agent's card: face, name, @username and role, bio, and the agents the two of you share.

**Why this priority**: It is how others read what a person set, but names and faces are already useful without it.

**Independent Test**: Give two people overlapping access to several agents and compare what each one's card shows the other.

**Acceptance Scenarios**:

1. **Given** a person with a bio, **When** another person rests on their face or name, **Then** the card shows the face, the name in the ordinary text color, @username, role and bio.
2. **Given** viewer and person can both use 1,000 agents, **When** the card opens, **Then** it shows four agent faces, those the viewer talked to last, and "1,000 agents".
3. **Given** the person can use agents the viewer cannot, **When** the viewer opens the card, **Then** neither faces nor count reflect those agents.
4. **Given** no agent in common, **When** the card opens, **Then** there is no agents row.
5. **Given** one's own card, **When** it opens, **Then** the row covers every agent one may use.
6. **Given** one's own face at the foot of the rail, **When** the pointer rests on it, **Then** one's own card appears beside the rail; **When** it is pressed, **Then** the card gives way to the menu and stays away while the menu is open.
7. **Given** a touch device, **When** a person's face or name is tapped, **Then** no card appears.

---

### User Story 4 - "This is you", once (Priority: P2)

Right after the first account is created, and at the first sign-in of someone an administrator added, the person sees their generated face and username and can change either before entering the app.

**Why this priority**: It makes people set a name and face without hunting for the profile page. The profile page covers the same need, later.

**Independent Test**: Create a new account, sign in, and confirm the step appears once; sign in again and on another device and confirm it does not.

**Acceptance Scenarios**:

1. **Given** a brand-new first account, **When** it is created, **Then** the step appears with a drawn face and the username in Name.
2. **Given** a person an administrator added, **When** they sign in for the first time, **Then** the step appears.
3. **Given** the step, **When** the person presses Continue, **Then** the face and name are saved and the app opens.
4. **Given** the step, **When** the person shuffles or customizes and then presses Skip, **Then** the generated face and the username are kept.
5. **Given** the step was finished either way, **When** the person signs in again anywhere, **Then** it does not appear.
6. **Given** an account that existed before this feature, **When** its person signs in, **Then** the step never appears.
7. **Given** the step was left unanswered (window closed), **When** the person next signs in, **Then** it appears again.

---

### User Story 5 - Getting there quickly (Priority: P3)

The menu on one's face in the rail opens the profile or the avatar editor directly.

**Why this priority**: Convenience; the profile page is already reachable from Settings.

**Independent Test**: Open the menu and use both entries.

**Acceptance Scenarios**:

1. **Given** the rail menu, **When** "Your profile" or "Change your avatar" is chosen, **Then** the profile page or the avatar editor opens.

### Edge Cases

- **Two people with the same name**, or a name copying someone else's username: allowed. The card and the Users list always show @username, and agents identify people by username and proven links, never by name.
- **Names and bios that try to disrupt layout**: line breaks, control characters and characters that reorder surrounding text are removed; long words wrap or truncate.
- **Text too long**: refused with the limit stated; nothing is silently cut.
- **Photo that is not an image, is too large, or fails to upload**: refused with a plain reason; the current avatar stays.
- **Photo that cannot be loaded** (storage unavailable): the drawn face is shown instead of a broken picture.
- **Saved face names a part this client cannot draw** (newer server, older client): the default for that part is used; the face never fails to appear.
- **Two windows editing at once**: the last save wins, field by field where only some fields were changed.
- **Two people in a group write at nearly the same time**: the answer in progress carries only the notes of whoever started it; the other person's are used when a message of theirs starts an answer.
- **Account deleted while its card or name is on screen**: history keeps the username it was written with, drawn with a generic drawn face and no card. A later account reusing that username must not have its face or card attached to the old messages. The same plain treatment applies to old messages that did not record which account sent them.
- **Messages from an unlinked platform account**: shown as today; no profile, no card.
- **Storage cleanup**: a photo in use is never treated as an unused file.
- **Connection lost while a profile changes**: screens catch up on reconnect.

## Requirements *(mandatory)*

### Functional Requirements

**Name, bio and notes**

- **FR-001**: Each account MUST have an optional display name of at most 60 characters, shown as the username when empty. It need not be unique and MUST be a single line.
- **FR-002**: The username MUST NOT be changed by this feature; it remains what people sign in with and are mentioned by.
- **FR-003**: Other names (today's aliases) MUST keep working as they do today and MUST NOT appear on the card.
- **FR-004**: Each account MUST have an optional bio of at most 120 characters, readable by everyone signed in to this Vizier and by agents.
- **FR-005**: Each account MUST have optional notes, "What agents should know about you", of at most 2,000 characters.
- **FR-006**: Only the person themselves MUST be able to set their name, bio, notes and avatar, and only they MUST be able to read their notes. No other person, administrators included, gets the notes through any screen, interface, export, share or agent tool that reads accounts.
- **FR-007**: The notes field MUST say that every agent the person talks to reads it, including agents that belong to someone else and agents in group chats, and that it is not on their card.
- **FR-008**: Limits MUST be enforced by the server, not only by the form.

**What agents receive**

- **FR-009**: When an agent answers a message from a signed-in person or a proven linked account, it MUST receive that sender's display name, username, bio and notes as they are at that moment.
- **FR-010**: An agent MUST receive notes only of the person whose message it is answering, and of no one else, its owner included: never the notes of more than one person at a time. If someone else's message joins an answer already in progress, that answer keeps only the notes of the person who started it. Helpers the agent starts to answer that message MAY receive them; a different agent it consults or delegates to does not.
- **FR-011**: Turns that no person sent (scheduled tasks, triggers, webhooks, reflections, dreams) MUST carry no notes. So MUST messages sent with a limited access key, and messages an app's page sent on the person's behalf.
- **FR-012**: Name, bio and notes MUST reach the model marked as information the person wrote about themselves, quoted so that the text cannot pose as part of the agent's own instructions. They MUST NOT change permissions, identity or who owns what.
- **FR-013**: The agent MUST be told that the notes are private to that person and not to repeat them where others read along, such as a group channel.
- **FR-014**: Notes MUST NOT become part of stored conversation history, shared snapshots, exports, logs, or diagnostics that omit message content.

**Avatar**

- **FR-015**: A person MUST be able to choose between a drawn face and an uploaded photo. The drawn face MUST be kept while a photo is in use.
- **FR-016**: The drawn face MUST be editable by hair, eyes and eyebrows, mouth, face shape and nose, extras (glasses, beard, earrings, freckles, flowers), and background, hair and skin colors, with Shuffle and undo of the last shuffle. Shuffle keeps the chosen colors.
- **FR-017**: Drawn faces MUST use DiceBear's Lorelei style, drawn by Vizier itself from the saved choices. No request to DiceBear or any outside service is made; drawing works offline. The licence notices (drawing CC0, code MIT) MUST ship with the product.
- **FR-018**: The default face MUST be derived from the account, never change for that account (a username change included), use only the calm subset of parts in the approved design, and sit on grey.
- **FR-019**: The default face MUST replace today's generated avatar for every existing and new person who has not chosen one. Agents keep their own styles.
- **FR-020**: The same saved choices MUST draw the same face on every client, and an update to Vizier MUST NOT silently change a face someone saved.

**Photo**

- **FR-021**: A photo MUST be chosen from the device and cropped to a square with the cropper agents already use. The stored picture is a still image of at most 1024×1024 and 2 MB in PNG, JPEG or WebP.
- **FR-022**: The server MUST check that an upload really is such an image, whatever its name says, and MUST keep no location or camera details from the original.
- **FR-023**: Photos MUST live in the instance's file storage (the blob store, local or remote), be readable by every signed-in person on this Vizier, and by nobody who is not signed in.
- **FR-024**: Replacing or removing a photo and deleting an account MUST delete the photo that is no longer used. An administrator MUST NOT be able to point someone's avatar at a file, and a person MUST NOT be able to use another person's private file as their own.

**Where people appear**

- **FR-025**: Wherever the app shows a person, it MUST show their current display name and avatar: the rail and phone menu, their own messages, messages from other people and proven linked accounts, the Users page, people lists and pickers for sharing and agent access, and the owner named on an agent's card. One's own messages keep the label "You".
- **FR-026**: People pickers that search by username MUST also find people by display name.
- **FR-027**: A saved change MUST show in the person's own open screens at once and in other signed-in people's open screens without a reload. No screen keeps showing a replaced photo.
- **FR-028**: The face, name and card MUST be reusable by later screens that show people (rooms in Spaces, for one) without rework. This feature adds no rooms and no person mentions in messages.

**What others can fetch**

- **FR-029**: A signed-in person MAY fetch about another: username, display name, role name, bio, avatar, and the agent summary of FR-032. Nothing else from the profile: not notes, other names or linked accounts.
- **FR-030**: Nobody who is not signed in gets any of it. Public share pages stay as they are.

**Card**

- **FR-031**: Resting on, or focusing with the keyboard, a person's face, name or mention MUST show a card with the same size and glass as an agent's: face, name in the ordinary text color, @username and role, bio, and the agent row. This includes one's own face in the rail, where the card MUST NOT show while the account menu is open. It MUST dismiss as agent cards do and MUST NOT appear on touch.
- **FR-032**: The agent row MUST cover only agents both viewer and person may use (on one's own card, all one may use): at most four faces, those the viewer talked to last, followed by the total. With none in common there is no row. The agents are not clickable.
- **FR-033**: The viewer MUST receive at most those four agents and the count, never the list, and nothing that differs according to agents the viewer may not use.

**Profile page, new-user step, menu, deletion**

- **FR-034**: The profile page MUST follow the approved design: the live card in its own column with Change avatar under it, kept in view; where there is no room, the card hidden and a small face with a pencil beside Name. Connected accounts and password stay on the page.
- **FR-035**: The "This is you" step MUST appear once per account, only for accounts created after this feature: after the first account is created (in the browser and on the desktop app's own computer) and at the first sign-in of an added person. It offers the face with Shuffle, undo and Customize, and the name prefilled with the username. Continue saves; Skip keeps the defaults; either one ends it for good. Bio and notes are not asked. The Add user form does not change.
- **FR-036**: The rail menu MUST offer "Your profile" and "Change your avatar".
- **FR-037**: Deleting an account MUST delete its name, bio, notes, other names, drawn face and photo.

**Desktop app and other servers**

- **FR-038**: In the desktop app, profiles belong to the account in view: each server, and the computer itself, has its own, and switching accounts never shows one server's names or faces for another's.
- **FR-039**: A server from before profiles MUST be refused by the newer app as any older server is today: the app names both versions and asks for the server to be updated. No screen has to work without profiles.
- **FR-040**: An older app connected to a newer server MUST keep working. A person added there sees the new-user step at their first sign-in from a client that has it.

### Key Entities

- **Account**: username, role and when it was created. Unchanged, except that it now records whether the new-user step is still due.
- **Profile** (one per account): display name, bio, notes for agents, other names, which kind of avatar is in use.
- **Drawn face**: the saved choice of each part and of the three colors. Absent until chosen, in which case the default is derived from the account.
- **Photo**: one cropped still image, at most one per account.
- **Public card**: what another person may see of an account (FR-029), composed for each viewer because the agent row depends on who looks.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A person can set a name and a face in under one minute from the rail menu, and accept the new-user step with a single press.
- **SC-002**: A saved change is visible on other signed-in people's open screens within 10 seconds.
- **SC-003**: A card appears, agent row included, within 1 second with 1,000 agents, and a list of 100 people shows their faces without noticeable delay.
- **SC-004**: In testing with people of differing access, no card, response or error ever reveals another person's notes or an agent the viewer may not use.
- **SC-005**: An agent owned by someone else uses a person's notes from their first message, without the person repeating them.
- **SC-006**: With no internet connection, every face draws and can be edited, and no request leaves the instance for it.
- **SC-007**: After updating, every existing person has a drawn face and none is shown the new-user step.

## Out of Scope

Online status, a profile banner, a time zone per person, clickable agents on the card, an administrator resetting or editing someone's profile, self sign-up, username changes, rooms and person mentions (Spaces, 109), and profiles on chat platforms (Discord and Telegram keep their own names and pictures).

## Assumptions

- Someone with direct access to the server's database or files can read notes; the privacy promise is about the product's screens and interfaces.
- An agent may repeat what it was told, or save it in its own memory, which that agent's owner can read. The field's wording ("every agent you talk to reads this, also one that belongs to someone else and in group chats") is the notice for this; FR-013 asks the agent not to, which cannot be guaranteed.
- Notes are given in group channels too, decided in review: the field says so (FR-007), and FR-013 covers the people reading along.
- "May use an agent" means the person may chat with it.
- Agents the viewer has never talked to fill the four places after those talked to, in name order.
- Bio and name reach an agent for the person it is answering and for its owner; agents do not get a directory of everyone.
- An administrator who finds an unsuitable name, bio or photo asks the person to change it, or deletes the account.
- If an administrator renames a username through the management interface, the profile and default face stay with the account.
- Depends on the existing image cropper, hover-card behaviour and agent portrait look in the component library, and on the existing file storage and access rules.
