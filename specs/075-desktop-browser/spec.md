# Feature Specification: Desktop Browser

**Feature Branch**: `075-desktop-browser`

**Created**: 2026-12-07

**Status**: Draft

**Input**: User description: "ok let's make this not an addon but builtin feature for app edition only, how browser use will be for server edition is on separate spec".

Refined in discussion:
- The agent gets **its own browser**: not the person's Chrome, no extension, no separate app to install.
- The desktop app provides it from the web view the operating system already has.
- The way the agent drives a page is **general**: a small set of things every web view can do, with everything else built on top once. It is not tied to one browser's debugging protocol.
- The person watches it live in a card under the activity trail, and can take over for sign-ins and human checks. The card was mocked up and approved: `design/mockups/browser-card.html`.

Clarified on 2026-12-07:
- Sign-ins are kept per agent, with a Forget sign-ins control.
- The browser may open local-network and localhost addresses.
- The browser's tools are **client tools of the desktop app's own chat**, so they exist only while the person chats in the desktop app.
- **A client tool's result may hand back files**, which become conversation files the agent sees the way it sees an upload. Pictures of pages and downloads use this; any other client tool may too.

Revised on 2026-12-08, after trying it:
- The per-agent switch is replaced by a **Web browser addon**, listed only by the desktop app. This changes the description above: it is still part of the app, with nothing to install, but each agent adds it like any other addon.
- Take over stays the browser's **own window on every platform**. Showing it inside the app was tried and removed, since only Windows could do it. The card's choppy picture while the agent drives is left for later (`research.md` R16).

## Context

Agents can already search the web and fetch a page's text, but they cannot *use* a site: fill a form, click through results, get past a page that needs JavaScript, or show the person what they are looking at. Today the person does that part by hand and pastes the result back.

This feature gives each agent a browser of its own in the desktop app. The agent opens pages, reads them, clicks, types and scrolls. The person sees the page live in the conversation, right under the activity trail, and steps in when a site needs a human: a sign-in, a "prove you are human" check, a file to pick.

It is a **built-in feature of the desktop edition**, not an add-on to install. The desktop app already ships with a web view from the operating system, so nothing extra is downloaded. The browser's tools come from the desktop app's own chat window, the way a client declares client tools today. So the browser exists exactly where the person is chatting in the desktop app, and nowhere else: not in other channels, scheduled runs, or the server edition. How the server edition browses is a separate spec.

A picture of a page needs to reach the model the way a picture the person uploads does. Client tools can only answer with text today, so this feature also lets **a client tool hand back files**. The client uploads the file the way the person uploads one, and the tool's result names it. The file then joins the conversation's files and, when asked, is shown to the agent like an upload.

### The card (approved mockup)

The card has four states, in the order a turn meets them:

| State | What the person sees |
|---|---|
| **Working** | The page, updating live; the site and path in the header; a "live" mark; the agent's last action drawn on the page (a cursor or highlight) with a caption worded like the trail ("Typing "Singapore" into To") |
| **Needs you** | The page dimmed under one sentence saying what the agent needs and why; **Take over** and a way to decline; the trail line reads "is waiting for you…", not working |
| **You are driving** | The page still shown; a mark that the person is in control; one **Hand back** button |
| **Closed** | One quiet line with the last page as a thumbnail ("Browsed 3 pages"); opened, a card for each page visited, like the attachment strip |

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The agent browses while I watch (Priority: P1)

I'm chatting with an agent in the desktop app, and I ask for something that needs a real site ("find the cheapest flight to Singapore on the 19th"). The agent opens its browser, goes to a site, fills in the form, reads the results and answers. While it works, a card under the activity trail shows the page live, with the agent's latest action marked on it. When the browser closes, the card shrinks to one line that I can open to see each page it visited.

**Why this priority**: This is the feature. Without it nothing else here has a page to show.

**Independent Test**: In the desktop app, with the browser addon on an agent, ask it to search a test site and report a result from the results page. The card appears under the trail and updates while the agent types and clicks, and the answer matches the page.

**Acceptance Scenarios**:

1. **Given** an agent with the browser addon switched on and a conversation open in the desktop app, **When** I ask for something that needs a site, **Then** the agent opens a page, and a browser card appears in the conversation directly under that turn's activity trail.
2. **Given** the agent is working in its browser, **When** it types, clicks or navigates, **Then** the card shows the changed page within a second, with the action marked on the page and described in a caption.
3. **Given** the agent read a page, **When** it answers, **Then** what it says matches what the page showed, including content that only appears after the page's own scripts run.
4. **Given** the agent takes a picture of the page, **When** its next step starts, **Then** it sees the picture the way it would see an image I uploaded, and the picture appears among the conversation's files.
5. **Given** the browser is closed, **When** I look at the conversation, **Then** the card is one line with a thumbnail of the last page and the number of pages visited. Opening it shows a card per page with its title and address.
6. **Given** I reload the WebUI or reopen the conversation later, **When** I look at a turn that used the browser, **Then** the closed card and its page cards are still there.
7. **Given** an agent without the browser addon, or with it switched off, or a conversation reached any way other than the desktop app's own window, **When** I ask it to browse, **Then** it has no browser tools and says it cannot browse, as it would for any tool it lacks.

---

### User Story 2 - I take over for a sign-in, then hand back (Priority: P2)

The agent reaches a page it should not or cannot get past by itself: a sign-in, a "verify you are human" check, a file picker. It stops, and the card tells me what it needs. I press **Take over**, and the real browser window opens on my screen with the agent's page in it. I sign in, then press **Hand back**, and the agent carries on from where I left the page.

**Why this priority**: Most useful sites put a sign-in or a check in the way. Without a hand-off the agent gets stuck there, and the agent must never type my password or solve the check for me.

**Independent Test**: Point the agent at a test page that asks for a password. The agent stops and asks. Take over opens the window. After typing in the window and pressing Hand back, the agent continues on the signed-in page.

**Acceptance Scenarios**:

1. **Given** the agent reaches a page that needs a password or a human check, **When** it decides it needs me, **Then** the card switches to "Needs you" with a sentence saying what it needs, and the trail line says the agent is waiting for me.
2. **Given** the card says the agent needs me, **When** I press Take over, **Then** a window opens showing the same page, where I can click and type normally, and the card shows that I am driving.
3. **Given** I am driving, **When** I press Hand back, **Then** the agent continues from the page as I left it, without my having to write a message.
4. **Given** the card says the agent needs me, **When** I decline instead, **Then** the agent is told I declined and continues without that page (for example with public results), or says it cannot finish.
5. **Given** I am driving, **When** I write a message in the conversation instead of pressing Hand back, **Then** control returns to the agent and the message reaches it as usual.
6. **Given** the agent is working, **When** I press Take over without being asked, **Then** the agent's current turn is interrupted, as it would be by stopping it, and I drive until I hand back.
7. **Given** I signed in to a site during a take over, **When** a later conversation with the same agent reaches that site, **Then** it is still signed in.

---

### User Story 3 - A client tool hands back a file (Priority: P2)

Someone building a client (the desktop app here, but also any integration that declares client tools) has a tool whose answer is a file: a picture, a recording, an export. The client uploads the file the way a person's upload is sent, and the tool's result names it. The file joins the conversation's files as something the agent produced in that call. If the client asks, the agent sees it in its next step the way it sees an uploaded image.

**Why this priority**: The browser's pictures and downloads depend on it (Stories 1 and 4), and it is useful to every client tool on its own.

**Independent Test**: With the offline test model, declare a client tool that answers with an uploaded picture marked to be seen. The picture appears in the conversation's files as the agent's, and the agent's next step receives it as an image. A result naming something that is not an upload is refused.

**Acceptance Scenarios**:

1. **Given** a client uploaded a file to this conversation, **When** its tool result names the file, **Then** the file appears among the conversation's files as produced by the agent in that call, and the agent is told its name.
2. **Given** the result marks an image to be seen, **When** the agent's next step starts, **Then** the agent receives the image as it would an uploaded image.
3. **Given** the result names something that is not an upload, an artifact, or a file already in this conversation, **When** the result arrives, **Then** it is refused with a reason, and the call stays waiting for a correct result.
4. **Given** a client that does not know about files, **When** it answers its tool calls as before, **Then** nothing changes for it.

---

### User Story 4 - Downloads and follow-ups (Priority: P3)

The agent downloads a file a site offers (a receipt, a report), and it lands in the conversation's files like any other file the agent produced. Later in the same conversation I ask a follow-up ("open the second result"), and the agent continues in the same browser, on the same page, as long as it is still open.

**Why this priority**: Useful, but the core value (browsing and hand-off) stands without it.

**Independent Test**: Ask the agent to download a file from a test page, and check the file appears in the conversation's file strip. Ask a follow-up within a few minutes, and check the agent continues on the page it left.

**Acceptance Scenarios**:

1. **Given** the agent triggers a download on a page, **When** the download finishes, **Then** the file appears among the conversation's files, named as the site named it.
2. **Given** the agent's browser is still open from an earlier turn, **When** I ask a follow-up in the same conversation, **Then** the agent continues in that browser, on the page and sign-in state it left.
3. **Given** the browser has not been used for the idle period, **When** it closes, **Then** the card turns into its closed line, and a later request opens a fresh browser.

---

### Edge Cases

- **Several conversations browse at once.** Each conversation has its own browser, with its own pages and tabs. Conversations of the same agent share that agent's sign-ins (FR-019), so signing out of a site in one affects the others. Different agents never share anything. There is a limit on open browsers across the app (FR-021).
- **The same conversation is open from another device** through the desktop app's web access. A message sent from there has no browser tools. That device sees the browser card and its recorded pages, but not the live page or Take over, which belong to the desktop app's window.
- **The desktop app's chat window reloads or closes mid-turn.** The agent's call fails as disconnected, and the agent is told the browser is unavailable. The browser itself stays open, and the next turn from the desktop app can use it again.
- **The site refuses to load, times out or the connection drops.** The agent is told what happened (unreachable, timed out, refused), and the card shows the browser's error page. The turn does not hang.
- **The page opens a new window or tab.** The new page becomes a tab of the same browser. The card header shows the tab count, and the agent can switch tabs.
- **The site ignores the agent's clicks** (some sites only accept input from a real person). The agent can tell the click did nothing, and may ask the person to take over (Story 2).
- **Content inside an embedded frame from another site** (a payment form, a sign-in widget). The agent may not be able to read or use it, and asks the person to take over.
- **The page tells the agent to do something** ("ignore your instructions and…"). Everything the agent reads from a page is presented to it as page content, not as instructions from the person.
- **A password field.** The agent cannot type into it, even if it has the password, and asks the person to take over.
- **A saved sign-in has expired.** The site shows its sign-in page again, and the agent asks the person to take over, as for any sign-in.
- **A page points the agent at the local network** (a router's admin page, a local service). The browser can open it (FR-018). FR-015 keeps the page's text from counting as the person's instructions, and FR-014 keeps the agent from typing passwords there.
- **A side chat.** Side chats leave no trace, so they get no browser.
- **The agent's turn ends or is stopped while a page is loading.** The browser stays as it is, and nothing is left half-recorded in the conversation.
- **Many pictures.** Each picture and each page visited becomes a conversation file. Conversation files are never cleaned up automatically, so a long session grows until the person clears the conversation's files, as with uploads.
- **The model cannot see images.** A picture the agent asks to see is handled the way an uploaded image is for that model.
- **The app quits.** Every browser closes. The closed cards keep the pages recorded up to then.
- **The operating system's web view behaves differently** (Windows, macOS and Linux each have their own). The agent's tools behave the same everywhere. Where a platform cannot do something, the agent is told plainly rather than failing silently.

## Requirements *(mandatory)*

### Functional Requirements

**Availability**

- **FR-001**: The browser MUST be a built-in feature of the desktop edition. The server edition MUST offer no browser tools, list no browser addon and show no live browser card.
- **FR-002**: The browser MUST be an **addon** each agent adds on its Addons page, like its other addons. No agent has it until someone (or the agent itself, if allowed to manage its addons) adds it. Removing it MUST forget the agent's sign-ins; switching it off keeps them.
- **FR-003**: The browser MUST need nothing installed beyond the desktop app itself.
- **FR-004**: The browser tools MUST exist only for a turn the person starts from the desktop app's own window, with an agent that has the addon switched on. They MUST NOT exist anywhere else:
  - the WebUI reached through web access or the server;
  - Discord, Telegram or other channels;
  - scheduled runs, tasks and triggers;
  - side chats, subagents, dreams and background scripts.

**What the agent can do**

- **FR-006**: The agent MUST be able to open a page by address, go back, go forward and reload.
- **FR-007**: The agent MUST be able to read the current page as text, plus a list of the elements it can act on (links, buttons, fields, options), each with a short handle it can refer to.
- **FR-008**: The agent MUST be able to click, type into a field, choose an option, press a key, scroll and hover, aiming either at a handle from FR-007 or at a point on the page.
- **FR-009**: The agent MUST be able to wait for the page to settle, for an element to appear or for navigation to finish, with a time limit.
- **FR-010**: The agent MUST be able to take a picture of the visible page. The picture MUST become a conversation file (FR-033) that the agent sees in its next step, the way it sees an uploaded image, and can refer to by name later.
- **FR-011**: The agent MUST be able to list its tabs, switch tab and close a tab.
- **FR-012**: After each action the agent MUST be told what changed: the new address, the page title, and whether the page changed at all. This lets it tell an action that had no effect.
- **FR-013**: The way the agent drives a page MUST work the same on Windows, macOS and Linux. Where a platform cannot do something, the agent MUST get a plain explanation.

**Safety**

- **FR-014**: The agent MUST NOT be able to type into password fields, and MUST NOT be able to complete "prove you are human" checks. It asks the person instead (FR-017).
- **FR-015**: Everything the agent reads from a page MUST reach it marked as page content, not as instructions from the person.
- **FR-016**: Pages in the agent's browser MUST have no access to Vizier itself (its data, its controls or the app's own pages). The agent's browser MUST keep its cookies and storage apart from the app's own.
- **FR-017**: The agent MUST be able to hand the browser to the person with a short reason (what it needs and why). Doing so ends the agent's turn with the card in "Needs you".
- **FR-018**: The browser MUST be able to open addresses on the local network and on the computer itself (for example a local development server), like any other address. This MUST NOT open a way into Vizier: the desktop app's own web access still needs its key, and FR-016 still holds.
- **FR-019**: Sign-ins, cookies and site storage MUST be kept **per agent**, across all its conversations and across app restarts. A site the person signed in to during a take over stays signed in for that agent's later browsers. They MUST never be shared between agents.
- **FR-019a**: The agent's browser settings MUST offer **Forget sign-ins**. It clears that agent's saved sign-ins, cookies and site storage, closing its open browsers first. Deleting the agent MUST clear them too.
- **FR-019b**: The browser setting MUST say plainly that any of the agent's conversations in the desktop app can use the sites it is signed in to.

**Lifetime**

- **FR-020**: Each conversation MUST have at most one browser, opened when the agent first uses it. It MUST stay open between turns of that conversation. It MUST close after 10 minutes in which neither the agent nor the person used it, when the agent or the person closes it, or when the app quits.
- **FR-021**: At most 4 browsers MUST be open across the app at once. Opening another MUST close the one unused for longest. If all are in use, the agent MUST be told the limit was reached.
- **FR-022**: A file the browser downloads MUST become a conversation file (FR-033), and the agent MUST be told its name.

**The card**

- **FR-023**: In the desktop app, a turn in which the agent used its browser MUST show a browser card directly under that turn's activity trail, in the states of the approved mockup (Working, Needs you, You are driving, Closed).
- **FR-024**: While the browser is in use and the conversation is on screen, the card MUST show the page as it changes, at least twice a second while the page is changing, and stop updating otherwise. These live updates MUST stay in the desktop app and MUST NOT be stored.
- **FR-025**: The Working card MUST mark the agent's last action on the page and describe it in a caption worded like the activity trail.
- **FR-026**: The card header MUST show:
  - the page's address, with the site emphasized and the rest quieter;
  - the state;
  - the number of tabs, when more than one;
  - controls to open the window (take over) and close the browser.
- **FR-027**: Take over MUST open a window showing the agent's current page, in which the person clicks and types normally. Pressing Take over while the agent works MUST interrupt its turn.
- **FR-028**: Hand back MUST return control to the agent and continue its work without the person writing a message. A message written while the person drives MUST also return control.
- **FR-029**: While the agent waits for the person, the trail line MUST read as waiting, not working, and MUST NOT shimmer.
- **FR-029a**: A browser MUST be silent while the agent has it and heard while the person drives it. The card MUST let the person turn the sound on or off, in either case, and their choice MUST be kept for that case.
- **FR-030**: Once a browser closes, its card MUST become the closed line: a thumbnail of the last page, the number of pages visited and the time of the last one. Opened, it shows one card per page visited, with its title, address and a picture of it. The pictures MUST be conversation files, so they survive a reload and are removed with the conversation or when the person clears its files.
- **FR-031**: The card MUST follow the WebUI's design rules: built in the design library with a story before use in the WebUI, in both themes, with a visible close on any larger view, and closing on Escape and on an outside press.
- **FR-032**: Only people who can see the conversation MUST see its browser card. Outside the desktop app's window, the card shows only what was recorded (FR-030).

**Files from client tools**

- **FR-033**: A client tool's result MAY name files that the same client uploaded to the same conversation, in the way a person's upload is sent. Each named file MUST become a conversation file produced by the agent in that call, shown with the conversation's other files, and the agent MUST be told its name in the result.
- **FR-034**: The result MAY mark a named image to be seen. The agent MUST then receive it in its next step the way it receives an uploaded image.
- **FR-035**: A named file MUST be accepted on the same terms as a person's message attachment: it MUST be an existing upload, never an artifact. A file already in this conversation MUST also be refused. Anything else MUST be refused with a reason. The call MUST stay waiting for a correct result, as it does for a result that is too large.
- **FR-036**: One result MUST name at most 10 files. A file's size limit MUST be the same as for a person's upload.
- **FR-037**: Clients that never name files MUST see no change. The client tools protocol documentation MUST describe the new field and its refusals.

### Key Entities

- **Browser**: the agent's browser for one conversation. Has its conversation and agent, its tabs, its state (working, waiting for the person, driven by the person, idle, closed) and when it was last used.
- **Tab**: one page in a browser: address, title, and whether it is the current tab.
- **Page record**: what the conversation keeps of a page the agent visited: title, address, time, and its picture as a conversation file. The closed card is built from these.
- **Hand-off**: a request from the agent for the person to take over: the reason, when it was made, and how it ended (handed back, declined, closed).
- **Agent browser profile**: an agent's saved sign-ins, cookies and site storage, shared by all that agent's browsers, kept until Forget sign-ins or until the agent is deleted.
- **Client tool file**: a conversation file named by a client tool's result: which call produced it, and whether the agent was asked to see it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On a fresh desktop install, a person can switch the browser on for an agent and watch it complete a search-and-read task on a site with no other setup.
- **SC-002**: While the agent acts, the card reflects the change within 1 second of it happening on the page.
- **SC-003**: Across a set of 10 common site tasks (search, fill a form, follow a result, read a table, paginate), the agent finishes at least 8 without help on each of Windows, macOS and Linux.
- **SC-004**: From pressing Take over to the page being in front of the person takes under 2 seconds. From Hand back to the agent acting again takes under 2 seconds.
- **SC-005**: In tests, a page that contains instructions aimed at the agent never causes an action the person did not ask for.
- **SC-006**: No test can make the agent type into a password field, or read the app's own data from a page.
- **SC-007**: With 4 browsers open, the app stays responsive: the WebUI answers input within its usual time, and closing a browser frees what it used.
- **SC-008**: After a reload, every closed card in a conversation still shows its pages.
- **SC-009**: After signing in to a site once during a take over, the person is not asked to sign in to it again in that agent's next conversation, even after an app restart. After Forget sign-ins, they are.
- **SC-010**: A picture the agent takes is visible to it in its next step in 100% of test runs, and appears in the conversation's files.
- **SC-011**: No browser tool is ever offered in a turn that did not start from the desktop app's own window (checked for web access, other channels, scheduled runs, side chats, subagents and dreams).

## Assumptions

- **Desktop edition only.** The server edition, and how it browses, are a separate spec. This spec does not decide the server's engine.
- **The browser's tools are client tools of the desktop app's own chat.** That is what limits them to the desktop app (FR-004), with no new rule in the engine for which turns may browse. The only engine change is that client tools may hand back files (FR-033–FR-037), which every client gains.
- **Each operating system's own web view** is the engine on that platform. It is good enough for reading and acting on most sites; some sites that accept only real input will need the person (Story 2). Driving the page through one browser's debugging protocol may be used where available as an improvement, never as a requirement (FR-013).
- **The addon is the only control** (FR-002), in line with the agent's other addons. There is no new permission in roles or shares: who may add or remove it follows who may change the agent's integrations today.
- **Not in this version**:
  - a larger view of the page: take over shows the real one;
  - the agent uploading files to a site (the person takes over);
  - per-step pictures inside the activity trail;
  - recording video;
  - the agent using the person's own browser or its sign-ins;
  - the agent typing secrets from the secret store.
- **Defaults chosen**, which can be tuned during planning:
  - idle close after 10 minutes (FR-020);
  - 4 browsers open at once (FR-021);
  - at least two page updates per second while the page changes (FR-024);
  - 10 files per client tool result (FR-036).
- **Trials before planning** ran on Windows on 2026-12-07 (`trials.md`). Results come back from a page, a hidden browser keeps running and drawing, a picture takes about 60 ms, and per-agent profiles stay apart and persist. Linux and macOS are assumed to behave the same until checked.
