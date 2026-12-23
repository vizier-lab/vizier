# Feature Specification: Apps on the person's machine

**Feature Branch**: `090-client-side-apps`

**Created**: 2026-12-23

**Status**: Draft

**Input**: User description: "Move subapps out of the engine into the desktop app. One path for This computer and server accounts: apps (page, database, files, versions) live on the person's machine; the agent reaches them only through client tools; app functions become page tools written in JavaScript; app state goes in the existing client context; guidance goes in tool descriptions and a guide tool; the app's chat is an ordinary conversation the app remembers. No app-specific code may remain in the engine. Raise the client tool limit. Dropped, and accepted: schedules and unattended function runs, apps over web access, existing apps may stop working."

## Overview

Today an app (spec 072) is part of the engine, so it exists only when the desktop app is its own server. Someone using a shared Vizier from the desktop app (spec 089) has no apps at all. Putting apps on the server would let pages and scripts written by agents run on a shared machine.

This feature moves apps into the desktop app. An app lives on the person's machine and the agent, wherever it runs, works on it the way it already works the desktop app's web browser: through tools that the person's window offers while they chat. The same design serves **This computer** and **server accounts**.

It supersedes spec 072 wherever the two disagree.

### Terms

- **App**: a person's page with its own database, files and versions, shown on the rail with a chat beside it.
- **Driver**: the agent the person chats with in that app.
- **Account**: This computer, or one person signed in on one server (spec 089).
- **App tools**: what the desktop app offers the driver so it can read and change the app.
- **Page tools**: actions an app's own page offers the driver, written as part of the page.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Build and use an app with a server's agent (Priority: P1)

A person connected to their team's server presses + on the rail, names a new app, and tells the driver what to build. The app appears, keeps its data on their machine, and they use it from then on.

**Why this priority**: This is what is impossible today.

**Independent Test**: Sign the desktop app in to a server running the offline test model, create an app, have the driver save a page with a table, add rows through the page, ask the driver about them, restart the desktop app and find them again. The server holds no app, database or app file.

**Acceptance Scenarios**:

1. **Given** a server account, **When** the person creates an app and asks the driver to build it, **Then** the driver's changes are saved as a version on the person's machine and shown in the app.
2. **Given** a built app, **When** the person reads and saves data through the page, **Then** it works without calling the model.
3. **Given** the app's chat, **When** the person asks about the data, **Then** the driver reads and changes it with app tools and the page updates without a reload.
4. **Given** the server is unreachable, **When** the person opens the app, **Then** the page and its data work and only the chat is unavailable.
5. **Given** an app of one account, **When** the person switches to another account, **Then** that app is not listed, and switching back shows it unchanged.
6. **Given** a desktop app that only ever had server accounts, **When** the person creates an app, **Then** it works without setting up This computer.

---

### User Story 2 - Apps on This computer work the same way (Priority: P1)

A person using This computer creates and uses apps exactly as with a server account.

**Why this priority**: One design is the point; a second path would have to be kept forever.

**Independent Test**: Run User Story 1's test on This computer; every step behaves the same.

**Acceptance Scenarios**:

1. **Given** This computer, **When** the person creates, changes, uses, locks, rolls back and removes an app, **Then** each behaves as with a server account.
2. **Given** an app conversation, **When** it is continued from a browser over web access, a channel or a scheduled task, **Then** the agent has no app tools there.

---

### User Story 3 - The agent acts on what the app can do (Priority: P2)

The page offers its own actions, such as "import these rows" or "highlight the missed days", and the person asks for them in chat. The page can also send a message to its chat so the agent does what a page cannot, such as fetching data from a connected service, and saves the result into the app.

**Why this priority**: It replaces app functions, which ran in the engine with the driver's tools.

**Independent Test**: Have an app declare a page action, ask for it in chat, and see the page do it. Press a button that asks the agent for outside data and see the rows arrive in the app.

**Acceptance Scenarios**:

1. **Given** an open app whose current version lists a page tool, **When** the person asks for it in the app's chat, **Then** the page runs it and the driver gets the result.
2. **Given** a tool the current version does not list, **When** the page tries to offer it, **Then** the driver is not offered it.
3. **Given** a press or key on the page, **When** the page sends a chat message, **Then** it appears as the person's, marked with the app's name, and the driver can use its own tools to answer it.

---

### User Story 4 - The engine no longer knows about apps (Priority: P2)

Someone maintaining Vizier finds no app logic in the engine: servers, clusters and the engine inside the desktop app are the same in this respect.

**Why this priority**: It removes a feature flag, a runtime switch and storage that only one host used.

**Independent Test**: List the engine's features, tools, routes and storage: none is about apps, apart from what reading old data needs. Start a server on a workspace that once had apps: its conversations, usage and notifications load.

**Acceptance Scenarios**:

1. **Given** the engine, **When** its features, settings, tools, routes and permissions are listed, **Then** none is specific to apps.
2. **Given** a workspace with data from the old apps, **When** it is opened after the upgrade, **Then** everything else loads and works, and nothing of the old apps is deleted.

### User Story 5 - The agent tries the app itself (Priority: P2)

While building or fixing an app, the driver opens it, looks at it, clicks and types in it, reads its errors, and corrects what is wrong before handing it over, the way it uses the web browser.

**Why this priority**: Without it the driver builds blind and the person is its only tester, unless it sets up a headless browser of its own.

**Independent Test**: With the offline test model, have the driver open an app with a deliberately broken button, press it, read the error, take a picture, fix the page and press it again. The person's data is the same before and after.

**Acceptance Scenarios**:

1. **Given** staged changes not yet saved, **When** the driver tries the app, **Then** the person's open app shows the staged page, clearly marked as a test, and returns to the saved version when the test ends.
2. **Given** a test run, **When** the driver clicks, types, presses keys or scrolls, **Then** the page responds as it would to the person, and the driver can take pictures and read the page and its errors.
3. **Given** a test run that adds, changes or deletes data, **When** it ends, **Then** the app's real data and files are unchanged.
4. **Given** a test run, **When** the person looks at the app, **Then** they watch the driver's clicks and typing as they happen, and can stop the test.

### User Story 6 - Pages look like the rest of Vizier (Priority: P3)

Reply pages and apps built from the built-in elements look like the newer Vizier screens: fewer boxes, the same tabs, controls and spacing.

**Why this priority**: It changes looks only, but apps and reply pages share the elements, and the apps work is the time to settle them.

**Independent Test**: Open a page using every built-in element, in both themes, and compare it with the approved [mockup](page-elements.html).

**Acceptance Scenarios**:

1. **Given** an existing page, **When** it is opened after the change, **Then** it takes the new look without being edited and everything on it still works.
2. **Given** the rest of Vizier's screens, **When** the elements are restyled, **Then** those screens look as they did.

### Edge Cases

- The window loses the conversation (closed to another account, or the app quit) while an app tool is running: the call fails with a plain reason, and no partial change is saved as a version.
- The person removes an app while its driver is replying: later calls are refused, saying the app was removed.
- The person chats in an app's conversation from another computer or a browser: it is an ordinary conversation there, with no app tools.
- An app's conversation is deleted on the server: the app keeps its page and data and starts a new conversation.
- The driver is deleted or no longer shared with the person: the app keeps working as a page and asks for another driver.
- Two accounts have agents or apps with the same name: they never share data.
- A page declares more page tools than the limit: the extra ones are refused and the driver is told.
- The app is locked: the driver is offered nothing that changes its definition.
- The server is older than the desktop app requires: the existing version refusal (spec 089) applies.
- A page or a driver asks for data of another app: it is refused.

## Requirements *(mandatory)*

### Functional Requirements

**Where apps live**

- **FR-001**: Apps MUST be available in the desktop app for This computer and for server accounts, without the server offering or knowing anything about apps.
- **FR-002**: An app's page, database, files, versions, settings and remembered conversations MUST be kept on the person's machine.
- **FR-003**: Each app MUST belong to one account. Other accounts on the same machine MUST NOT list, open or change it.
- **FR-004**: Apps MUST NOT require This computer to be set up.
- **FR-005**: An app's page and data MUST work when its account's server cannot be reached.
- **FR-006**: Apps MUST NOT be offered in a web browser, over web access or by a server edition.
- **FR-007**: Removing an account MUST say that its apps will be removed with it, and remove them only after the person confirms. Signing out without removing keeps them.

**What stays as it is (from spec 072)**

- **FR-008**: The person MUST still be able to create an app from the rail or from a page in a reply, rename it, lock it, see its versions and run an earlier one, view and download its data, keep files with it, arrange it on the rail and remove it.
- **FR-009**: Table changes MUST still happen only as migrations saved with a version, running an earlier version MUST NOT change data, and the existing size limits MUST stay.
- **FR-010**: Pages MUST stay sandboxed: no network access of their own, no access to Vizier's data, other apps or the machine's files.

**The driver**

- **FR-011**: The driver MUST be able to read the app, stage and save changes, read and change its data, use its files (including bringing a file from the conversation into the app) and set the tile's count, using app tools only.
- **FR-012**: App tools and page tools MUST be offered only to turns the person starts in that app's chat from the desktop app that holds the app, and MUST work only on that app.
- **FR-013**: The driver MUST be told, with each message, the app's name, version, lock state, tables and any staged change.
- **FR-014**: The guidance for building apps MUST be available to the driver when it needs it, without being sent with every message. Apps MUST keep the built-in page elements that reply pages have, and the guidance MUST include how to use them.
- **FR-015**: The person MUST be able to choose any agent they may chat with as the driver. Switching starts a new conversation and keeps the app unchanged.
- **FR-016**: An app's chat MUST be the ordinary conversation experience, and an app MUST be able to have several conversations.

**Page tools**

- **FR-017**: A page MUST be able to offer the driver the actions its current version lists, and to send a message to its own chat only right after the person presses something, within the existing rate limits.
- **FR-018**: App functions and the page's calls to them MUST be removed. A page reaches the agent's tools only by asking in chat.

**Trying the app**

- **FR-024**: The driver MUST be able to open a test run of its app, staged changes included, and to see it (pictures and page content), click, type, press keys, scroll, wait and read its errors. This MUST work without the Web browser connection and without any tool outside the desktop app.
- **FR-025**: A test run MUST use a copy of the app's data and files. Nothing it does MUST change the real ones, send a message to the chat or change the tile's count.
- **FR-026**: A test run happens in the person's open app and MUST be confined to the app's page: it MUST NOT reach Vizier's own screens, other apps, the network or the person's sign-ins.
- **FR-027**: While a test runs, the app MUST say so, and the person MUST be able to stop it. Pictures MUST be saved to the conversation's files. With the app not on screen, test tools MUST answer that they are unavailable.

**How the built-in elements look**

- **FR-028**: The built-in page elements MUST follow the approved [mockup](page-elements.html), in light and dark: card and stat without boxes; table without box or row lines; chart without box, one series in neutral grey and several in the chart colours; tabs as a segmented control; a filled information callout in place of a dashed one; hand-written buttons and inputs at the same sizes as the elements. Fields, badges, notices and progress bars stay as they are.
- **FR-029**: The change MUST apply to reply pages and apps alike, and MUST NOT change how other Vizier screens look.
- **FR-030**: Cards placed side by side MUST still read as separate groups. The mockup shows them only stacked, so this layout MUST be mocked up and approved before it is built.

**What is removed**

- **FR-019**: App schedules, unattended runs, waking an app's conversation, driver requirement checks and per-app usage attribution MUST be removed, with their screens.
- **FR-020**: The engine MUST hold no logic specific to apps: no feature, runtime switch, tools, routes, storage operations or prompt text. It MAY keep only what is needed to read existing records and to stay compatible with older clients, each listed in [#82](https://github.com/vizier-lab/vizier/issues/82).
- **FR-021**: Changes to the engine for this feature MUST be useful to any client. The one known change is that a request may carry at least 128 client tools (today 32), so app tools, page tools, browser tools and the window's own tools fit together.
- **FR-022**: Apps made before this change need not work. Their stored data MUST NOT be deleted.
- **FR-023**: The user documentation MUST describe apps as they now are, including that they stay on one machine and that what the driver reads or writes passes through the server and is saved in the conversation.

### Key Entities

- **App**: name, icon, account, driver, lock state, current version, tile count.
- **Version**: the page and its files, the table migrations and the page tools it lists.
- **App data**: the app's own database and kept files.
- **App conversation**: an ordinary conversation on the account that the app remembers as its own.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A person on a server account can create an app and use it in the same number of steps as on This computer.
- **SC-002**: After creating and using apps from a server account, the server holds no app, app database or app file; only conversations.
- **SC-003**: With the server stopped, 100% of an app's page actions that do not need the agent still work.
- **SC-004**: Outside compatibility items listed in #82, the engine has zero app-specific features, tools, routes or settings.
- **SC-005**: An app's page tools, the app tools and the browser tools can all be offered in one message without any being refused.
- **SC-006**: No app tool call made from one app's chat can read or change another app.
- **SC-007**: A driver can find and fix a broken control in its app without the person's help and without installing anything.
- **SC-008**: After any number of test runs, the app's real data and files are identical to what they were.

## Assumptions

- Apps do not sync between machines, and there is no export or import. Both are separate features.
- A driver shared by other people could, through its instructions, read an app's data while the person chats in that app. This is accepted: it is the same trust as using that agent in chat.
- The element redesign was approved on 2026-12-23. It is independent of where apps live and can be delivered on its own.
- The screens stay as approved for spec 072, minus those for schedules, functions and requirements. Any other visible change is mocked up first, per `DESIGN.md`.
- App entries can be removed from the published API outright, because no release has shipped the versioned API yet. This holds only if the change merges before the next release.
- There is no automatic move of old apps into the new form.
