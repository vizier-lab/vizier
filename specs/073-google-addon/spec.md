# Feature Specification: Google Workspace Add-on for Gmail

**Feature Branch**: `073-google-addon`

**Created**: 2026-12-03

**Status**: Draft

**Input**: User description: "A Google Workspace add-on (a side panel in Gmail) that becomes Vizier's face inside Gmail: read the context of the open email, ask a Vizier agent to summarise it, reply to it or draft a reply, and have the result come back to Gmail as a draft. Incoming email reaches Vizier through Google Cloud Pub/Sub, never IMAP: Gmail `users.watch` on a Pub/Sub topic, `history.list` with a stored `historyId` for incremental sync, and an HTTP push endpoint in Vizier that verifies Google's OIDC JWT (audience, issuer, service-account email), deduplicates per `messageId`, renews `watch` before the 7-day expiry and calls `stop` on disconnect. Auth, marketplace deployment, multi-user mapping, Pub/Sub quotas, at-least-once retries and the missed-notification fallback must all be decided in the spec."

## Context

Vizier already has a face in Discord and Telegram: a channel connection belongs to one agent, an incoming
message becomes a turn in a conversation, and the reply goes back where it came from (specs 016, 017,
069). Gmail is the third place people actually work, and it has no such face.

The two halves of this feature are deliberately different:

- **The panel** is what a person touches: a card in Gmail's side panel, drawn by Google from JSON that
  Vizier serves. It can read the message that is open, ask an agent about it, and put the agent's answer
  into the thread as a draft. Nothing about it needs a standing connection to Google.
- **Ingestion** is what makes Vizier know mail arrived while nobody is looking. Gmail pushes a
  notification to a topic; Pub/Sub pushes it to Vizier; Vizier asks Gmail what changed since the last
  `historyId` it stored. There is no IMAP, no polling of mailboxes, and no long-lived socket to Google.

Those two halves can be adopted separately, and that shapes the whole design: a deployment may run the
panel only (no Pub/Sub, no server-side mail), and the panel must still work. A deployment that turns on
ingestion gets notified mail, automatic drafts and reconciliation, at the cost of the restricted-scope
obligations described below.

**The compliance fork, stated plainly.** Reading a mailbox from a server — which `users.watch` requires —
needs a *restricted* Gmail scope. Google requires OAuth verification plus an annual security assessment
(AL1/AL2, formerly described as "CASA tiers") for a publicly distributed app that holds restricted
scopes. Vizier is self-hosted software, so three deployment shapes exist and the spec must not pretend
otherwise:

1. **Bring your own OAuth client** (recommended default): each operator creates a Google Cloud project,
   an OAuth client and a Pub/Sub topic under their own organisation, pastes the client id/secret and the
   topic into Vizier, and the app is *internal* to that project. No public review, no annual assessment,
   no third-party data processor.
2. **Private Marketplace listing** in the operator's own domain, admin-installed.
3. **Vendor-owned public client** with a Marketplace listing: full verification, annual security
   assessment, a hosted test instance for reviewers, and a privacy policy naming the vendor as the data
   controller.

The feature supports shape 1 and shape 2 without code changes; shape 3 is an operational choice, and the
capability report says which shape a deployment is in. This is decision D1 in `research.md` and needs
approval before planning locks it in.

### What the panel is, and is not

The panel is a **card list**, not a web view: Google renders it, so there is no HTML, no CSS and no
client-side script. Interaction is a button press or a text field that calls Vizier again. A card that
takes longer than the add-on's execution budget cannot "keep loading" — it must answer with what it has
and offer a Refresh. That constraint is why the design is *start, then read*: an ask starts a turn, the
card says the turn is running, and the next render shows the answer (or the draft it produced).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Ask Vizier about the email that is open (Priority: P1)

A person opens a customer email in Gmail and the Vizier panel is already there. It names the agent it
will ask and shows the subject and sender of the message it can see. They press **Summarise**; a moment
later the card shows a short summary and the thread's open questions. They press **Draft a reply** and
write one line of instruction ("decline politely, offer next Tuesday"). A draft appears in the thread,
addressed to the sender, quoting the original — unsent, waiting for them to edit and send from Gmail
itself.

**Why this priority**: This is the whole point of the feature, and it works with nothing but the panel —
no Pub/Sub, no watch, no stored mail. If only this shipped, Vizier would already be useful inside Gmail.

**Independent Test**: With a mailbox connected in "panel only" mode, open any message, press Summarise,
and see a summary of *that* message; press Draft a reply and find a draft in the thread whose body
follows the instruction and quotes the original. Nothing is sent.

**Acceptance Scenarios**:

1. **Given** a linked Google account and a connected agent, **When** the person opens a message, **Then**
   the panel shows the agent's name, the message's sender and subject, and the actions Summarise, Draft a
   reply and Ask.
2. **Given** the panel on a message, **When** the person presses Summarise, **Then** the summary is of the
   open message and its thread, and the card says which agent produced it.
3. **Given** a summary is on screen, **When** the person presses Refresh, **Then** the card re-reads the
   turn's state and shows the final answer if it has finished, without starting a second turn.
4. **Given** the person types an instruction and presses Draft a reply, **When** the turn completes,
   **Then** exactly one draft exists in the thread, it is a reply to the newest message, and the card
   offers to open it.
5. **Given** a draft Vizier created, **When** the person edits and sends it from Gmail, **Then** Vizier
   does not send anything itself and does not treat the sent message as new incoming mail.
6. **Given** the person presses Draft a reply twice with the same instruction, **When** both complete,
   **Then** the thread still holds one Vizier draft for that request (the second updates the first).
7. **Given** the add-on's execution budget runs out before the turn finishes, **When** the card returns,
   **Then** it says the agent is still working and offers Refresh, and the turn keeps running.

---

### User Story 2 - Connect a mailbox so new mail reaches Vizier (Priority: P1)

In Vizier's settings the person presses **Connect Google account**, signs in with Google, approves the
scopes the page lists, and picks the agent the mailbox belongs to. The connection card then reads
"watching", with the time the current watch expires. From that moment, a new email shows up in Vizier's
inbox within seconds, on the thread's own conversation, without anyone opening Gmail.

**Why this priority**: Without ingestion the panel is a manual tool; the value of "Vizier knows mail
arrived" is the reason this feature exists at all.

**Independent Test**: Connect a mailbox, send it an email from another account, and see the notification
in Vizier and a new conversation for that thread, with the message's sender and subject, while Gmail is
closed.

**Acceptance Scenarios**:

1. **Given** no connection, **When** the person opens Settings › Integrations and chooses Google, **Then**
   the form lists the scopes to be granted in plain language and the Cloud resources the operator must
   create, and refuses to save until they exist.
2. **Given** a completed consent, **When** the connection is saved, **Then** Vizier registers a watch,
   stores the returned history position and expiry, and shows "watching" with that expiry.
3. **Given** a watching connection, **When** a new message arrives in the mailbox, **Then** a notification
   appears in Vizier within ten seconds at the median, naming the sender and subject.
4. **Given** the same notification delivered twice by Pub/Sub, **When** both arrive, **Then** exactly one
   event and one notification exist for that message.
5. **Given** an email with a 20 MB attachment, **When** it is ingested, **Then** the event records the
   attachment's name, type and size but not its bytes, and nothing fails.
6. **Given** a message in a label the connection excludes, **When** it arrives, **Then** no event is
   recorded.
7. **Given** the mailbox receives no notifications for fifteen minutes, **When** the reconciliation runs,
   **Then** mail that arrived in the gap is found by history and ingested, and the card's cursor age
   returns to normal.

---

### User Story 3 - The agent answers on its own (Priority: P2)

The connection's policy is **draft a reply**. A new customer email arrives; Vizier starts a turn on the
thread's conversation, the agent reads the thread with its Gmail tools, writes a reply, and files it as a
draft. The person gets one notification: "Draft ready — Acme renewal". They open Gmail, read it, change a
sentence, send.

**Why this priority**: This is the automation people actually want from an email assistant, but it is
useless (and expensive) before ingestion and drafts work, so it comes after them.

**Independent Test**: Set the policy to draft replies, send a question to the mailbox, and find a draft
reply in the thread plus one notification — with no action taken in Gmail.

**Acceptance Scenarios**:

1. **Given** a connection whose policy is draft a reply, **When** a new inbound message arrives, **Then**
   one turn runs on that thread's conversation and its answer becomes one draft.
2. **Given** a connection whose policy is notify only (the default), **When** a message arrives, **Then**
   the event and notification are recorded and no model call is made.
3. **Given** a thread with three new messages delivered in one batch, **When** ingestion runs, **Then**
   the agent is asked once for the thread, not once per message.
4. **Given** the person sent the message themselves, **When** it is ingested, **Then** no turn and no
   draft are produced.
5. **Given** a draft the person already edited by hand, **When** a later automatic turn would write the
   same thread, **Then** Vizier does not overwrite a draft it did not create.
6. **Given** the model call fails, **When** the turn ends in error, **Then** the connection's status names
   the failure once, the notification says no draft was made, and the next message is still ingested.

---

### User Story 4 - The connection stays healthy, and says so (Priority: P2)

Three weeks later the watch has been renewed every day without anyone noticing. One morning the operator
revokes the OAuth grant; within one renewal cycle the card reads "needs authorisation", says what to do,
and the inbox stops claiming the mailbox is watched. When the person reconnects, ingestion resumes from
the last position it had, and mail that arrived meanwhile is found by reconciliation.

**Why this priority**: A watch that silently lapses is worse than no watch, because the person believes
mail is being seen when it is not.

**Independent Test**: Revoke the grant in the Google account, wait for the next renewal, and see the
connection turn "needs authorisation" with one notification; reconnect and see the gap filled.

**Acceptance Scenarios**:

1. **Given** a watching connection, **When** the expiry is less than a day away, **Then** the watch is
   renewed and the stored expiry moves forward, with no notification.
2. **Given** a revoked or expired grant, **When** renewal fails, **Then** the connection reads "needs
   authorisation", one notification is raised for the episode, and no further attempts are made until the
   person acts.
3. **Given** a connection that was un-watched for two days, **When** it is reconnected, **Then** the
   history gap is reconciled and the messages in it are ingested once each.
4. **Given** a history position older than Gmail will serve, **When** reconciliation asks for it, **Then**
   Vizier performs one full reconciliation over a bounded window, records how many messages it recovered,
   and resumes incremental sync.
5. **Given** the person presses Disconnect, **When** it completes, **Then** the watch is stopped, the token
   is deleted, the card returns to "not connected", and existing conversations and drafts are untouched.
6. **Given** Vizier is stopped while a notification is in flight, **When** it starts again, **Then** the
   notification is either processed once or recovered by reconciliation — never lost silently.

---

### User Story 5 - Install it on a self-hosted deployment (Priority: P3)

An operator follows the documentation: creates a Cloud project, enables the Gmail API and Pub/Sub,
creates a topic and a push subscription pointed at their Vizier URL, creates a service account for push
authentication, and fills in Vizier's configuration. They deploy the add-on manifest from the repository,
restrict it to their domain, and install it for themselves. The whole thing takes one sitting.

**Why this priority**: Without a documented installation nobody can use the feature, but it is operational
work that follows the code.

**Independent Test**: On a fresh deployment, follow the page end to end, install the add-on privately, and
complete Story 2's independent test.

**Acceptance Scenarios**:

1. **Given** a deployment with the Google configuration absent, **When** anyone opens the Google
   integration form or calls the panel endpoint, **Then** the feature reports "not configured", no route
   is offered, and the rest of Vizier is unaffected.
2. **Given** a configured deployment, **When** the operator opens the setup page, **Then** it names every
   Cloud resource, scope and URL to configure, with the exact values this deployment needs.
3. **Given** an installation, **When** the operator checks the capability report, **Then** it says the
   feature is available and which distribution shape (own client / private listing / public) it is in.
4. **Given** a manifest built from the repository, **When** it is validated by the operator, **Then** its
   entry points point at the deployment's own URLs and it requests only the scopes the chosen mode needs.

---

### User Story 6 - See and manage it in Vizier (Priority: P3)

The connection card is a real page, not a form that forgets: it shows the mailbox, the agent, the policy,
watch state and expiry, the last history position and how old it is, the count of messages ingested
today, and the last error with its time. The same data is available over the API for operators who script
their monitoring.

**Why this priority**: It is what makes the feature operable, and it depends on everything above.

**Independent Test**: With a connected mailbox, ingest a few messages, break the grant, and watch the card
report each state without opening logs.

**Acceptance Scenarios**:

1. **Given** a connection, **When** the person opens it, **Then** the card shows mailbox, agent, policy,
   watch state, expiry, cursor age, today's ingested count and last error.
2. **Given** another person's connection, **When** a person without the all-agents permission requests
   it, **Then** the answer is the same refusal as for an unknown connection.
3. **Given** a connection with an error, **When** it recovers, **Then** the stale error is cleared and the
   card returns to "watching" without a restart.

---

### Edge Cases

- **A forged or stale push token.** A request whose signature, issuer, audience, service-account email or
  expiry does not check out is refused before its body is read, and the refusal is counted per address.
- **Replayed notification.** The same Pub/Sub message is delivered five times; one event exists.
- **Notification for an unknown mailbox.** The mailbox was disconnected between publish and delivery: the
  push is acknowledged (so Pub/Sub stops retrying) and counted as ignored.
- **Stale history position.** Gmail answers 404 for the stored position; the connection falls back to one
  bounded full reconciliation instead of retrying forever.
- **Watch expired while Vizier was down.** On startup the connection renews first, then reconciles, and
  reports the gap it filled.
- **A very large message.** A 25 MB message with a ZIP attachment is ingested as metadata; the body is
  fetched only when an agent or the panel asks for it, and the fetch is size-capped.
- **Unicode, RTL and unusual headers.** A subject in Arabic with an encoded-word header, a body in
  Japanese, and a sender with a display name in Devanagari survive into the conversation and into the
  draft unchanged.
- **Gmail rate limiting.** A burst of notifications over a per-user budget makes Vizier back off and
  retry; nothing is dropped, and the card shows the delay rather than an error.
- **Disconnect mid-turn.** A turn running for a disconnected mailbox finishes, its answer stays in the
  Vizier conversation, and no draft is attempted (or the attempt is reported, not retried forever).
- **A Google user with no Vizier account.** Opening the panel shows a card that explains and offers a
  one-time linking code; nothing else is exposed, and no mailbox data is read.
- **Two connections to one mailbox.** Only one watch is active; the other connection is marked "passive"
  and still serves the panel from the stored grant.
- **A shared or delegated mailbox.** Out of scope for v1, and the setup page says so rather than half
  working.
- **The person replies from Gmail to Vizier's own draft.** The sent message is recognised as the person's
  and does not start a turn.

## Requirements *(mandatory)*

### Functional Requirements

**Availability and scope**

- **FR-001**: The feature MUST be an opt-in build capability, off in the default build, and a deployment
  without its configuration MUST behave exactly as it does today.
- **FR-002**: A deployment MUST be able to offer the panel without offering ingestion, and the panel MUST
  work in that mode.
- **FR-003**: The capability report MUST state whether the feature is available and which distribution
  shape the deployment is in (own OAuth client, private listing, public listing).
- **FR-004**: Vizier MUST NOT create, modify or delete Google Cloud resources on the operator's behalf;
  the setup page MUST name every resource the operator has to create.
- **FR-005**: Incoming mail MUST be discovered through Gmail's change notifications; IMAP, POP and
  periodic full-mailbox polling MUST NOT be used.

**Linking and identity**

- **FR-006**: A person MUST link a Google account to their Vizier account by completing Google's consent
  screen in the WebUI; the link MUST NOT be creatable by typing an address.
- **FR-007**: A linked mailbox MUST belong to exactly one agent, and the connection MUST record which.
- **FR-008**: A Google user who is not linked MUST be shown a linking card carrying a one-time code, and
  no message content MUST be read for them.
- **FR-009**: The stored grant MUST be encrypted at rest, MUST never appear in any API response, log line,
  telemetry attribute or error message, and MUST be deleted when the connection is disconnected.
- **FR-010**: The scopes requested MUST be the minimum for the mode in use, MUST be listed in plain
  language before consent, and MUST be re-checked when the grant is used.
- **FR-011**: One Vizier user MUST be able to link one Google account per deployment, and a deployment
  MUST support several unlinked users at once, each isolated from the others.

**The panel**

- **FR-012**: The panel MUST show, for the open message, at least its sender, subject and a short snippet,
  and the agent that will be asked.
- **FR-013**: The panel MUST offer Summarise, Draft a reply, and a free-text ask, and MUST offer
  **Draft with Vizier** while a message is being composed.
- **FR-014**: An ask MUST start a turn and return a card that says the turn is running, with a Refresh
  action that re-reads the turn's state without starting a second turn.
- **FR-015**: A finished ask MUST show the agent's answer in the card, and a finished Draft a reply MUST
  also file exactly one draft in the thread.
- **FR-016**: The panel MUST NOT send mail. Every agent answer that leaves Vizier for Gmail MUST be a
  draft.
- **FR-017**: The panel MUST report a refusal or a failure in one plain sentence, without model or tool
  error text, and without leaking content.
- **FR-018**: The panel MUST offer a homepage card when Gmail opens with no message selected, listing the
  mailbox's threads with recent Vizier activity.

**Ingestion**

- **FR-019**: Connecting a mailbox MUST register a change notification for it against the deployment's
  configured topic and MUST store the returned history position and expiry.
- **FR-020**: The push endpoint MUST verify the notification's signed identity — signature, issuer,
  audience, service-account address and expiry — before reading the body, and MUST refuse everything else.
- **FR-021**: Ingestion MUST be idempotent per notification identifier: a redelivery MUST NOT create a
  second event, turn, notification or draft.
- **FR-022**: Ingestion MUST also be idempotent per Gmail message: the same message MUST NOT be ingested
  twice even when two different notifications cover it.
- **FR-023**: Changes MUST be read incrementally from the stored history position, never from the position
  named in the notification.
- **FR-024**: The stored position MUST advance monotonically; a notification naming an older position MUST
  NOT move it backwards.
- **FR-025**: When the stored position is too old to serve, Vizier MUST perform one bounded full
  reconciliation, report what it recovered, and resume incremental sync from the new position.
- **FR-026**: Vizier MUST reconcile on a schedule and at startup, so a notification that never arrived is
  still discovered, and the connection's status MUST say when it last reconciled.
- **FR-027**: The change notification MUST be renewed before it expires, and the stored expiry MUST be
  treated as authoritative; a failed renewal MUST mark the connection "needs authorisation" and raise one
  notification per episode.
- **FR-028**: Disconnecting MUST stop the notification and delete the grant; reconnecting MUST resume from
  the stored position and reconcile the gap.
- **FR-029**: At most one active notification MUST exist per mailbox even when several connections name
  it; the others MUST be marked passive and still serve the panel.
- **FR-030**: Ingested messages MUST record sender, recipients, subject, timestamp, thread, labels,
  snippet, and attachment names/types/sizes; message bodies MUST be fetched only when needed and MUST be
  size-capped.

**Turns and drafts**

- **FR-031**: Each Gmail thread MUST be its own conversation per connection, and a later message in the
  same thread MUST continue that conversation.
- **FR-032**: The connection MUST have a policy of **notify only** (the default, no model call) or
  **draft a reply** (one turn per new inbound message in a thread).
- **FR-033**: Vizier MUST NOT start a turn for a message the linked person sent, a draft, a chat, or a
  label the connection excludes.
- **FR-034**: A draft Vizier writes MUST be a reply in the thread, MUST quote the original, MUST preserve
  the original subject and thread headers, and MUST be created once per turn.
- **FR-035**: A draft MUST carry both a plain-text and a rich-text rendering, and MUST preserve non-ASCII
  text, right-to-left text and emoji in headers and body.
- **FR-036**: Attachments MUST NOT be attached to a draft automatically; the draft MUST say what was
  omitted when the agent referred to one.
- **FR-037**: Vizier MUST NOT overwrite or delete a draft it did not create, and MUST NOT send, delete or
  permanently destroy mail.
- **FR-038**: A failed draft MUST leave the agent's answer in the Vizier conversation and MUST be reported
  as a failed draft, not as a failed turn.
- **FR-039**: An agent working on a mail conversation MUST have tools to read the thread, search the
  mailbox, list labels and create a draft, and MUST NOT have a tool that sends mail.

**Security, privacy and operations**

- **FR-040**: No message body, subject, address or agent answer MUST appear in logs, traces or metrics;
  identifiers MAY.
- **FR-041**: The push endpoint MUST be rate limited per source address, MUST bound the body it reads, and
  MUST acknowledge unknown mailboxes so retries stop.
- **FR-042**: Only the linked person and holders of the all-agents permission MUST see a connection's
  details; another person's connection MUST answer exactly like an unknown one.
- **FR-043**: The connection's stored state MUST survive a restart, and a restart MUST NOT duplicate or
  lose an event.
- **FR-044**: Every failure mode MUST be visible as a connection status with a time and a next step, never
  as a silent stall.
- **FR-045**: The feature MUST ship with a setup page, an add-on manifest template parameterised by the
  deployment's URLs, and one end-to-end check that runs without Google's servers.

### Key Entities

- **Google connection**: a linked mailbox. Holds the Google address, the owning Vizier person, the agent,
  the policy, the granted scopes, the encrypted grant, and its state (watching, passive, needs
  authorisation, disconnected, not configured).
- **Watch state**: the current notification registration: expiry, the position it was registered at, the
  last renewal's outcome and time.
- **History position**: the last position Vizier has read up to, when it was read, and whether it is
  incremental or came from a full reconciliation.
- **Mail event**: one Gmail message Vizier has seen: its identifiers, thread, sender, recipients, subject,
  time, labels, snippet, attachment metadata, which notification produced it, and what Vizier did with it
  (recorded, turn started, draft created, ignored and why).
- **Notification delivery**: one push Pub/Sub delivered, keyed by its identifier, so a redelivery is
  recognised before any work is done.
- **Mail conversation**: the Vizier conversation for one Gmail thread: the turns, the drafts it produced
  and their Gmail draft identifiers.
- **Add-on card request**: one render request from Gmail, with the Google identity it was signed with, the
  message it concerns, the person it maps to, and the card returned.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A person who has connected a mailbox can get a summary of the open message in under 20
  seconds at the median, without leaving Gmail.
- **SC-002**: A requested reply draft exists in the thread for at least 95% of requests, and no request
  ever sends mail.
- **SC-003**: New mail appears in Vizier's inbox within 10 seconds at the median and 60 seconds at the
  95th percentile after Gmail accepts it, while Gmail is closed.
- **SC-004**: Zero duplicate events, turns, notifications or drafts across 1,000 replayed notifications
  and 100 concurrent deliveries.
- **SC-005**: No connection goes more than 24 hours without a valid notification registration during a
  30-day soak, and no gap in ingested mail is reported.
- **SC-006**: A mailbox that received mail while Vizier was stopped recovers 100% of that mail within one
  reconciliation cycle of starting.
- **SC-007**: A forged, expired or wrong-audience push is refused 100% of the time in the security test
  set, and never touches the database.
- **SC-008**: A technician who has never seen the project can complete the setup page and install the
  add-on privately in under 45 minutes.
- **SC-009**: After a grant is revoked, the connection is reported "needs authorisation" within two
  renewal cycles, with exactly one notification.
- **SC-010**: A 20 MB message and a message with Arabic, Japanese and Devanagari text both complete
  ingestion and drafting with no manual repair.

## Assumptions

- The operator can create a Google Cloud project and a Pub/Sub topic, and can edit Vizier's configuration;
  an operator who cannot is out of scope for v1.
- Vizier is reachable over public HTTPS for the push endpoint; a deployment behind a private network is
  documented as unsupported for ingestion, while the panel still works.
- One Google account maps to one Vizier person, and a person has at most one linked Google account per
  deployment.
- The default ingestion policy is notify-only, because a draft per incoming message costs a model call per
  message and would surprise an operator who only wanted the panel.
- Replies are always drafts; Vizier never sends mail, and therefore never needs a send permission.
- Shared and delegated mailboxes, Gmail delegation, and Google Groups addresses are out of scope for v1.
- The add-on is delivered as a Google Workspace add-on with an HTTP backend, so no Apps Script deployment
  is required; the manifest lives in this repository and is installed by the operator.
- Mail content seen by Vizier obeys the deployment's existing retention rules; deleting a conversation
  deletes its stored events and bodies.

## Clarifications

### Session 2026-12-03

- **Q: Which add-on runtime?** → A: An HTTP add-on whose cards Vizier serves as JSON, not an Apps Script
  add-on. It keeps the agent, the tools and the data in one process, needs no second deployment surface,
  and lets the card call the same service layer as the rest of Vizier. Apps Script's 30-second execution
  budget applies either way and is what forces start-then-refresh.
- **Q: Which OAuth scopes, and what does each mode cost?** → A: Panel only: the two message/action scopes
  for the open message plus identity. Ingestion: one restricted scope that covers read, labels and drafts.
  Restricted means verification and an annual assessment *if the app is public*; the recommended shape is
  the operator's own Cloud project, where the app is internal. The spec records the cost rather than
  hiding it.
- **Q: Does ingestion need a send permission?** → A: No. Answers become drafts. Send is out of scope, and
  an agent has no tool that sends.
- **Q: What does a new email do by default?** → A: It is recorded and notified; a turn runs only when the
  connection's policy says draft a reply, which is opt-in per connection.
- **Q: How is a Google user mapped to a Vizier person?** → A: By an explicit link made in the WebUI
  through Google's consent, never by an address typed into a form. An unlinked user sees a code and a
  link, and no message content is read for them.
- **Q: What happens to a notification for a mailbox that no longer exists in Vizier?** → A: It is
  acknowledged and counted as ignored. Retrying it forever would burn the subscription's quota and hide
  the real failures.
- **Q: Is Apps Script or a Marketplace listing required?** → A: No. The manifest is a repository artifact;
  a private listing or an internal app is the supported default, and a public listing is an operational
  decision with its own obligations.
