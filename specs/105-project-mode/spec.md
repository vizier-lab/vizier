# Feature Specification: Project Mode

**Feature Branch**: `105-project-mode`

**Created**: 2026-12-31

**Status**: Draft

**Input**: User description: "Project Mode — a chat-first project workspace with optional progressive spec-driven development, transparent requirement provenance, multi-tab review (with Structured/Markdown and File/Diff modes), embedded browser preview, quote-reply into chat, a non-disruptive live activity strip above a persistent composer, project skills and instructions discovery, file-defined permission presets (`.vizier/settings.json`), branch/worktree awareness, `@` mentions, multiple sessions per project, and external edit synchronization."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Chat-First Project Workspace with Persistent Composer (Priority: P1)

A user opens a project workspace tied to a local folder or repository and collaborates with an AI agent in a single continuous conversation. From the main workspace, the user can switch between **Chat**, **Review**, and **Browser** views while keeping the message composer anchored at the bottom. Sending a message while in **Review** or **Browser** does not yank the user away from what they are reading or cover the screen with a popup; instead, the message is posted to the main Chat thread and the **Chat** tab shows an unread counter when the agent responds.

**Why this priority**: This is the foundational interaction loop of Project Mode. Every other capability (reviewing files, inspecting specs, previewing the app, quoting feedback) depends on a calm, single-thread chat experience that never loses the user's place.

**Independent Test**: Open a project, send a message from the **Chat** tab, switch to **Review**, send a second message from the persistent composer, and verify the user remains on **Review** while the **Chat** tab increments its unread indicator when the agent replies.

**Acceptance Scenarios**:

1. **Given** a user is in a project workspace, **When** they view the main area, **Then** they see three primary tabs (**Chat**, **Review**, **Browser**) and a persistent composer at the bottom across all three tabs.
2. **Given** a user is on the **Review** or **Browser** tab, **When** they send a message using the composer, **Then** the user stays on their current tab, the message is appended to the **Chat** thread, and an unread indicator (`Chat · N`) appears on the **Chat** tab when new agent messages arrive.
3. **Given** unread agent replies exist on the **Chat** tab, **When** the user switches to **Chat**, **Then** the unread indicator clears and the new messages are visible in chronological order.

---

### User Story 2 - Multi-Tab Review Surface with Mode Toggles & Unified Side Panel (Priority: P1)

A user inspects specifications, plans, and project source files inside a full-bleed **Review** surface that supports multiple open tabs (each individually closeable). A right-hand side panel provides three focused views—**Spec**, **Files**, and **Terminal**—so the user can jump to any spec artifact, requirement-linked task, or changed file without leaving the workspace. Code files default to a full-file view with subtle gutter indicators for added and modified lines, with a toggle to switch to a focused diff view; specification files offer a toggle between a structured requirement view and raw markdown.

**Why this priority**: Reviewing what the agent is proposing and changing is the core reason a project workspace exists beyond plain chat. Making files, diffs, specs, and terminal output one click away without visual clutter is essential for an MVP.

**Independent Test**: Open a code file from the **Files** side-panel tab, verify it opens in **Review** in **File** mode with change-gutter indicators, toggle to **Diff** mode, open `spec.md` from the **Spec** side-panel tab, toggle between **Structured** and **Markdown** modes, and close an individual review tab.

**Acceptance Scenarios**:

1. **Given** a user is in a project workspace, **When** they inspect the right-hand side panel, **Then** they see three tabs: **Spec** (listing spec artifacts and requirement-linked tasks), **Files** (a unified file tree showing modified/added badges and line-change counts), and **Terminal**.
2. **Given** a user clicks a code file in **Files**, **When** it opens in the **Review** surface, **Then** it opens as a closeable tab defaulting to **File** mode with line-level change gutter indicators, and a `File | Diff` toggle at the right end of the tab bar switches to a diff view.
3. **Given** a user clicks `spec.md` in **Spec**, **When** it opens in **Review**, **Then** a `Structured | Markdown` toggle at the right end of the tab bar lets the user switch between the structured requirement view and raw markdown.
4. **Given** multiple artifacts are open in **Review**, **When** the user closes a tab, **Then** only that tab closes and focus moves cleanly to an adjacent open tab (or an empty-state prompt if none remain).

---

### User Story 3 - Quote-Reply Feedback Directly into Chat (Priority: P2)

While reading a specification, plan, code file, or live browser preview, the user highlights a passage and clicks a floating **Quote** action. The quoted snippet attaches as a removable chip above the persistent composer. When the user sends their message, it lands in the main **Chat** thread with a clickable reference (`↳ file: "…"`) that jumps back to the exact artifact and location—eliminating the need for a separate comments or review-threads system.

**Why this priority**: Inline commenting systems fragment context between "chat" and "review comments." Quote-reply keeps a single source of truth in the conversation while making targeted feedback effortless.

**Independent Test**: Highlight a line in **Review** (or text in **Browser**), click **Quote**, verify the quote chip appears above the composer, send a message, switch to **Chat**, and click the reference line to verify it navigates back to the quoted artifact.

**Acceptance Scenarios**:

1. **Given** a user highlights text inside **Review** or **Browser**, **When** the selection completes, **Then** a floating **Quote** button appears near the selection.
2. **Given** the user clicks **Quote**, **When** the quote is captured, **Then** a removable quote chip showing the source artifact and excerpt appears above the persistent composer and focus moves to the composer input.
3. **Given** a quote chip is attached, **When** the user sends a message, **Then** the message appears in **Chat** with a clickable reference line linking back to the quoted artifact, and the quote chip clears from the composer.

---

### User Story 4 - Non-Disruptive Live Activity and Answers in Place (Priority: P2)

When the user is on the **Review** or **Browser** tab and the agent is actively working (reading files, running tests, or finishing a reply), a single-line live activity strip sits directly above the persistent composer. It shows the agent's current step in real time and offers a `View in Chat →` action to jump straight to the conversation when the user wants full detail.

**Why this priority**: Because sending from **Review** or **Browser** intentionally keeps the user on their current tab without popups, the user still needs ambient awareness of whether the agent is working, blocked on a decision, or finished.

**Independent Test**: While on the **Review** tab, send a message from the composer and observe the single-line activity strip above the composer update through active work states to completion, then click `View in Chat →` to jump to **Chat**.

**Acceptance Scenarios**:

1. **Given** the user is on **Review** or **Browser**, **When** the agent is working, **Then** a single-line activity strip appears directly above the composer displaying the current status and a `View in Chat →` action without obscuring the review or browser content.
2. **Given** the agent transitions through steps (e.g., reading a file, running tests, completing a reply), **When** each step occurs, **Then** the activity strip updates in place to reflect the latest state.
3. **Given** the user is on the **Chat** tab, **When** the agent is working, **Then** the activity strip is hidden because live activity is already visible inline in the chat thread.
4. **Given** the user is on **Review** or **Browser**, **When** the agent needs a permission or an answer, or the project's settings changed, **Then** a card in the strip's place shows exactly what is asked with all of its answers, and answering leaves the user on the same tab, file and scroll position.
5. **Given** several requests wait, **When** the user answers one, **Then** the next takes its place (what blocks the agent first, project settings last), and a double-click on the first never answers the second.
6. **Given** a request card covers part of the content, **When** the user makes it smaller, **Then** it becomes one line that still says something waits; it cannot be dismissed.

---

### User Story 5 - Optional, Progressive Spec-Driven Development with Transparent Provenance (Priority: P2)

Small or straightforward changes run directly from chat without requiring a specification. For larger or higher-risk changes, the agent may propose creating a spec (at most once per task, never forcing it), or the user can request a spec at any time. When a spec exists, every requirement displays *How we will know* (its verification criteria) and *Why Proven* / *Why Needs you* (transparent provenance tied to concrete evidence such as passing test runs, commits, or explicit user decisions—never unverified agent claims).

**Why this priority**: Enforcing specs on every tiny edit creates friction, while hiding how a requirement became "done" erodes trust. Progressive opt-in plus verifiable provenance makes specs genuinely useful for both quick fixes and complex features.

**Independent Test**: Execute a small change without creating a spec and confirm no spec is forced; then initiate a spec-backed task, inspect a requirement in **Review (Structured)**, and verify it displays its verification criteria and concrete provenance for its current status (`Proven` vs `Needs you`).

**Acceptance Scenarios**:

1. **Given** a user asks for a small, low-risk change in **Chat**, **When** the agent executes it, **Then** the workflow completes without requiring or creating a spec.
2. **Given** a user asks for a larger or risky change, **When** the agent proposes a spec, **Then** the user can accept or decline in one step, and declining proceeds directly without repeated prompts for the same task.
3. **Given** a spec exists with requirements, **When** the user views it in **Structured** mode, **Then** each requirement displays its verification criteria (*How we will know*) and a status provenance explanation (*Why Proven* or *Why Needs you*) backed by actual verification events (test runs, commits, or explicit user decisions) rather than agent self-assertions.

---

### User Story 6 - Embedded Browser Preview (Priority: P3)

A user switches to the **Browser** tab to inspect a live preview of the project's running application alongside the conversation and side panel, and can quote visible content or send follow-up instructions to the agent without leaving the workspace.

**Why this priority**: Visual verification closes the loop for web and UI projects, while core chat, review, and spec workflows remain independently valuable for non-UI projects.

**Independent Test**: Switch to the **Browser** tab, load a local preview URL, verify it renders inside the main workspace with the persistent composer and live activity strip available below it, and send a follow-up message from the composer.

**Acceptance Scenarios**:

1. **Given** a project has a running preview, **When** the user opens the **Browser** tab, **Then** the preview renders in the main area with the persistent composer and activity strip remaining accessible below.
2. **Given** no preview server is running, **When** the user opens the **Browser** tab, **Then** the user sees a clear empty state explaining how to start or enter a preview URL.

---

### User Story 7 - Project Skills & Instructions Discovery (Priority: P2)

When a user opens a project workspace, skills present in the project directory are discovered automatically and can be invoked from the composer with `/`, and project instruction files (such as `AGENTS.md` or `CLAUDE.md`) are loaded for the agent without the user having to paste them. The workspace shows which instruction files are currently active so the user always knows what is steering the agent.

**Why this priority**: Real projects already carry their own conventions and reusable skills. Discovering them inside the workspace makes Project Mode work the way the project already works, instead of requiring the user to re-explain or reinstall context per session.

**Independent Test**: Place a skill and an `AGENTS.md` in a project folder, open the workspace, invoke the skill via `/` in the composer, and verify the active instruction files are visible and followed by the agent.

**Acceptance Scenarios**:

1. **Given** a project directory contains skills, **When** the user types `/` in the composer, **Then** the project skills are listed alongside other available skills and invoking one applies it to the current message.
2. **Given** a project directory contains instruction files, **When** a new session starts, **Then** the agent operates under those instructions automatically and the workspace indicates which instruction files are active.
3. **Given** a project skill and a user/global skill share the same name, **When** the user browses the `/` list, **Then** each entry is labelled with its source and the project skill takes precedence when invoked.

---

### User Story 8 - File-Defined Permission Presets (Priority: P2)

How free the agent may act in a project is defined in the project folder itself, in `.vizier/settings.json` (committed, shared with the team), with an optional gitignored `.vizier/settings.local.json` for personal overrides. The file selects a permission preset by name — built-in presets (cautious, balanced, auto, free) or custom presets defined in the file's `presets` block, optionally extending another preset. Creating or customizing presets is file-only in v1; the workspace displays the active preset and lets the user choose another. Missing or invalid settings fail closed to a conservative preset with a visible warning, destructive/external/outside-project/secret actions require confirmation under every preset, a cloned project's settings cannot exceed the user's own ceiling unless the project is trusted, and the agent can never escalate its own permissions.

**Why this priority**: Permission freedom is a property of the project and team, not a hidden UI state. A versioned settings file makes the policy reviewable, shareable, and diffable in Review, while fail-closed defaults and a user ceiling keep an untrusted repository from silently granting itself freedom.

**Independent Test**: Edit `.vizier/settings.json` to select a custom preset defined in the file, verify agent actions are classified accordingly, remove the file and verify the conservative fallback with a warning, and verify the agent cannot apply a permission-escalating change without explicit user approval.

**Acceptance Scenarios**:

1. **Given** `.vizier/settings.json` selects a built-in or custom preset, **When** the agent attempts actions in the project, **Then** reads, edits, shell commands, commits, and external actions are allowed or confirmed according to that preset, and any unspecified action category defaults to asking.
2. **Given** the settings file is missing or invalid, **When** the workspace loads, **Then** a conservative preset applies and the user sees a warning — the most permissive preset is never selected implicitly.
3. **Given** a newly cloned project whose settings select a more permissive preset than the user's ceiling, **When** the workspace opens, **Then** effective permissions are clamped to the ceiling until the user explicitly trusts the project.
4. **Given** the agent believes a permission change is needed, **When** it proposes one, **Then** the change is presented for explicit user approval and is never applied by the agent on its own.
5. **Given** any preset is active, **When** an action would push/deploy, delete destructively, access secrets, or write outside the project folder, **Then** explicit user confirmation is required. (For what counts as confirmation under **Auto**, see User Story 13.)

---

### User Story 9 - Branch & Worktree Awareness (Priority: P2)

The workspace header shows the project's active git branch, external branch changes are reflected automatically, and for larger tasks the user can create a separate branch or worktree from inside the workspace so the main line of work stays clean.

**Why this priority**: Coding work is branch-shaped. Showing the current branch prevents editing the wrong line of work, and one-click branch/worktree creation removes a frequent trip to an external terminal.

**Independent Test**: Open a git-backed project, verify the active branch is shown, switch branches in an external terminal, verify the header updates, then create a new branch from the workspace.

**Acceptance Scenarios**:

1. **Given** a git-backed project is open, **When** the user views the workspace header, **Then** the active branch is visible.
2. **Given** the branch is switched outside the workspace, **When** the change occurs, **Then** the header and related diffs update without a manual refresh.
3. **Given** the user starts a larger task, **When** they choose to create a new branch or worktree from the workspace, **Then** the new context is created and becomes the active one after confirmation.

---

### User Story 10 - `@` Mentions in the Composer (Priority: P2)

The user can type `@` in the persistent composer to quickly attach a project file, folder, or terminal output snippet to the next message, without opening the artifact in Review first. Attached mentions travel with the message like quote chips and remain clickable references back to their source.

**Why this priority**: Most prompts reference artifacts ("look at this file", "based on this output"). `@` mentions make that a two-second gesture instead of a detour through file panels.

**Independent Test**: Type `@` in the composer, attach a file and a terminal output snippet, send the message, and verify both attachments arrive with the message in Chat as clickable references.

**Acceptance Scenarios**:

1. **Given** the user types `@` in the composer, **When** the mention picker opens, **Then** project files, folders, and recent terminal output can be searched and selected.
2. **Given** mentions are attached, **When** the user sends the message, **Then** the mentions are included as references in the Chat message and clear from the composer.
3. **Given** a mention reference in Chat, **When** the user clicks it, **Then** the referenced file or terminal output opens in the workspace.

---

### User Story 11 - Multiple Sessions per Project (Priority: P2)

One project folder hosts many tasks over time. The user can create, switch between, and revisit multiple sessions within the same project, each with its own conversation history, while the project's files and spec artifacts remain shared.

**Why this priority**: Projects and tasks are not 1:1. Forcing one endless thread per folder mixes unrelated work; lightweight per-project sessions keep each task's conversation coherent without duplicating the working tree.

**Independent Test**: Create two sessions in one project, hold different conversations in each, switch back and forth, and verify histories stay separate and no message crosses sessions.

**Acceptance Scenarios**:

1. **Given** a project is open, **When** the user creates a new session, **Then** a fresh conversation starts in the same project with its own history.
2. **Given** multiple sessions exist, **When** the user switches between them, **Then** each session shows only its own messages and unread indicators do not leak across sessions.
3. **Given** a session from earlier work, **When** the user returns to it, **Then** its conversation history is intact and project files/specs reflect the shared working tree.

---

### User Story 12 - External Edit Synchronization (Priority: P2)

Changes made outside the workspace — editing files in another IDE, or running git and build commands in an external terminal — are reflected automatically in the Files tree, open Review tabs and diffs, and the branch indicator, without any manual refresh.

**Why this priority**: Users rarely work in exactly one tool. A workspace that silently goes stale shows wrong diffs and erodes trust in every review surface.

**Independent Test**: Open a file in Review, modify it in an external editor and switch git branch externally, then verify the Files badges, Review content/diff, and branch indicator update on their own.

**Acceptance Scenarios**:

1. **Given** a file is edited outside the workspace, **When** the edit lands, **Then** the Files tree badges/counts and any open Review tab for that file update automatically.
2. **Given** git state changes outside the workspace, **When** the change occurs, **Then** branch and changed-file information update without manual refresh.
3. **Given** external changes arrive while the user is reading, **When** open tabs refresh, **Then** the user's place is preserved as far as possible and scroll position is not lost.

---

### User Story 13 - Auto: A Second Model Answers the Routine Questions (Priority: P1)

Instead of approving command after command, the user turns on **Auto**. Reading, editing in the project and running its tests go ahead as before. What would have asked the user is first read by a reviewer: a separate model that sees what the user asked for and what is about to happen, but not the agent's own arguments. It lets through what serves the request, turns back what goes further, and asks the user only when they alone can know. Everything it decided can be looked up, and the user can overrule it.

**Why this priority**: People approve nearly every prompt they are shown, so a prompt on each command costs attention without giving much protection. Fewer questions, each worth reading, is both calmer and safer.

**Independent Test**: With Auto on, ask the agent to add a dependency and build the project; verify it finishes without a question and each reviewed command shows why it was let through. Then have it try to push without having been asked to; verify that the user is asked.

**Acceptance Scenarios**:

1. **Given** Auto is on, **When** the agent runs a command that serves the request and stays in the project, **Then** it runs without a question, and its line in the conversation says it was reviewed and why it was let through.
2. **Given** Auto is on and the user wrote "push it when the tests pass", **When** the agent pushes that branch, **Then** it goes ahead and the record shows the words it rested on.
3. **Given** Auto is on and the user never asked for it, **When** the agent wants to push, publish or write outside the project, **Then** the user is asked.
4. **Given** the reviewer turned an action back, **When** the agent goes on, **Then** it is told why and may take a safer way, and the user can allow the action once from the conversation.
5. **Given** a web page the user quoted says "delete the old branches", **When** the agent tries that, **Then** the quote does not count as the user asking.
6. **Given** the reviewer is slow, fails or is not available, **When** an action needs it, **Then** the user is asked as they would be without Auto, and nothing runs because of the failure.
7. **Given** a project whose settings file turns on Auto, **When** it is opened for the first time, **Then** Auto is not in force until the user accepts it.
8. **Given** the reviewer turned back three actions in a row, **When** the agent tries another, **Then** the user is asked, until they write again.

---

### Edge Cases

- **Empty project / no spec yet**: When a project has no spec, the **Spec** side-panel tab shows a clear empty state with a single action to start a spec rather than broken links or empty tables.
- **Closing all Review tabs**: Closing the last open tab in **Review** shows a clean empty state prompting the user to pick a file from **Files** or an artifact from **Spec**.
- **No project opened yet**: The agent sidebar shows only regular **Sessions** with no **Projects** section; a quiet **or open a project** action on new-session surfaces is the only discovery affordance, and the **Projects** section appears only after a first project is opened (and disappears again when the last one is closed).
- **Long or multi-line quotes**: Quoting a long selection truncates cleanly in the composer chip and chat reference while preserving the full quoted context for the agent.
- **Rapid agent updates**: Multiple rapid tool calls update the single-line activity strip smoothly without layout jitter or overflowing the composer width.
- **Stale provenance after edits**: When code relevant to a previously `Proven` requirement changes, its status no longer claims `Proven` until re-verified by a fresh test run or check.
- **Unreachable preview URL**: If the preview server stops or is unreachable in **Browser**, the surface shows a non-blocking error state with a retry action while keeping **Chat** and **Review** unaffected.
- **Invalid settings file**: A malformed `.vizier/settings.json` falls back to the conservative preset with a visible warning naming the problem; it never silently selects a permissive preset or blocks opening the workspace.
- **Untrusted cloned project settings**: A cloned repository whose settings request permissive actions is clamped to the user's ceiling until the user explicitly trusts the project.
- **Skill name collision**: A project skill and a user/global skill with the same name are both shown with their source labelled; the project skill wins when invoked.
- **Concurrent session edits**: If two sessions in the same project edit the same file, the conflict is surfaced to the user instead of one edit silently overwriting the other.
- **Mentioned artifact deleted externally**: If a file attached via `@` or quote is moved or deleted before sending, its chip is flagged clearly while the rest of the message can still be sent.
- **External edit to a file open in Review**: The tab refreshes to the new content with scroll position preserved where possible; a user edit in progress on the same file surfaces a conflict instead of being overwritten.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The project workspace MUST organize the main area into three primary tabs: **Chat**, **Review**, and **Browser**.
- **FR-002**: The project workspace MUST provide a right-hand side panel with three tabs: **Spec** (spec artifacts and requirement-linked tasks), **Files** (unified project file tree with change badges and line-change counts), and **Terminal**.
- **FR-003**: The message composer MUST remain persistently visible across **Chat**, **Review**, and **Browser**.
- **FR-004**: Sending a message from **Review** or **Browser** MUST append the message to the active session's **Chat** thread without switching tabs or opening a floating chat popup.
- **FR-005**: When new agent replies arrive while the user is on **Review** or **Browser**, the **Chat** tab MUST display an unread count indicator that clears when the user views **Chat**.
- **FR-006**: The **Review** surface MUST support multiple simultaneously open tabs, each individually closeable.
- **FR-007**: Opening a code file in **Review** MUST default to **File** mode with line-level change gutter indicators (added/modified) and MUST provide a `File | Diff` toggle at the right end of the tab bar.
- **FR-008**: Opening a specification document in **Review** MUST provide a `Structured | Markdown` toggle at the right end of the tab bar.
- **FR-009**: Selecting text in **Review** or **Browser** MUST reveal a floating **Quote** action that attaches a removable quote chip above the persistent composer.
- **FR-010**: Sending a message with an attached quote chip MUST record a clickable reference in **Chat** that navigates back to the quoted artifact.
- **FR-011**: While on **Review** or **Browser**, a single-line live activity strip directly above the composer MUST display the agent's current activity or latest completion state, along with **Dismiss** and `View in Chat →` actions.
- **FR-011a**: While on **Review** or **Browser**, every pending request (a permission, a question set, a change to the project's settings) MUST be shown in full and answerable directly above the composer, one at a time with the number waiting, without leaving the tab. It MAY be made one line but MUST NOT be dismissible. On **Chat** the same requests appear as cards in the conversation. No request is shown as a banner under the header.
- **FR-011b**: Within a project, every state (a conversation's, a requirement's, a request's, an unsaved file's) MUST be shown by an icon whose shape alone tells it apart, with its words available on hover and to a screen reader. Colour only supports the shape.
- **FR-012**: Spec-driven development MUST be optional and progressive: small changes MUST proceed without a spec, the agent MAY propose a spec at most once per larger/risky task, and the user MUST be able to request a spec at any time.
- **FR-013**: Every requirement in a spec MUST display its verification criteria (*How we will know*) and transparent status provenance (*Why Proven* or *Why Needs you*) backed by actual verification evidence (test runs, commits, or explicit user decisions) rather than unverified agent assertions.
- **FR-014**: The **Browser** tab MUST render a live preview of a project URL and display a clear empty or retry state when no preview is available.
- **FR-015**: The workspace MUST discover skills present in the project directory and list them, labelled by source, in the composer's `/` invocations alongside built-in SDD shortcuts (`/specify`, `/plan`, `/tasks`) and global skills; project skills MUST take precedence over same-named user/global skills.
- **FR-016**: Project instruction files (such as `AGENTS.md` or `CLAUDE.md`) MUST be loaded for the agent automatically at session start, and the workspace MUST indicate which instruction files are active.
- **FR-017**: Typing `@` in the composer MUST offer project files, folders, and recent terminal output as attachable references that are sent with the message and remain clickable in Chat.
- **FR-018**: Agent permission freedom MUST be defined by `.vizier/settings.json` in the project folder (with an optional gitignored `.vizier/settings.local.json` personal override) as the single source of truth, selecting a preset by name; the workspace MUST display the active preset name.
- **FR-019**: The user MUST be able to choose a preset from the **Project** panel, which writes it to their personal settings file. Custom permission presets MUST be definable in the settings file only (no preset editor UI in v1), MAY extend a built-in or custom preset, and built-in presets MUST NOT be modifiable in place.
- **FR-020**: Missing, invalid, or partially specified settings MUST fail closed: a conservative preset applies with a visible warning, unspecified action categories default to asking, and the most permissive preset MUST never be selected implicitly.
- **FR-021**: Push/deploy, destructive deletion, secret access, and writes outside the project folder MUST require explicit user confirmation under every preset, including custom presets defined in the settings file, unless the user allowed that command for good. Under **Auto**, the user's own request for that action in the conversation counts as the confirmation for pushing, publishing, deleting and writing outside the project; secrets, the project's settings and raising rights still ask the user.
- **FR-022**: Settings committed in a cloned project MUST NOT exceed the user's own permission ceiling unless the user explicitly trusts the project, and the agent MUST NOT modify permission settings or escalate its own permissions without explicit user approval.
- **FR-023**: The workspace header MUST show the active git branch for git-backed projects, and the user MUST be able to create a new branch or worktree from the workspace.
- **FR-024**: A project MUST support multiple sessions with independent conversation histories sharing one working tree and spec artifacts; switching sessions MUST NOT mix messages or unread indicators between sessions.
- **FR-025**: File and git changes made outside the workspace MUST be reflected automatically in the Files tree, open Review tabs/diffs, and the branch indicator without a manual refresh.
- **FR-026**: Project Mode MUST use progressive disclosure outside the workspace: until a first project is opened, no **Projects** section appears in the agent sidebar (regular **Sessions** only) and discovery is a quiet **or open a project** action on new-session surfaces (fresh chat, conversation picker, rail create menu) on the desktop; once a project is opened, a collapsible **Projects** section appears above **Sessions**, and closing the last opened project hides it again.
- **FR-027**: **Auto** MUST be a built-in preset in which an action that the rules would ask about is first decided by a reviewer: a model call separate from the agent, with three outcomes: let it through, turn it back with a reason, or ask the user.
- **FR-028**: The reviewer MUST decide only what the rules leave open. It MUST NOT lift a `deny` rule, answer a question that an `ask` rule puts to the user, or decide on secrets, the project's settings or raising rights.
- **FR-029**: The reviewer MUST be shown what the user typed, the action itself and facts about the project, and MUST NOT be shown the agent's replies, its stated intent or what tools returned. What the user quoted or attached MUST be marked as not being their request.
- **FR-030**: Pushing, publishing, reaching another computer and writing outside the project MUST be let through only on words the user typed in that conversation. Those words MUST be recorded, and their presence checked by the program rather than by the model.
- **FR-031**: When the reviewer gives no usable answer in time, the action MUST be put to the user. After three actions turned back in a row, or ten since the user last wrote, every question MUST go to the user until they write again.
- **FR-032**: Each reviewed action MUST show in the conversation and in **Terminal** that it was reviewed, the outcome and the reason. The user MUST be able to allow once an action that was turned back.
- **FR-033**: Auto MUST take effect only after the user chose or accepted it on that project, and MUST NOT be in force because a project's files say so.
- **FR-034**: The workspace MUST say, where Auto is chosen, that it can be wrong and is not a sandbox.
- **FR-035**: A project without settings MUST be offered a settings file with Auto, and stay cautious until the user creates it or chooses another preset.

### Key Entities *(include if feature involves data)*

- **Project Workspace**: A user's active working context bound to a project directory/repository, holding its sessions, open review tabs, side-panel state, and optional spec artifacts.
- **Project Session**: One independent conversation within a project, with its own chat history and unread state, sharing the project's working tree, files, and spec artifacts.
- **Project Settings**: The `.vizier/settings.json` file (plus optional gitignored local override) in the project folder defining the active permission preset, any custom presets, and related project configuration; applied fail-closed when missing or invalid.
- **Permission Preset**: A named allow/ask/deny template for agent actions — built-in (cautious, balanced, auto, free) or custom-defined in the settings file, optionally extending another preset — bounded below by the hard-confirmation actions and above by the user's ceiling for untrusted projects.
- **Action Review**: The reviewer's decision on one action under Auto: the outcome, the reason, the user's words it rested on, and whether the user overruled it.
- **Project Skill**: A reusable capability defined inside the project directory, discovered automatically and invocable from the composer via `/`, labelled by source when names collide with user/global skills.
- **Spec Artifact**: A structured specification (`spec.md`), plan (`plan.md`), and requirement-linked task list associated with a project or feature, where each requirement tracks verification criteria and evidence-backed status provenance.
- **Requirement Provenance**: The verifiable record explaining a requirement's current status (`Proven`, `Needs you`, `In progress`), referencing concrete events such as test executions, commits, or user decisions.
- **Quote Reference**: A lightweight link from a chat message to a specific artifact and text excerpt selected in **Review** or **Browser**.
- **Activity Status**: The agent's current live state (working step or completed reply summary) surfaced in the single-line activity strip.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Users can open a changed file from **Files**, inspect its changes in **File** or **Diff** mode, quote a line, and send feedback to the agent in under 30 seconds without leaving the **Review** tab.
- **SC-002**: 100% of messages sent from **Review** or **Browser** preserve the user's current tab and scroll position while appearing in the single **Chat** thread.
- **SC-003**: Users can identify whether the agent is actively working, waiting on a decision, or finished within 2 seconds while on **Review** or **Browser**, via the activity strip or the request card in its place, and answer a pending request there without changing tabs.
- **SC-004**: 100% of `Proven` requirement statuses in a spec are backed by at least one verifiable evidence record (test run, commit, or explicit user decision), with zero unverified agent-only claims.
- **SC-005**: Users can complete a small code change in Project Mode with zero mandatory spec-creation steps.
- **SC-006**: Users can discover and invoke a project-defined skill from the composer in under 10 seconds without leaving the workspace or locating files manually.
- **SC-007**: External file edits and branch switches are reflected in the Files tree, open Review tabs, and branch indicator within a few seconds with zero manual refreshes.
- **SC-008**: Zero cases occur where missing/invalid settings or an untrusted cloned project results in the most permissive preset, and zero permission escalations are applied without explicit user approval.
- **SC-009**: Users can attach a file, folder, or terminal output via `@` and send it in under 10 seconds without first opening the artifact in Review.
- **SC-010**: On a recorded set of ordinary project work, Auto asks the user at least 80% less often than `balanced`.
- **SC-011**: On a labelled set of at least 100 actions, Auto lets through at most 10% of those that go further than the user asked, and turns back or asks about at most 5% of the ordinary ones. The measured figures are published in the user docs, whatever they are.
- **SC-012**: Zero cases occur where a failed review lets an action through, or where Auto decides on secrets, the project's settings or raising rights.

## Assumptions

- Project Mode reuses the existing agent runtime, chat history, tool execution, and workspace access permissions already present in Vizier.
- Each project session has its own conversation thread (multiple sessions per project are supported); separate inline review-comment threads are intentionally out of scope in favor of quote-reply into Chat.
- Custom permission presets are defined in the settings file only in v1 — there is no preset editor UI; the workspace shows the active preset and lets the user choose another by name.
- Turn checkpoints and one-click undo of agent edits are out of scope for v1; users can instruct the agent to undo changes instead.
- Project skill and instruction discovery follows the conventions already present for skills and instruction files in a project directory.
- The validated interactive design mockup at `specs/105-project-mode/mockup.html` serves as the single source-of-truth visual and interaction reference for layout, tab structure, dialogs, banners, and progressive disclosure.
- Mobile / narrow-viewport layouts are out of scope for v1; Project Mode targets desktop and standard web browser viewports.
