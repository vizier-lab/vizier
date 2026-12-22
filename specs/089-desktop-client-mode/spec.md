# Feature Specification: Desktop client mode

**Feature Branch**: `089-desktop-client-mode`

**Created**: 2026-12-22

**Status**: Draft

**Input**: User description: "https://github.com/vizier-lab/vizier/issues/263 let's handle this". The issue, [#263](https://github.com/vizier-lab/vizier/issues/263) *feat(app): client mode, the desktop app on a server edition instance*, is the source of this spec: its findings, the per-feature table and its out-of-scope list are carried over. Its proposed technical shape (where requests are forwarded, how the token is kept) belongs in the plan, not here.

## Context

Today the desktop app is always its own server: it runs Vizier on a workspace on this machine. Someone whose team, household or company runs a shared Vizier (the **server edition**, possibly a Fleet cluster) has to use it through a browser tab and gives up what the app offers: its own window, the tray, native notifications, save-as, the updater, and the agent's web browser.

This feature adds **client mode**: the app keeps everything that belongs to the app window, and every screen works against a server the person signs in to instead of the Vizier on this computer. A person can keep several such accounts, plus this computer, and move between them from the account menu as easily as switching agents.

Words used here:

- **This computer** (local mode): what the app does today; Vizier runs inside the app on a local workspace.
- **A server** (client mode): the app is connected to one server edition instance at an address the person gave, and signed in there as an ordinary user of that server.
- **Account**: one place the app can show: **This computer**, or one person signed in on one server (server address + username). The app remembers several accounts and shows one at a time, the **active account**.
- **Account switcher**: the list of accounts in the account menu (the signed-in person's avatar at the foot of the rail or sidebar), where one click makes another account active.
- **Server edition**: a Vizier instance run with the `vizier` binary, reached over the network, the same one the browser WebUI talks to.
- **App-only features**: things that exist because the app window exists (tray, notifications, save-as, updater, the agent's web browser…), as opposed to things that exist because a local workspace exists (workspace picker, owner setup, the workspace lock, web access, apps).

**Design first.** The new screens (choosing where Vizier runs on first run, signing in to a server inside the app, the account switcher in the account menu and adding an account from it, the accounts list in Settings › Desktop, trusting a certificate, and how a lost or refused server looks) must be mocked up and approved before any UI code is written, per `DESIGN.md`. The account switcher, adding an account, trusting a certificate, the disconnected page and the accounts list are mocked up in [`mockups/account-switcher.html`](mockups/account-switcher.html), approved 2026-12-22; the first-run screen is mocked up in [`mockups/first-run.html`](mockups/first-run.html), approved 2026-12-22.

## Clarifications

### Session 2026-12-22

- Q: What counts as a compatible server version? → A: The server reports an API version `MAJOR.MINOR` (not same-release matching). The major is the `/api/vN` path and changes only with a deliberate overhaul of the API, the WebUI and the app together; nothing breaks within a major. The minor rises with every addition. The app needs the same major and at least the minor it was built against.
- Q: How are self-signed or private-CA certificates handled? → A: Trust on first use: show the fingerprint, the person accepts it once, a changed certificate is refused.
- Q: Which server does a deep link open on in client mode? → A: Always the connected server; links name no server.
- Q: How does a person move between this computer and servers? → A: An account switcher in the account menu (rail avatar), listing This computer and every saved server account; one click switches, with no password and no restart. Replaces the single "Where Vizier runs" choice in Settings as the everyday way to switch.
- Q: What happens to the local Vizier while a server account is active? → A: It keeps running in the background, as it does when the window is closed to the tray, so switching back is instant and local schedules and channels keep working.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Use a team's Vizier from the app (Priority: P1)

A person whose team runs Vizier on a shared server installs the app, chooses "A server", enters the server's address, signs in with the username and password they already use in the browser, and from then on uses the server's agents in the app exactly as they would in a browser tab: chats stream, they can stop a turn and answer an agent's question, files upload and download, reply pages open, settings save.

**Why this priority**: This is the feature. Without it nothing else in this spec has a use.

**Independent Test**: Run a server edition with the offline test model, point a fresh app at it, sign in, hold a chat (including a streaming reply, a stop and an agent question), upload a file and open it, open a reply page, change a setting. Every step behaves as it does in the browser WebUI against the same server.

**Acceptance Scenarios**:

1. **Given** a fresh install, **When** the app first opens, **Then** it offers two choices, "This computer" and "A server", before anything else.
2. **Given** "A server" is chosen, **When** the person enters an address, **Then** the app checks that a compatible Vizier answers there before asking for credentials, and says plainly what is wrong if not (nothing answers, not a Vizier, incompatible version, certificate problem).
3. **Given** a reachable, compatible server, **When** the person signs in with valid credentials, **Then** they land on the same first screen the browser WebUI shows that person after sign-in, with the agents that person may open on that server.
4. **Given** invalid credentials, **When** they sign in, **Then** they see the same refusal the browser WebUI gives, and can retry.
5. **Given** the person is signed in, **When** they quit and reopen the app, **Then** it reconnects to the same server and is still signed in, without asking again, unless the server has revoked the session.
6. **Given** the person is signed in, **When** they choose Sign out of this account, **Then** that account's stored session is removed from this machine, and the app switches to another saved account (This computer first, if set up) or, with none left, to the first-run choice.
7. **Given** a chat open in the app, **When** a turn streams, is stopped, asks a question, or downloads a file by range (seeking in a video, for example), **Then** each works as in the browser WebUI against the same server.
8. **Given** the person is signed in, **When** actions are recorded on the server (audit, usage), **Then** they are recorded as that person acting over the network, never as a local desktop owner.

---

### User Story 2 - Keep the app's own features against a server (Priority: P1)

While connected to a server, the person still gets what the app window gives them: the tray and close-to-tray, a single instance, native notifications for new inbox items, save-as and open-file, the updater, theme following the system, and deep links.

**Why this priority**: These are the reasons to use the app over a browser tab. Client mode without them is a browser tab in a frame.

**Independent Test**: Connected to a server, close the window (app stays in the tray), have an agent on the server send something to the inbox (a native notification appears and opens the right place), save a file with save-as, check for updates.

**Acceptance Scenarios**:

1. **Given** client mode, **When** something arrives in the person's inbox on the server, **Then** a native notification shows, as it does in local mode, and clicking it opens the item.
2. **Given** client mode, **When** the person saves a file from a chat, **Then** the native save dialog is used, as in local mode.
3. **Given** client mode, **When** a deep link to Vizier is opened, **Then** it opens on the server the app is connected to; links carry no server of their own, and a link naming something that server does not have shows that server's usual "not found".

---

### User Story 3 - Hide what has no meaning against a server (Priority: P1)

In client mode the app shows nothing that only makes sense for a local workspace: no workspace picker, no owner setup or choose-owner screen, no workspace lock message, no "web access" (serving this app to other devices), and no apps. Local shell and host folders are presented as running on the server, as in the browser WebUI, never as if they touched this machine.

**Why this priority**: A control that fails when pressed is worse than none. Each of these would either error or mislead.

**Independent Test**: In client mode, visit every place where these appear in local mode (first run, Settings › Desktop, the sidebar's apps entry, the web-access setting) and check each is absent, and that nothing on the page attempts and then fails a call for it.

**Acceptance Scenarios**:

1. **Given** client mode, **When** the person opens Settings › Desktop, **Then** web access and the workspace picker are absent, and the accounts list shows the active server account.
2. **Given** client mode against a server that does not offer apps, **When** the person looks for apps, **Then** there is no apps entry, because the server says it has none, not because a request failed.
3. **Given** client mode, **When** a screen describes the agent's shell or host folders, **Then** the wording says they run on the server.

---

### User Story 4 - The agent's web browser runs on my machine (Priority: P2)

An agent on the server has the Web browser connection switched on. When the person chats with it in the app, the agent browses in a browser window on the person's own machine, with that person's own sign-ins, exactly as it does against a local agent: the card shows the page, the person can take over, and downloads land in the conversation's files on the server.

**Why this priority**: It is the most valuable app-only feature and the one that most needs the app (nothing else can give a server-side agent a browser with the person's sign-ins). It depends on Story 1 working, and Story 1 is usable without it.

**Independent Test**: On a server, switch the Web browser connection on for an agent. From the app, run a turn in which the offline test model calls a browser tool: the page opens on this machine, the card shows it, take over works, and a downloaded file appears in the conversation's files on the server.

**Acceptance Scenarios**:

1. **Given** a server edition, **When** an administrator or agent owner looks at the available connections for an agent, **Then** Web browser is listed and its description says it works only while someone chats with the agent in the desktop app.
2. **Given** an agent with the Web browser connection on, **When** the person chats with it from the app, **Then** the agent can use the browser tools, and the browser runs on that person's machine.
3. **Given** the same agent, **When** the person chats with it from the server's WebUI in an ordinary browser tab, **Then** the agent has no browser tools for that turn.
4. **Given** the same agent, **When** it runs with nobody chatting in the app (a scheduled task, a dream, a reflection, a channel message, a side chat, a subagent piece), **Then** it has no browser tools, as in local mode.
5. **Given** two people chatting with the same shared agent from their own apps, **When** the agent browses for each, **Then** each person's turn uses that person's browser and sign-ins, never the other's.
6. **Given** agents on two different servers, or an agent on a server and one in a local workspace, with the same name, **When** each browses, **Then** they never share sign-ins, cookies or history.
7. **Given** a browser window opened for an agent, **When** a page in it tries to reach Vizier's own data through the app, **Then** it is refused, exactly as in local mode.
8. **Given** browser profiles kept for a server's agents, **When** the periodic cleanup runs, **Then** it removes profiles of agents the server says were deleted or no longer have the connection, and keeps every profile of a server that cannot be reached right now.

---

### User Story 5 - Switch accounts from the account menu (Priority: P1)

A person uses Vizier on this computer for personal agents, on their team's server for work, and on a home server. They open the account menu from their avatar on the rail, see all three listed with who they are signed in as on each, and click one. Within a moment the app shows that account, where they left it, with no password and no restart. Their local agents keep running while they are away.

**Why this priority**: Switching is something people will do many times a day. If it means visiting Settings, waiting for a restart or typing a password, client mode becomes a separate app in practice, and people fall back to a browser tab.

**Independent Test**: With This computer and two server accounts saved, open the account menu and switch between all three several times. Each switch takes no password, lands where that account was last left, and while a server account is active a local scheduled task still runs and its notification still arrives.

**Acceptance Scenarios**:

1. **Given** the app, **When** the person opens the account menu, **Then** it lists This computer (if set up) and every saved server account, each with its server address, the username and role there, and whether it is reachable or signed out; the active account is marked.
2. **Given** the account menu, **When** the person picks another account, **Then** the app shows that account without restarting and without asking for a password, opening on the page that account was last showing.
3. **Given** a server account is active, **When** the person switches back to This computer, **Then** local Vizier is already running and the local workspace shows at once, unchanged.
4. **Given** a server account is active, **When** something happens on this computer (a scheduled task finishes, a channel message arrives, the local inbox gets an item), **Then** local Vizier handles it as usual and a native notification shows; clicking it switches to This computer and opens the item.
5. **Given** the account menu, **When** the person chooses Add an account, **Then** they enter a server address and sign in (as in User Story 1) without leaving the account they are on until sign-in succeeds; the new account is then saved and made active.
6. **Given** the same server, **When** the person signs in as two different users, **Then** each is its own account in the list.
7. **Given** an account whose session the server has revoked, **When** the list shows, **Then** it is marked signed out, and picking it asks for that account's password only.
8. **Given** an account whose server cannot be reached, **When** the person picks it, **Then** the app switches to it and shows the disconnected state (User Story 6), with the account menu still one click away to switch back.
9. **Given** a fresh install where the person chose only "A server", **When** they use the app, **Then** no local workspace is created and no local Vizier runs, until they choose to set up This computer from the account menu.
10. **Given** Settings › Desktop, **When** the person opens it, **Then** it lists the saved accounts, where each can be renamed for display, signed out or removed, and remembered certificates (FR-025) seen and removed.

---

### User Story 6 - Losing the server, and meeting a server of another version (Priority: P2)

The server goes away (network drop, restart, laptop asleep). The app shows that it is disconnected, keeps what is on screen, and reconnects by itself when the server is back, resuming live updates. When the app meets a server of a version it cannot work with, it refuses it with one clear message instead of failing screen by screen.

**Why this priority**: A remote server will drop; how that looks decides whether client mode feels trustworthy. Version skew did not exist while the app and its engine always shipped together.

**Independent Test**: Connected, stop the server: the connection banner appears, a running chat shows it lost the stream. Start the server again: the banner clears and live updates resume without a restart. Separately, point the app at a server reporting an incompatible version: the app refuses it with a message naming both versions.

**Acceptance Scenarios**:

1. **Given** client mode, **When** the server stops answering, **Then** the app shows the same connection banner it uses today and keeps retrying.
2. **Given** the server answers again, **When** it is reachable, **Then** live streams (chat, inbox) reconnect without the person reloading.
3. **Given** a server whose version the app cannot work with, **When** the app connects (first time or on a later start), **Then** it refuses with a message that names the server's and the app's versions and says which one to update. Compatible means the server reports an API version with the same major as this app release and a minor at least as high as the one the app was built against; the release version itself is shown to the person but is not what decides.
4. **Given** a server reached over HTTPS whose certificate is not trusted by the system (self-signed, private CA), **When** the person connects for the first time, **Then** the app shows the certificate's fingerprint and who it names, and connects only if the person chooses to trust it; that certificate is then remembered for that server address.
5. **Given** a server whose certificate the person trusted earlier, **When** it later presents a different untrusted certificate, **Then** the app refuses to connect and says the certificate changed, showing old and new fingerprints, and sends no credentials until the person removes the old trust and accepts the new one.
6. **Given** the session is revoked or expires on the server, **When** the app next makes a request, **Then** the sign-in screen for that server shows, rather than a run of errors.

---

### Edge Cases

- The address is given without a scheme, with a trailing path, or with the `/api/v1` suffix: the app normalizes it to the server's base address, or says what it expected.
- The address points at a plain HTTP server on a non-local network: the app warns that the password and session will cross the network unencrypted, and requires the person to confirm.
- The server has no password sign-in for this person (only API keys, or the person's account is disabled): sign-in fails with the server's own reason.
- The server is a Fleet cluster's gateway: it behaves as any server edition.
- The local workspace is locked by another process when switching back to "This computer": the existing locked state shows, as today.
- The person is mid-turn when switching accounts: the switch goes ahead without a warning; the turn keeps running where it runs, and its chat shows the finished reply on switching back.
- The person removes the active account: the app first switches to another account, as on Sign out.
- The account menu on a phone-width window or in the collapsed rail: the switcher lists the same accounts in the menu the avatar opens.
- Local Vizier fails to start or is locked by another process while a server account is active: This computer is marked as unavailable in the list with the reason, and the server account keeps working.
- The app is offline at start with a server account active: it opens to the disconnected state with the server's address and the account menu, not a blank window.
- The server removes the Web browser connection from an agent while its browser window is open: the window closes at the next turn or sweep, and the profile is removed by the sweep.
- The OS keychain is unavailable or refuses access (locked keyring on Linux): the app says the session cannot be remembered and asks for the password on each start, rather than storing the session elsewhere.

## Requirements *(mandatory)*

### Functional Requirements

**Choosing where Vizier runs**

- **FR-001**: On first run the app MUST offer "This computer" and "A server"; afterwards, accounts are added, switched and removed from the account menu, and listed in Settings › Desktop.
- **FR-002**: The app MUST remember several accounts (This computer and any number of server accounts, one per server address and username) and show one at a time.
- **FR-003**: Picking an account in the account switcher MUST show it without restarting the app and without asking for a password while its session is valid, opening where that account was last left.
- **FR-004**: Once This computer is set up, local Vizier MUST keep running while a server account is active, as when the window is closed to the tray: its schedules, channels and inbox keep working and its native notifications still show, and opening one switches to This computer. A server account MUST never read or change the local workspace.
- **FR-004a**: If the person never set up This computer, the app MUST NOT create a local workspace or run a local Vizier.
- **FR-004b**: At most one server account MUST be connected at a time; switching from one server account to another disconnects the first.
- **FR-005**: Before asking for credentials, the app MUST confirm the address answers as a Vizier server edition and is compatible (FR-024), and report the specific reason when not.

**Signing in**

- **FR-006**: Sign-in MUST use the server's existing sign-in (username and password); the app MUST NOT require anything to be configured on the server for it to accept the app (no origin allow-list, no special key).
- **FR-007**: The session MUST be kept in the operating system's credential store and nowhere readable by the page content; nothing new is kept in the window's browser storage.
- **FR-008**: The app MUST offer Sign out of the active server account, and removal of any saved account, each removing that account's stored session from this machine and switching away first if it is active.
- **FR-009**: Every request the app makes to a server MUST act as the signed-in person, with that person's role and permissions on the server; the app MUST never obtain the local desktop owner's identity on a server.
- **FR-010**: A revoked or expired session MUST bring the person back to the sign-in screen for that server.

**Everything the browser WebUI does**

- **FR-011**: In client mode every screen and action the server's browser WebUI offers to that person MUST work in the app: chats (streaming, stop, agent questions, client tools), files (upload, ranged download, previews), reply pages and app frames the server serves, notifications, settings.
- **FR-012**: Live updates (chat streams, inbox) MUST reconnect by themselves after the server comes back, and the app MUST show the existing connection banner while disconnected.

**App-only features**

- **FR-013**: The tray, close-to-tray, single instance, updater, save-as, open-file, theme and native notifications MUST work in client mode as in local mode.
- **FR-014**: Web access, the workspace picker, owner setup, choose owner and the workspace-lock screen MUST be absent in client mode.
- **FR-015**: Apps MUST be shown or hidden by what the server reports it offers, not by a failed request; a server that does not offer apps shows none.
- **FR-016**: Screens describing an agent's shell or host folders MUST say they run on the server when in client mode.
- **FR-017**: In client mode, deep links MUST open on the connected server; the link format stays as it is and names no server.

**The agent's web browser**

- **FR-018**: A server edition MUST offer the Web browser connection for its agents, described as working only while someone chats with the agent in the desktop app; it adds no tools of its own on the server.
- **FR-019**: Browser tools MUST be offered to an agent only on a chat turn sent from a desktop app window that is connected and declares them, and MUST run in the browser of the person who sent that turn. Turns with nobody chatting in the app (tasks, dreams, reflections, channels, side chats, subagent pieces) and turns from a browser tab MUST get none.
- **FR-020**: Browser profiles (sign-ins, cookies, history) MUST be kept apart per server address and signed-in person, and apart from local workspaces.
- **FR-021**: Browser profile cleanup in client mode MUST take the list of agents from the server, and MUST keep every profile of a server it cannot reach.
- **FR-022**: A browser window opened for an agent MUST be refused any access to Vizier's data through the app, in client mode exactly as in local mode.
- **FR-023**: Files the agent's browser downloads MUST be added to the conversation's files on the server.

**Compatibility and connection security**

- **FR-024**: The server edition MUST report an API version `MAJOR.MINOR` with its capabilities. The major matches the `/api/vN` path and changes only with an overhaul of the API, the WebUI and the app together. Within a major nothing is removed, renamed or retyped; every addition (route, field, socket frame) raises the minor. On every connect the app MUST check for the same major and at least the minor it was built against, and refuse any other server with a message naming both release versions and which side to update.
- **FR-024a**: A change to the server's API description or socket frames MUST fail CI unless the API version is raised to match: an addition needs a minor bump, and a removal, rename or type change is refused within a major.
- **FR-025**: Connections to a server over HTTPS MUST verify the certificate against the system's trust. A certificate the system does not trust MUST be accepted only by the person trusting its fingerprint on first use; the trusted fingerprint is remembered per server address, and a later different untrusted certificate MUST be refused until the person explicitly trusts the new one. The person MUST be able to see and remove a remembered certificate in Settings › Desktop.
- **FR-026**: Before sending credentials to a server over plain HTTP that is not on this machine, the app MUST warn and require confirmation.

**Testing**

- **FR-027**: The client mode connection MUST be covered by automated tests against a real server edition running the offline test model: a chat turn, a ranged file read, and a live-stream reconnect.
- **FR-028**: The WebUI's split between "in the app window" and "Vizier runs locally" MUST be covered by tests for all three cases (browser tab, app in local mode, app in client mode).

### Key Entities

- **Account**: This computer, or a server account. The saved list, its order, an optional display name per account, which one is active, and the page each was last showing are kept on this machine across restarts.
- **Server account**: the server's base address, the API and release versions it reported, the signed-in person's username, and, for a server whose certificate the system does not trust, the fingerprint the person chose to trust. The session itself lives only in the OS credential store.
- **Server capabilities**: what the server reports about itself on connect (API version, release version, feature set, whether it offers apps), used to decide compatibility and what to show.
- **Browser profile key**: what keeps an agent's browser profile apart: in local mode the workspace, in client mode the server address plus signed-in person, always with the agent.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A person with a server address and an existing account goes from a fresh install to their first chat on the server in under 2 minutes, without editing any configuration on the server.
- **SC-002**: 100% of the browser WebUI's screens and actions available to a person on a server also work for them in the app in client mode (checked screen by screen against the same server).
- **SC-003**: In client mode no screen shows a local-only control (workspace picker, owner setup, web access, apps on a server without them), and no screen makes a request that fails because a feature is local-only.
- **SC-004**: After the server is unreachable for up to 5 minutes and comes back, live chat and inbox updates resume within 10 seconds without the person reloading.
- **SC-005**: Switching between saved accounts takes two clicks from any screen (open the account menu, pick the account), needs no password, and shows the other account within 3 seconds when its server is reachable; switching to This computer is under 1 second.
- **SC-009**: While a server account is active, local scheduled tasks run on time and their notifications arrive, and switching back shows the local workspace with its agents, chats and memory exactly as local Vizier left them.
- **SC-006**: The signed-in session is found only in the OS credential store: inspecting the app window's browser storage shows no session or token.
- **SC-007**: An incompatible server is refused at connect with one message naming both versions, in 100% of attempts; no individual screen fails for version reasons first.
- **SC-008**: An agent on a server with the Web browser connection on completes a browsing turn from the app (page shown, take over, download stored on the server), and the same agent from a browser tab or in a scheduled run has no browser tools.

## Assumptions

- The server edition's existing username-and-password sign-in, capability report and HTTP/WebSocket interface are enough for everything the WebUI does; the server needs no new endpoints; its only additions are offering the Web browser connection kind, an API version in its capability report, and the CI check that keeps that version honest.
- The app and the server may be different releases from now on; the app is built against the API of its own release.
- Keeping local Vizier running while a server account is active costs what it costs today when the app sits in the tray; people who never set up This computer pay nothing.
- Mobile ([#214](https://github.com/vizier-lab/vizier/issues/214)) is not built here, but the piece of the app that talks to a server should not depend on desktop-only things, so a phone build could reuse it.

### Out of scope (first version)

- More than one server connected at the same time, or two accounts shown side by side in separate windows (accounts are saved, one is shown at a time).
- Notifications from server accounts that are not active.
- Apps running on a server edition.
- Offline use or caching of a server's data.
- SSO / OAuth sign-in; only what the server's sign-in offers today.
- A smaller "client only" build of the app without the local engine (worth measuring later, not required).
