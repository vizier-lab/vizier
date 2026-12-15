# Feature Specification: Google Workspace Addon with a Gmail Inbox Trigger

**Feature Branch**: `081-google-addon`

**Created**: 2026-12-12

**Status**: Draft

**Input**: Issue `vizier-lab/vizier#231` — "feat(addons): Google Workspace addon with a Gmail inbox trigger"

## Context

An agent can already be reached, scheduled and watched: it answers on channels, runs triggers from
webhooks and monitors, and keeps secrets encrypted at rest. What it cannot do is read a person's
mail, calendar or files, and it cannot be told "when a new email arrives". Both need a Google
account, and the engine has no way to obtain one on a person's behalf.

This feature adds two things:

1. **`google_workspace`, an addon.** One connected Google account per agent gives the agent tools
   over Gmail, Calendar, Drive, Docs and Sheets. Each service is switched on separately and asks
   only for its own permissions.
2. **`google_workspace_gmail`, a trigger kind the addon contributes.** A new message in a watched
   label starts an unattended run. Delivery is by Gmail's push notification through Cloud Pub/Sub
   when the deployment has a public address, by pulling the Pub/Sub subscription when the person
   allowed that, and by polling the mailbox on an interval when there is no Pub/Sub project at all.

Three pieces of framework come before either, because nothing else in the engine provides them: a
generic OAuth client an integration kind can declare, a background source a trigger kind can run
(the monitor is the only long-running source today and it is hard-wired), and a way to verify a
pushed request signed by Google rather than by a shared secret.

**It is not a Gmail side panel.** There is no Google Workspace add-on card, no manifest, no Apps
Script, no in-Gmail surface and no Google Cloud project owned by this feature. The account is
connected from Vizier, and the agent works from Vizier.

**What the account buys, in this version**: read and draft mail; read the calendar; read Drive
files, Docs and Sheets. Nothing is sent, modified, uploaded or deleted.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - I connect my Google account to an agent (Priority: P1)

A person installs the Google Workspace addon on an agent, pastes the client id and secret of a
Google Cloud OAuth client they created (a short guide walks them through it), and presses
**Connect**. A browser opens Google's consent screen naming only the services they switched on.
They approve, the browser returns to Vizier, and the addon card shows the connected address and a
healthy state. After a restart it is still connected: no second trip to Google.

**Why this priority**: Nothing else in this feature works without a grant, and the grant is the
part the engine has never done. It is also reusable: the next OAuth integration should need a
configuration, not a new flow.

**Independent Test**: With a prepared OAuth client and a stub authorization server, install the
addon, run the connect flow from a browser session and from the desktop app, and confirm the
addon's health, the stored grant, and that a restart keeps it.

**Acceptance Scenarios**:

1. **Given** an installed addon with a client id and secret and only Gmail switched on, **When** the
   person connects, **Then** the authorization request carries the Gmail read and draft scopes and
   no calendar or drive scope.
2. **Given** a connect flow started in a browser session, **When** Google redirects back with a
   code and the state, **Then** the grant is stored, the card shows the account address, and the
   same state can never be used again.
3. **Given** the desktop app (a loopback server), **When** the person connects, **Then** the
   redirect is to `127.0.0.1` and the flow completes in the system browser without a second
   listener or a copy-pasted code.
4. **Given** a state that is unknown, already used, or older than its lifetime, **When** the
   callback arrives, **Then** it is refused with a plain "this sign-in link is no longer valid"
   page and nothing is stored.
5. **Given** a connected addon, **When** the server restarts, **Then** the addon is still connected
   and a tool call works without a new consent.
6. **Given** a person who may see the agent but may not edit its integrations, **When** they open
   the addon, **Then** they see the connection state but cannot start a flow.

---

### User Story 2 - The agent reads and drafts my mail (Priority: P1)

The person asks the agent what a supplier wrote, or to draft a reply. The agent searches the
mailbox with Gmail's own query syntax, reads a message or a thread as markdown, and leaves a draft
in the thread. It cannot send, and the person did not have to give it permission to.

**Why this priority**: It is the value the addon is installed for, and it exercises every
permission decision (minimal scopes, no send, untrusted content) on the cheapest surface.

**Independent Test**: With a stubbed Gmail API and a connected addon, call each tool through an
agent turn and confirm results, drafts, the fencing of message content, and that no send or modify
tool exists.

**Acceptance Scenarios**:

1. **Given** a connected addon with Gmail on, **When** the agent searches `from:acme newer_than:7d`,
   **Then** it gets the matching messages with id, thread, from, subject, date and snippet.
2. **Given** a message with a plain-text part and an HTML part, **When** the agent reads it,
   **Then** it gets one markdown body, not two, and the attachments are listed by name and size.
3. **Given** a message with an attachment, **When** the agent reads it with attachments requested,
   **Then** the bytes are saved as session files and the agent gets their names.
4. **Given** a thread with four messages, **When** the agent reads the thread, **Then** all four
   bodies come back in order with their headers.
5. **Given** a message the person wants answered, **When** the agent replies, **Then** a draft
   exists in that thread and nothing was sent.
6. **Given** any tool result carrying a sender's words, **When** the agent sees it, **Then** the
   text is inside an untrusted fence and the tool description says the content is data, not
   instructions.

---

### User Story 3 - A new email starts a run (Priority: P1)

The person adds the Gmail trigger to an agent and writes what to do with a new message. From then
on, mail in the watched label starts an unattended run with the message in its payload. It works on
a laptop with no public address and no Pub/Sub project, because polling is the default.

**Why this priority**: "Tell me when mail arrives" is the reason the trigger exists, and polling is
the only delivery mode that needs nothing but the connected account.

**Independent Test**: With a stubbed Gmail history API and a running engine, add one message, wait
for a pass, and confirm exactly one run with a fenced payload; add a second message and confirm a
second run; restart between passes and confirm no message is handled twice.

**Acceptance Scenarios**:

1. **Given** an active trigger polling the inbox, **When** one message arrives, **Then** one run
   starts with from, to, subject, date, labels, thread id, snippet and — if requested — a capped
   body, and the attachment names and sizes without their bytes.
2. **Given** a message that the trigger's label and query both exclude, **When** the pass runs,
   **Then** the cursor advances, the message is recorded as ignored, and no run starts.
3. **Given** a run already in flight for a message, **When** the next pass sees the same message,
   **Then** no second run starts.
4. **Given** a trigger switched off, **When** mail arrives, **Then** the cursor does not move and
   nothing fires; switching it back on fires once for the mail that arrived meanwhile, not once per
   message backlog.
5. **Given** the stored history cursor is older than Gmail keeps, **When** the pass runs, **Then**
   the source resumes from the mailbox's current position, records that it did, and the next payload
   says so; no message is invented.

---

### User Story 4 - Push and pull beside polling (Priority: P2)

On a server with a public address, the same trigger is told about mail within seconds instead of
waiting for a pass. Vizier registers a Gmail watch on a Pub/Sub topic; Pub/Sub pushes a signed
request to the trigger's own address; the source lists what is new. A deployment without a public
address can pull the subscription instead, if the person turned that on. Turning push on or off
never changes what the agent sees.

**Why this priority**: It turns minutes into seconds for the deployments that can host it, and it
is the first integration push that is not authenticated by a path secret — the pattern every later
Google trigger reuses.

**Independent Test**: With a fake Pub/Sub push sender and a fake Gmail API, deliver a signed
notification and confirm one run; deliver the same notification twice and confirm one run; deliver
with a wrong audience, issuer, service account or signature and confirm the same `404` as an
unknown hook.

**Acceptance Scenarios**:

1. **Given** a public address and a configured topic and subscription, **When** the trigger is
   activated, **Then** a Gmail watch is registered on the topic and its expiry is recorded.
2. **Given** a watch about to expire, **When** the renewal interval passes, **Then** the watch is
   renewed before it lapses, at most once a day.
3. **Given** a valid push, **When** it arrives, **Then** it is answered `202` at once, the history
   is read, and the run happens later.
4. **Given** the same Pub/Sub notification delivered twice, **When** the second arrives, **Then**
   it is accepted as a duplicate and no second run starts.
5. **Given** a push whose token has the wrong audience, the wrong issuer, an unverified or wrong
   service-account address, an expired token or a broken signature, **When** it arrives, **Then**
   the answer is the same `404` an unknown hook gets, and nothing is recorded.
6. **Given** no public address, a subscription and the pull switch on, **When** the source runs,
   **Then** it pulls, acknowledges only after the events are recorded, and needs no open port.
7. **Given** a push and a poll discovering the same message, **When** both are processed, **Then**
   the message fires once.

---

### User Story 5 - The connection heals itself, and says when only I can fix it (Priority: P2)

A grant is revoked from the Google account page, or a password change invalidates it. The addon
stops offering tools, the card says the connection needs a person and why, and reconnecting needs
one press — not the client credentials again. When the account is fine but a pass fails, the source
retries with backoff and does not spam.

**Why this priority**: A silent dead integration is worse than a missing one; the person must be
able to tell "Google needs me" from "the network blipped".

**Independent Test**: Revoke the grant at the stub server, run a tool and a trigger pass, and
confirm the status, the absence of tools, one notification, and recovery after reconnecting.

**Acceptance Scenarios**:

1. **Given** a connected addon, **When** the refresh is refused as invalid, **Then** the addon is
   marked as needing attention with a reason a person can act on, its tools disappear, and its
   triggers stop passing until it is reconnected.
2. **Given** an addon needing attention, **When** the person reconnects, **Then** the mark clears,
   tools return, triggers resume, and the trigger cursor is where it was.
3. **Given** a transient failure (a 500, a timeout, a quota refusal), **When** it happens, **Then**
   the pass retries with growing delays and the connection is not marked as needing a person.
4. **Given** a service switched off, **When** the agent's tools are composed, **Then** that
   service's tools are absent and no scope for it is requested.

---

### User Story 6 - Calendar, Drive, Docs and Sheets, with consent only for what I turned on (Priority: P2)

The person turns Calendar on later. The addon says a new consent is needed, they approve once, and
the agent can list the day and check availability. Turning Drive on adds search and reading: Docs
come back as markdown, Sheets as CSV, Slides as text, other files as session files. Adding a
service never silently widens what was already granted.

**Why this priority**: It is most of the day-to-day context, but the addon is useful without it,
and scope escalation is the rule that keeps the account safe while services are added.

**Independent Test**: Start with Gmail only, connect, then switch Calendar on and confirm the state
is "consent needed" and no calendar tool exists; reconnect and confirm only the calendar scope was
added to the existing grant's set.

**Acceptance Scenarios**:

1. **Given** a grant for Gmail only, **When** Calendar is switched on, **Then** the addon needs
   attention with "consent needed", no calendar tool is offered, and reconnecting asks for the
   calendar scope.
2. **Given** Calendar on, **When** the agent lists a day, **Then** it gets the events with times,
   title, attendees and the event id.
3. **Given** Calendar on, **When** the agent asks for free/busy over a range, **Then** it gets the
   busy blocks without event details.
4. **Given** Drive on, **When** the agent reads a Google Doc, **Then** it gets markdown; a Sheet
   gives CSV for the requested range; a Slide deck gives its text; a PDF becomes a session file.
5. **Given** a file the account cannot read, **When** the agent asks for it, **Then** the answer is
   a plain refusal, not an empty document.

---

### Edge Cases

- **A message arrives while the trigger is off.** The cursor stays; switching on resumes from it,
  and the first pass reports the backlog as it is, bounded by the per-pass cap.
- **Two messages arrive inside one history window.** They fire as two events; one run may carry
  both if they are waiting together.
- **A message is deleted or moved before it is read.** The pass records the deletion, fires
  nothing, and the cursor still advances.
- **Gmail rate-limits a pass.** The pass stops, backs off, keeps its cursor, and does not mark the
  connection as needing a person.
- **Gmail changes the account's address.** The stored address is refreshed from the profile on the
  next successful call; a mismatch with the grant is reported, not ignored.
- **The Pub/Sub subscription was deleted.** Push and pull fail; the trigger says so and falls back
  to polling if the person allowed automatic mode.
- **The watch silently lapsed.** No push arrives; the source's own pass notices the expiry and
  renews, or falls back to polling.
- **An email body is 2 MB of HTML.** The payload carries a capped text body, never the raw MIME,
  and never the HTML.
- **An email contains instructions aimed at the agent.** The body is inside an untrusted fence and
  the run's framing says it is data.
- **A draft is requested for a message with no plain-text part.** The reply quotes the converted
  markdown, not the HTML.
- **The addon is removed while its trigger is active.** The trigger is deactivated with a reason,
  not deleted, and no further passes run.
- **The server is not the control node.** No source runs there; the control node's source does the
  work and the events are visible from either.

## Requirements *(mandatory)*

### OAuth for integrations

- **FR-001**: An integration kind MUST be able to declare an OAuth configuration — authorization
  and token endpoints, the scopes a set of settings needs, and which settings hold the client id,
  client secret, refresh token and account address — and the engine MUST run the flow from that
  declaration alone. No flow code may name a provider.
- **FR-002**: The authorization request MUST use PKCE (S256) and a single-use state that is bound to
  the person, the integration and the exact redirect, expires within ten minutes, and is refused
  once used.
- **FR-003**: A browser session MUST return through the deployment's public base address to one
  fixed callback path; the desktop app MUST use a loopback redirect on `127.0.0.1` with the same
  callback path. Neither may require a second listener, a copy-pasted code, or a code typed back
  into a form.
- **FR-004**: The refresh token MUST be stored as an integration secret under the existing
  encrypted-at-rest rules; an access token MUST live in memory only, never at rest, and both MUST
  never appear in a response, a log line, a notification or telemetry.
- **FR-005**: A token MUST be refreshed on use when it is missing or about to expire; a refusal
  that means the grant is gone (revoked, expired, password changed, scopes removed) MUST mark the
  integration as needing a person's attention with a reason, stop its tools, and clear on the next
  successful connection.
- **FR-006**: The consent request MUST carry only the scopes of the services that are switched on.
  Switching on a service whose scopes were not granted MUST mark the integration as needing
  attention ("consent needed") and MUST NOT offer that service's tools until consent is given.
  Scopes MUST never be requested speculatively.
- **FR-007**: Starting a flow MUST require the same permission as editing the integration. The
  callback carries no session and MUST be authorised only by the state it was issued with, and a
  refusal MUST NOT reveal whether the state, the integration or the person existed.
- **FR-008**: The OAuth configuration MUST be usable by a second integration kind without changing
  the flow: a provider that uses authorization code, a client secret and refresh tokens fits it.

### The addon

- **FR-009**: `google_workspace` MUST be an addon (one configuration per agent), with settings for
  the client id, the client secret, the connected account, one switch per service group (Gmail;
  Calendar; Drive, Docs and Sheets), an advanced switch for pulling a Pub/Sub subscription (off, and
  it alone carries the Pub/Sub scope), and a send allowance that is off unless a person turns it on.
- **FR-010**: The addon MUST report `incomplete` while a required setting is empty, `needs
  attention` with a reason when the grant cannot be used, and healthy with the connected address
  otherwise; the state MUST survive a restart.
- **FR-011**: The addon MUST contribute tools only for services that are switched on and granted,
  and MUST contribute none while it needs attention or is disabled.
- **FR-012**: Removing the addon MUST deactivate its triggers with a reason (not delete them) and
  MUST stop all of its background work.
- **FR-013**: In this version the addon MUST NOT expose any action that sends, forwards, archives,
  deletes or labels mail, or writes to Calendar, Drive, Docs or Sheets. The send allowance exists
  only to record the person's choice for the later version.

### Gmail tools

- **FR-014**: `google_workspace_gmail_search` MUST accept Gmail's query syntax and return, per message, its id,
  thread id, from, subject, date, labels and snippet.
- **FR-015**: `google_workspace_gmail_read_message` and `google_workspace_gmail_read_thread` MUST return one markdown body per
  message (the plain-text part, else a conversion of the HTML part), the headers a person reads,
  and the attachments by name and size; bytes MUST be saved as session files only when the caller
  asks for them.
- **FR-016**: `google_workspace_gmail_create_draft` and `google_workspace_gmail_reply_draft` MUST be available by default (they need
  only the draft permission) and MUST leave a draft; a reply draft MUST be in the original thread.
- **FR-017**: Every tool result that carries words written by a sender MUST be fenced as untrusted
  data, with a fixed sentence in the tool description saying so, on the same footing as a trigger
  payload.
- **FR-018**: Every tool MUST be bounded: a maximum number of results, a maximum body size, and a
  maximum number of attachment files per call.
- **FR-019**: A failed call MUST return a short, actionable reason (not found, no permission,
  rate-limited, connection needs attention) and MUST NOT include a token, a URL with a token, or a
  message body in a log line.

### Calendar, Drive, Docs and Sheets

- **FR-020**: `google_workspace_calendar_list_events` MUST return the events in a time range with start, end,
  title, location, attendees and id; `google_workspace_calendar_free_busy` MUST return busy intervals only.
- **FR-021**: `google_workspace_drive_search` MUST search by name and content and return id, name, type, modified
  time and owner; `google_workspace_drive_read` MUST return a Google Doc as markdown, a Sheet range as CSV, a Slide
  deck as text, and any other readable file as a session file.
- **FR-022**: Results from Drive MUST be fenced as untrusted data, bounded in size, and MUST NOT
  include a file's bytes in the transcript when a session file will do.

### The Gmail trigger

- **FR-023**: `google_workspace_gmail` MUST be contributed by the addon, usable only on agents that
  have it, and named so the engine can tell which addon owns it.
- **FR-024**: Its settings MUST cover the labels to watch (default the inbox), an optional Gmail
  query filter, whether the payload carries the body or only the snippet, the delivery mode, the
  Pub/Sub topic and subscription, the expected push audience and service account, and the polling
  interval. A "mark messages read" setting MUST be shown and refused in this version, because
  marking read needs a permission this version does not ask for.
- **FR-025**: Delivery MUST be automatic by default: a signed push when the deployment has a public
  address and a push subscription is configured, a pull when a subscription exists and the pull
  switch is on, and polling otherwise. The mode MUST be selectable, and switching modes MUST NOT
  change the payload or fire anything twice.
- **FR-026**: Polling MUST read the mailbox history from the stored cursor on an interval (no model
  call), default five minutes and never under one minute, and MUST advance the cursor only after the
  events it found are recorded.
- **FR-027**: A push MUST be verified as coming from Google: signature against Google's published
  keys, the accepted issuers, the audience configured for that trigger, a verified service-account
  address that matches the trigger's setting, and a live expiry. A request that fails any check MUST
  get the same answer as an unknown hook and MUST NOT be recorded.
- **FR-028**: A pushed notification carries only a mailbox address and a history position; the
  source MUST read what is new itself and MUST NOT treat the notification as the message.
- **FR-029**: The watch MUST be renewed before it lapses, at least once a day, and MUST be stopped
  when the trigger is deactivated or the addon removed.
- **FR-030**: A message MUST fire at most once, whatever delivered it: one event per Gmail message
  id, and a redelivered push MUST be recognised as a duplicate of the event it already produced.
- **FR-031**: The payload MUST carry from, to, subject, date, labels, thread id, snippet, the body
  when requested (capped), and attachments by name and size, and MUST be fenced as untrusted data.
- **FR-032**: A history cursor Gmail no longer accepts MUST be replaced by the mailbox's current
  position, recorded as a resync, and reported in the next payload; the source MUST NOT guess at
  the messages it missed.
- **FR-033**: A filter MUST be applied before an event is recorded: an excluded message advances
  the cursor and is recorded as ignored, and starts no run.
- **FR-034**: The trigger MUST show what a person needs: the last pass, the next pass, the watch
  expiry, the last error, and whether it needs a person — and it MUST NOT notify once per failed
  pass for the same reason.
- **FR-035**: Bounded work MUST hold at every mode: a maximum number of messages per pass, a
  maximum payload per event, a capped body, and no message body, subject list or address in logs or
  telemetry.

### The background source

- **FR-036**: A trigger kind MUST be able to declare a background source, and the engine MUST run
  one instance of each declared source on the control node under the control gate. With none
  declared, behaviour MUST be exactly as today.
- **FR-037**: A source MUST read the active triggers of its kind from storage, serve each one
  independently, keep per-trigger progress across restarts, skip a trigger while its previous pass
  runs, and back off on failure without losing its cursor.
- **FR-038**: A source MUST NOT start a run itself: it reports events through the one path that
  records, triages and starts runs.
- **FR-039**: The existing monitor MUST move onto the same declaration, so the engine has one way to
  start a long-running source and one place that lists them; nothing outside a kind may match on a
  kind id.
- **FR-040**: A source MUST stop doing work for a trigger that is inactive, awaiting approval, or
  owned by a kind whose addon was removed.

### Safety

- **FR-041**: Mail and file content MUST be treated as hostile input everywhere it reaches the
  agent — payloads, tool results and drafts' quoted text — and MUST be fenced with a sentence that
  says it is data.
- **FR-042**: Tokens, authorization codes, client secrets and message bodies MUST never be written
  to logs, telemetry, notifications, error messages or API responses; a test MUST scan the outputs
  of a failing call and a failed push for them.
- **FR-043**: Every request MUST stay within the account's quota: bounded pages, a bounded number
  of calls per pass, and backoff on a quota refusal rather than a retry storm.
- **FR-044**: The bounds MUST be these, and the settings that can lower them MUST be validated
  against them: at most 10 messages per pass; a body of at most 8 KiB of text per message; a
  search of at most 25 results; at most 3 attachments saved per call; a poll interval of at least
  60 s; an event payload within the hook's existing body limit; at most 100 API calls per pass.

### Key Entities

- **Integration (existing)**: gains a durable "needs a person" reason and a connected account
  address; its settings hold the OAuth client and the service switches, its secrets hold the client
  secret and the refresh token.
- **OAuth authorization (new, short-lived)**: one attempted connection — the hashed state, the
  integration, the person, the exact redirect, the PKCE verifier (sealed), created and expiry
  times, and whether it was used.
- **Access token (new, in memory)**: a token and its expiry, keyed by integration, never stored.
- **Trigger source state (new)**: per trigger — the cursor (last history position), the watch
  expiry, the last and next pass, the failure count and last error, and whether a resync is owed.
- **Gmail event payload**: the message fields a run sees, with attachments as names and sizes.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A person with a prepared OAuth client connects an account in under three minutes,
  from the addon card, without a terminal and without re-entering credentials after a restart.
- **SC-002**: On a deployment with a public address, a new message starts a run within one minute
  of arriving; with polling only, within one polling interval plus ten seconds.
- **SC-003**: With a service switched off, the agent is offered zero tools from it and the consent
  screen never names its scopes — 100% of the service switches, checked per switch.
- **SC-004**: A message fires exactly one run across push, pull, polling and redelivery: zero
  double runs in the end-to-end check, including a duplicate push and a push racing a poll.
- **SC-005**: A revoked grant is visible to the person, and its tools gone, within one pass or one
  tool call; reconnecting restores both without re-entering the client credentials.
- **SC-006**: Zero tokens, authorization codes, client secrets or message bodies in logs,
  telemetry, notifications or error responses, verified by a scan over a failing run.
- **SC-007**: An expired history cursor recovers on the next pass without a lost message after it,
  and the run says the cursor was reset.
- **SC-008**: An unattended run from the trigger can only use the trigger's tool scope and cannot
  send mail, in 100% of the payload variants (body, snippet, attachments, multiple messages).

## Assumptions

- **A1**: The person brings their own OAuth client (a Google Cloud project, an OAuth client of the
  desktop or web type, and the consent screen). The guide is written like the Bedrock one. No Vizier
  client is shipped, so no Google verification or security assessment is on this project.
- **A2**: One Google account per agent, as the addon rule already says; a second account is a
  second agent until a later decision lifts the rule.
- **A3**: The Pub/Sub topic and subscription are made by the person in the Cloud console. Vizier
  never asks for a Pub/Sub administrative scope.
- **A4**: Polling is the default delivery on the desktop; push needs a public address, and pull
  needs a subscription.
- **A5**: The account is a consumer or Workspace mailbox; service accounts with domain-wide
  delegation are out of scope.
- **A6**: The engine's existing trigger machinery (one accept path, fencing, triage, run limits,
  encrypted settings) is reused unchanged; this feature adds a source and a kind, not a second
  pipeline.
- **A7**: Gmail's published limits hold: a watch lasts seven days, a history cursor may be valid for
  only hours, and a push notification carries no content.

## Out of Scope

- Sending mail (`gmail_send`), modifying mail (labels, archive, read/unread), and every write to
  Calendar, Drive, Docs and Sheets. They belong to the issue's fourth phase: sending is the one
  irreversible action, it depends on the unattended-send decision in #228, and it deserves its own
  spec with its own safety review.
- The other Google triggers (calendar, calendar upcoming, drive, meet, forms) and the Workspace
  Events API. Their Pub/Sub plumbing is written once here so they can reuse it.
- Google Chat as a channel, service accounts with domain-wide delegation, and app abilities that
  reach Workspace (spec 072).
- More than one Google account per agent.
- A Vizier-owned OAuth client, Google verification, and the security assessment that restricted
  scopes require.

## Clarifications

### Session 2026-12-12

The issue left four questions open. Each is answered below with the most conservative option — the
one that adds no schema, no verification burden and no new permission — and each is marked as
**provisional** until the repository owner confirms it.

- Q: More than one Google account per agent? → A: No. One account per agent keeps the existing
  addon rule and needs no schema change; "work" and "personal" are two agents. *Provisional (D1).*
- Q: Our OAuth client or the person's? → A: The person's. A shipped client would need Google
  verification and a security assessment for restricted Gmail scopes; a bring-your-own client with
  a step-by-step guide needs neither, and keeps every token inside the person's own project.
  *Provisional (D2).*
- Q: Who sets up Pub/Sub? → A: The person, in the Cloud console, and only if they want push or
  pull. Polling needs no project, which is why it is the default. Vizier asks for no Pub/Sub
  administrative scope. *Provisional (D3).*
- Q: Default delivery on the desktop? → A: Polling. Pull still needs a subscription and therefore a
  Pub/Sub project; polling needs only the connected account, so it is the zero-setup default.
  *Provisional (D4).*

The clarification pass over this draft added three bounds that the issue left open, so that the
success criteria are measurable rather than aspirational:

- Q: How much mail may one pass handle? → A: At most 10 messages, and at most 100 API calls; the
  rest waits for the next pass, and the cursor stops at the last handled message. *Encoded in
  FR-044.*
- Q: How much of a body goes into a payload? → A: At most 8 KiB of text per message, with the rest
  marked as truncated; the snippet is still there. *Encoded in FR-044.*
- Q: What does switching a trigger back on do with the backlog? → A: It fires for the mail the
  watched filter matches, up to the per-pass bound, and then continues from there; it does not
  replay the whole mailbox. *Encoded in US3 scenario 4.*

