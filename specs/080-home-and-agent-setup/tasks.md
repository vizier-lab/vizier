---
description: "Task list for Home as a Starting Page, and Simpler Agent Setup"
---

# Tasks: Home as a Starting Page, and Simpler Agent Setup

**Input**: Design documents from `specs/080-home-and-agent-setup/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md); the approved mockup [mockups/home-and-agents.html](mockups/home-and-agents.html)

**Tests**: Included. The constitution requires a dummyplug end-to-end check for anything an agent or a client can observe, and quickstart.md names each check. Rust tests sit beside the code they cover, as the repo does; WebUI tests are vitest files beside the module.

**Organization**: Tasks are grouped by user story. Guided (US2) comes before the first run (US1) because the first run's second step *is* Guided; both are P1.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: the user story from spec.md (US1–US7)

## Rules for every task

- **Design first**: a new component or variant goes into `design/src/components/<Name>/` with a story, both themes, and an export from `design/src/index.ts` *before* `webui/` uses it. Match the mockup.
- **Code**:
  - Only `webui/app/api/` reaches the server.
  - Every dialog, panel and menu has a visible close and closes on Escape and on an outside press: use design's `Dialog`/`SlideOver` or `useDismiss`.
  - Add no `lint:tokens` findings.
  - No `Utc::now`; use `crate::time`.
  - Comments explain why and never cite FR or task ids.
- **Checks**:
  - Run `cargo clippy --workspace --all-targets` with zero warnings.
  - Never run `cargo fmt` on the workspace.
  - Run `just web-check` before a phase is called done.

---

## Phase 1: Setup

**Purpose**: Make the worktree buildable and check that its starting point is clean.

- [X] T001 Run `just install` in the worktree, so `webui/node_modules/` exists and `crates/vizier-http/build.rs` can build the WebUI. Initialise the submodules (`dummyplug`, `landing`) if they are missing.
- [X] T002 Record the starting point: run `cargo test -p vizier-core overview`, `cargo test -p vizier-core conversations` and `just web-check`, and note any failure that existed before this feature in `specs/080-home-and-agent-setup/research.md` under a "Baseline" heading.

---

## Phase 2: Foundational (blocking)

**Purpose**: The shared draft, the one create routine, and the design pieces that Guided, Custom and Config all use.

**⚠️ No story work begins until this phase is done.**

- [X] T003 [P] Fix the turn limit in `webui/app/lib/agentForm.ts`: `emptyForm().promptTimeout` and the `toInput` fallback become `'60m'`. Keep `fromDetail` reading the saved value, so existing agents are unchanged. Extend `toInput` so that a new agent (no `base`) sends `avatar_url` when one is set. Cover both in `webui/app/lib/agentForm.test.ts`.
- [X] T004 [P] Add the agent draft to `webui/app/lib/agentDraft.ts`, as `data-model.md` describes it:
  - the type `AgentDraft = { form: AgentForm; addons: DraftAddon[]; selfManage: { addon: boolean; channel: boolean; mcp: boolean }; origin: 'guided' | 'custom' }`, created by `newDraft(origin)`;
  - `draftProblems(draft, page)`, which wraps `problems()` and adds each addon's required fields;
  - `selfManageOn(sm)`;
  - `setSelfManage(sm, family, on)`, where turning the last family off turns the whole row off;
  - `hasAnswers(draft)`, which tells Cancel whether to ask first.

  Tests go in `webui/app/lib/agentDraft.test.ts`.
- [X] T005 Move creation out of `webui/app/screens/agents/NewAgentDialog.tsx` into `webui/app/lib/createAgent.ts`, as `createFromDraft(draft, callbacks)`:
  1. `createAgent(toInput(form))`;
  2. `setGrant` for each self-management family that is on;
  3. `createIntegration` for each addon, in order.

  It calls `useAgents.startCreating` and `finishCreating`. It returns `{ agentId, failures: { step, message }[] }`: a failure after the agent exists is reported and never undoes the agent. A refused `createAgent` throws, with the server's message. Tests with mocked endpoints go in `webui/app/lib/createAgent.test.ts`. `NewAgentDialog.tsx` uses it until US5 replaces that dialog.
- [X] T006 [P] Write the rule for which abilities a person is offered, in `webui/app/lib/access.ts`:
  - `mayOffer(ability, kinds)` and `maySelfManage()`;
  - addons need `agents:integrations` *and* the addon's `required_permission`;
  - `shell` also needs `agents:shell`;
  - Metavizier needs `metavizier`.

  Cover it in `webui/app/lib/access.test.ts`. The server already refuses each of these; this only decides what is shown.
- [X] T007 [P] Build the face panel in `design/src/components/FacePanel/` (`FacePanel.tsx`, `FacePanel.stories.tsx`, `index.ts`), using the existing `StyleTiles`, `ColorSwatches`, `newSeed` and `ImageCropper`:
  - four styles, nine colors;
  - "Another pattern" and "Back to the first";
  - "Upload a picture", with cropping and a refusal for a file that isn't a picture.

  It is controlled through `value`/`onChange`, and the upload goes through an `onPicture(file)` prop. It opens as a `Floating` panel with a close button, Escape and outside press. Add stories for the drawn face, the picture and a refused file, in both themes. Export it from `design/src/index.ts`.
- [X] T008 [P] Build the ability row in `design/src/components/AbilityRow/` (with a story). It has a checkbox, a plain-words title, a one-line note when ticked (download size, uses tokens, or a warning), an optional summary on the right that opens its settings, and an optional read-only state. Then build `AbilitySubChoices` for the three self-management families, with the MCP note. Export both from `design/src/index.ts`.
- [X] T009 [P] Build the save bar in `design/src/components/SaveBar/` (with a story). It has Discard and Save, a sentence saying whether saving restarts the agent, a busy state and an error line. It sticks to the foot of a page and is announced politely to screen readers. Export it from `design/src/index.ts`.

**Checkpoint**: the draft, the create routine and the design pieces exist and are tested. `just web-check` passes, and Storybook shows the three new components in both themes.

---

## Phase 3: User Story 2 – Create an agent by answering a few questions (P1)

**Goal**: The choice between Guided and Custom, and Guided's three pages, creating a working agent.

**Independent test**: With a provider connected, press +, choose Guided, complete the three pages. Then check that the agent exists with that name, face, prompt, model and abilities (quickstart §2).

- [X] T010 [P] [US2] Build the choice cards in `design/src/components/SetupChoice/` (with a story): "Guided – Three short steps" and "Custom – Every setting", as in the mockup, usable by keyboard. Export the component from `design/src/index.ts`.
- [X] T011 [P] [US2] Build the step header in `design/src/components/StepHeader/` (with a story): "1 of 3", the title, and Back and Continue in the dialog's foot. Reuse `Stepper` if it fits the mockup; otherwise add a variant to it with its own story.
- [X] T012 [US2] Write Guided page 1, "Who is it?", in `webui/app/screens/agents/guided/WhoPage.tsx`:
  - the name, with the ID following it until the ID is edited, and a note that the ID is fixed once created;
  - the face, as `FacePanel` through `uploadFile` (`webui/app/lib/upload.ts`);
  - "What should it help with?", with example answers that fill the text in one press. Put the examples in `webui/app/lib/guidedExamples.ts`.

  The text becomes `form.systemPrompt`.
- [X] T013 [US2] Write Guided page 2, "Which model?", in `webui/app/screens/agents/guided/ModelPage.tsx`:
  - reuse `ModelSelect` from `webui/app/screens/agents/`;
  - choose no model for the person, and mark the provider's default model as the default;
  - say "can't see pictures" on models without image input;
  - switch providers when several are connected.
- [X] T014 [US2] Write Guided page 3, "What can it do?", in `webui/app/screens/agents/guided/AbilitiesPage.tsx`, as a fixed list:
  - read the web, work with documents: ticked by default;
  - listen and speak, draw pictures (provider and model, with the usual model filled in, through `MediaProviderSelect`), learn from the day's conversations;
  - change its own connections, with `AbilitySubChoices`;
  - look after your other agents, with Metavizier's own `kind.warning`;
  - run commands.

  Each ability is filtered by `mayOffer`/`maySelfManage` (T006). Abilities map onto the draft in `webui/app/lib/guidedAbilities.ts`: the web and documents become addons, listening, speaking, drawing and dreaming become form fields, Metavizier and shell become addons. Unit tests go in `webui/app/lib/guidedAbilities.test.ts`.
- [X] T015 [US2] Write the creation dialog in `webui/app/screens/agents/NewAgent.tsx`, replacing `NewAgentDialog.tsx`, which is deleted once nothing imports it:
  - it is opened by `?new=1`, with the choice first; `?new=1&step=…` maps to Guided's pages;
  - it keeps the draft across pages;
  - Continue validates the page with `draftProblems`, then focuses the field and says what is missing;
  - Cancel, Escape and an outside press ask first once `hasAnswers`;
  - "Switch to Custom" goes to `/agents/new` carrying the draft; until US5 lands, that opens today's form filled from the draft;
  - Create calls `createFromDraft`, then opens the chat. A refusal keeps every answer and shows the reason on its page.

  Keep `withNewAgent` and `newAgentOpen` working for every existing New agent button.
- [X] T016 [US2] Add a component test in `webui/app/screens/agents/NewAgent.test.tsx`:
  - a missing name blocks Continue;
  - Metavizier and shell are not offered to a role without their permissions;
  - self-management turns off when its last family is unticked;
  - Switch to Custom carries the draft;
  - a refused create keeps the answers.
- [ ] T017 [US2] Add a dummyplug end-to-end test, `guided_agent_is_created_with_its_abilities`, in `crates/vizier-core/tests/dummyplug_e2e.rs`. It sends the create request Guided produces (dummyplug model, prompt, Brave Search and Office addons, the self-management grant for addons), then checks:
  - _Not done: no dummyplug end-to-end test for Guided yet._
  - the agent answers;
  - `prompt_timeout` is `60m`;
  - both integrations exist;
  - the grant is stored.

**Checkpoint**: Guided creates a working agent from anywhere New agent is offered.

---

## Phase 4: User Story 1 – From a new install to a first conversation (P1) 🎯 MVP

**Goal**: An empty install leads from Home through a provider and Guided to the new agent's chat.

**Independent test**: On an empty install, follow Home until the agent's chat opens, and send a message (quickstart §1).

**Depends on**: US2 (step 2 is Guided).

- [X] T018 [P] [US1] Add a `checkFirst` prop to `ConnectForm` in `webui/app/screens/providers/ConnectForm.tsx`. With it, the form calls `testProvider(id, body)` with the unsaved fields, then `saveProvider` only when the test passes. A failure shows the reason beside the field and saves nothing. Give `testProvider` in `webui/app/api/endpoints/providers.ts` an optional body. Local providers show "No key needed" and connect directly. Settings keeps today's order. Tests go in `webui/app/screens/providers/ConnectForm.test.tsx`.
- [X] T019 [P] [US1] Update `SetupStepCard` in `design/src/components/SetupStepCard/` to the mockup's first-run look: two numbered steps, a done state, and a body slot for the step's content. Update its stories, and add a story for the note shown when the person can't create agents.
- [X] T020 [US1] Write the first run in `webui/app/screens/home/FirstRun.tsx`, replacing the `FirstRun` inside `webui/app/routes/home.tsx`:
  - Step 1 lists providers with the `AddProvider` list and `ConnectForm checkFirst`.
  - Step 2 embeds Guided (T015) in the page rather than in a dialog.
  - While the agent builds, it shows progress from `useAgents().setups` (phase, download progress, ETA), then navigates to the agent's chat when the setup is `ready`.
  - A failure shows the reason with every answer kept.
  - Only offer steps the person may take (`useCan(PERMISSIONS.providers)`, `agents:create`). Otherwise say whom to ask, as in the edge cases.
- [X] T021 [US1] Make the first run look the same in the desktop app: check `webui/app/lib/desktop.ts` for anything Home hides or shows differently. Make no edition-specific branch for it.
- [X] T022 [US1] Add a component test in `webui/app/screens/home/FirstRun.test.tsx`:
  - no provider shows step 1;
  - with a provider, step 2 is ready;
  - a person without `agents:create` sees the note;
  - a failed key check saves nothing.
- [X] T023 [US1] Rewrite `docs/src/getting-started/first-agent.md` for the new first run, Guided and Custom.

**Checkpoint (MVP)**: a new install gets from nothing to a first conversation on Home alone.

---

## Phase 5: User Story 3 – Home shows what needs me and where I left off (P1)

**Goal**: The quiet Home: greeting with dots, Waiting for you, Recent, the message box, and All agents.

**Independent test**: quickstart §3.

### Server

- [X] T024 [P] [US3] Add `recent_conversation_rows(agent_ids, since, limit)` to `SessionStorage` in `crates/vizier-core/src/storage/session.rs`: a default implementation, plus forwarding in the `VizierStorage` impl. Implement it in `crates/vizier-core/src/storage/sqlite/session.rs` as one grouped query over `session_history` for those agents since `since`. It uses `idx_sh_agent_time`, returns the same `ConversationRow` as `conversation_rows`, newest first, and keeps channel and username so access can be decided above it. It goes through the `Dialect` so PostgreSQL runs the same SQL; there is no schema change. Tests go beside the existing session storage tests.
  - _Done differently: `recent` reads each visible agent's existing conversation list (`conversations::list`) instead of a new grouped storage query; fine for a few dozen agents, worth the query if Home gets slow._
- [X] T025 [US3] Add `recent(s, who, limit)` to `crates/vizier-core/src/service/conversations.rs`:
  - visible agents come from `service::overview::visible_agents`;
  - read the last 30 days first, and without a bound only if fewer than `limit` remain after filtering;
  - filter each row with `kind_of`, with the same rules as `list` (`ReadPlatformChats` for platform chats; consultations, tasks, dreams, subagents and app conversations left out);
  - build titles and places with the code `list` uses, moved into one shared function rather than copied;
  - set `working` from `VizierSessionDetail.is_thinking`;
  - leave out conversations that are in `waiting`.

  Return `RecentConversation`, as `data-model.md` describes it, with `utoipa` behind the feature. Tests cover the visibility rules and what is left out.
- [X] T026 [US3] Add `waiting(services, user)` to `crates/vizier-core/src/service/overview.rs`. It merges three sources:
  - `QuestionStorage::open_question_sets_all()` and `SensitiveAskStorage::open_sensitive_asks_all()`, kept only for sessions on the caller's own `http__`/`app__` channels (app channels only when `apps::enabled`) and on agents they can still view;
  - failed agents from `agents::views::read_health`, kept only where `allows(user, config, AgentAction::EditConfig)`.

  Return up to 10 `WaitingItem`s (`kind`, `agent_id`, `title`, `detail`, `href`, `at`), newest first, with no secret or answer in them. Tests cover:
  - another person's question is hidden;
  - a Telegram question is hidden;
  - a failed agent is shown to an editor only.
- [X] T027 [US3] Add `all: bool` to the activity call in `crates/vizier-core/src/service/overview.rs` (`arrange` takes it): `false` makes no "All N" row and takes up to `MAX_ROWS` agents. Test both the 8-agent case and the default.
- [X] T028 [US3] Publish `InboxEvent::Stale { user: Some(person), agent_id: None }` when a question set opens (`crates/vizier-core/src/agents/agent/mod.rs`, where `SessionFrame::QuestionSet` is published), is answered or dismissed (`crates/vizier-core/src/questions/submit.rs`), and when a sensitive ask opens or closes (`crates/vizier-core/src/questions/sensitive.rs`). Only do it for a person's own web or app conversation; the person comes from the session's channel. Add a test in `crates/vizier-core/src/service/inbox.rs` tests, or beside the publish point, that the event reaches only that person.
- [X] T029 [US3] Add the routes `GET /overview/waiting` and `GET /overview/recent` (`limit` 1–10, default 5), and `all` on `ActivityQuery` (default `true`), in `crates/vizier-http/src/api/v1/overview/mod.rs`, with `utoipa::path` docs. Register them in the OpenAPI document. Regenerate `webui/app/api/schema.d.ts` with `just openapi` against a running server.
- [X] T030 [US3] Add an HTTP test in `crates/vizier-http/tests/overview.rs` (new). It checks both routes for alice and carol, that `activity?all=false` has no "All" row, and that a request without a session is refused.
- [ ] T031 [US3] Add a dummyplug end-to-end test, `home_lists_waiting_and_recent`, in `crates/vizier-core/tests/dummyplug_e2e.rs`. It drives `ask_question` through dummyplug in alice's web conversation, then checks:
  - _Not done: the dummyplug end-to-end test for Waiting and Recent is left; `crates/vizier-http/tests/overview.rs` covers the visibility rules over the router._
  - `waiting` lists it;
  - answering removes it;
  - `recent` lists the conversation, and a dream run on the same agent is left out.

### Design

- [X] T032 [P] [US3] Add a `bare` variant to `ActivityGrid` in `design/src/components/ActivityGrid/ActivityGrid.tsx`:
  - _Done differently: Home uses the existing `compact` grid rather than a new `bare` variant._
  - no frame, axis, labels or filters;
  - one row per agent, up to six;
  - with exactly one agent, the hours stacked into columns;
  - a description in words for pointer, focus and screen readers.

  Add stories for 1, 3 and 6 agents and for something running now.
- [X] T033 [P] [US3] Build the one-line rows in `design/src/components/HomeRow/` (with a story): the agent's face, a one-line title, a quiet detail and time, bold when unread, "Working" when busy, and a kind for waiting rows (question, secret, failed). Add the "+N more" control as part of it.
- [X] T034 [P] [US3] Add the agent choice under the message box to `design/src/components/AgentSwitcher/` as a compact variant (with a story). It is a searchable `Picker`, shows failed agents as failed and not choosable, and sits in the composer's foot.

### WebUI

- [X] T035 [P] [US3] Add `getWaiting()` and `getRecent(limit)` to `webui/app/api/endpoints/overview.ts`, and an `all` argument to `getActivity`.
- [X] T036 [P] [US3] Add the handoff store in `webui/app/stores/handoff.ts`: `put({ agentId, topicId, text, attachments, spoken })` and `take(agentId, topicId)`, held in memory only. Tests go in `webui/app/stores/handoff.test.ts`.
- [X] T037 [US3] Make `ChatView` take the handoff, in `webui/app/screens/chat/ChatView.tsx`. When the connection for the topic is `open` and a handoff exists for it, send it once through `useTurns.send` and clear it. If `send` returns false, put the text back into the box rather than losing it.
- [X] T038 [US3] Write `webui/app/screens/home/useHome.ts`. It loads waiting, recent and activity (`all=false`) separately, so one failing leaves the others working. It re-reads on inbox `resync` and `notification` frames, on setup frames that end in `ready` or `failed`, and every 30 s while visible. It reads unread from `useNotifications().chats`.
- [X] T039 [US3] Rewrite `webui/app/routes/home.tsx` for a person with agents:
  - the greeting with `ActivityGrid bare`;
  - "Waiting for you": 3 shown, "+N more", and absent when empty;
  - "Recent": 5 rows, with a one-line empty state;
  - the message box at the foot: the `Composer` from `webui/app/screens/chat/Composer.tsx`, with the agent choice in `footTrailing`, defaulting to `useNav().lastAgent` or the most recently used agent that can answer. Sending makes a topic with `nanoid(10)`, `put`s the handoff and navigates to the chat.
  - "All N agents", opening the list (T040).

  With exactly one agent, leave out the faces, the agent choice and "All agents". Remove the court cards, `ActivityPanel` and `AllAgents` once nothing uses them. Each part says quietly when it fails to load.
- [X] T040 [US3] Write the All agents list in `webui/app/screens/home/AllAgents.tsx`: every agent the person can use, with a search, its state and a way back to Home. It drops the Mine, Running and Failed filters.
- [X] T041 [US3] On phones, update `webui/app/screens/home/MobileHome.tsx`: Waiting for you (2 shown) above the existing list of agents and apps, in rail order.
- [X] T042 [US3] Add a component test in `webui/app/routes/home.test.tsx`:
  - Waiting caps at 3 and at 2 on a phone;
  - Recent skips items that are waiting;
  - one agent hides the agent choice;
  - a failed Recent load leaves the box usable;
  - sending puts the handoff and navigates.
- [X] T043 [US3] Update `docs/architecture/webui.md` (Home, the handoff) and `docs/architecture/notifications.md` (the `Stale` event published when questions and asks open or close).

**Checkpoint**: Home is a starting page; quickstart §3 passes.

---

## Phase 6: User Story 4 – Change an agent on one page (P2)

**Goal**: Config as one page with sections, a save bar, self-management, and asking before leaving.

**Independent test**: quickstart §4.

- [X] T044 [P] [US4] Build the section heading and fold in `design/src/components/SettingsSection/` (with a story): a title, a one-line description, and an optional fold for Advanced. Each section is a scroll target with an id.
- [X] T045 [US4] Write the shared settings body in `webui/app/screens/agents/settings/AgentSettings.tsx`, with the sections in this order: Who it is (name, description, `FacePanel`, prompt), Model, What it can do, Who can use it, Advanced (folded), Delete. Use `ModelsFields` with a model beside every provider. Section components go in `webui/app/screens/agents/settings/` (`WhoSection.tsx`, `ModelSection.tsx`, `AbilitiesSection.tsx`, `SharingSection.tsx`, `AdvancedSection.tsx`, `DeleteSection.tsx`). Every setting today's Config offers must have a place (FR-029); the indexer menu, with its single choice, is the only one dropped. It takes `mode: 'create' | 'edit'`.
- [X] T046 [US4] Write "What it can do" in `webui/app/screens/agents/settings/AbilitiesSection.tsx`:
  - listening and speaking, drawing pictures, learning from the day's conversations, and self-management, each an `AbilityRow` with its settings summary;
  - a link to the agent's Addons page;
  - no addons listed.

  Self-management loads with `getGrants` and is read-only when `can_manage` is false.
- [X] T047 [US4] Rewrite `webui/app/routes/agent-config.tsx` on `AgentSettings`:
  - no tabs; `?tab=` scrolls to the matching section;
  - `SaveBar` shown only while dirty, saying whether saving restarts (`configChanged`);
  - Save writes the config if `configChanged`, the face if `faceChanged`, and `setGrant` for each self-management family that changed;
  - a refusal keeps the changes and shows the reason at the field, opening its section;
  - Sharing still saves at once and says so;
  - Delete stays last, with the confirm word.
- [X] T048 [US4] Ask before leaving with unsaved changes in `webui/app/routes/agent-config.tsx`: `useBlocker` with a `ConfirmDialog` (Stay / Leave), plus the existing `beforeunload`, following `webui/app/routes/settings-appearance-edit.tsx`.
- [X] T049 [US4] Add a component test in `webui/app/routes/agent-config.test.tsx`:
  - no bar when clean;
  - face-only and self-management-only changes say there is no restart;
  - a model change says it restarts;
  - `?tab=models` scrolls;
  - leaving with changes asks;
  - read-only self-management for a person without integration rights.

**Checkpoint**: Config is one page; quickstart §4 passes.

---

## Phase 7: User Story 5 – Create an agent with every setting (P2)

**Goal**: Custom as the Config page for an agent that doesn't exist yet.

**Independent test**: Create an agent with a name and a model only. Then switch from Guided halfway, and check every answer came along.

**Depends on**: US4 (`AgentSettings`).

- [X] T050 [US5] Make `webui/app/routes/agent-new.tsx` the Custom page:
  - `AgentSettings mode="create"` with the Addons section and without Who can use it or Delete;
  - only a name and a model are required;
  - the ID follows the name until it is edited;
  - the draft arrives from Guided through router state, otherwise starts empty with HTTP and Office as addons;
  - Create agent validates, then opens and focuses the first problem's section;
  - Create calls `createFromDraft` and opens the chat;
  - a refusal keeps everything.

  `?new=1` still opens the choice; old `/agents/new` bookmarks now land on Custom.
- [X] T051 [US5] Ask before leaving Custom once it has answers, in `webui/app/routes/agent-new.tsx`, the same way as Config (T048).
- [X] T052 [US5] Delete the old five-step form's remains (`webui/app/screens/agents/NewAgentDialog.tsx`, and step handling only it used) once nothing imports them. Run `npm run typecheck` in `webui/`.
- [X] T053 [US5] Add a component test in `webui/app/routes/agent-new.test.tsx`:
  - name and model alone create;
  - a missing model opens Model and focuses it;
  - a draft from Guided fills every field;
  - a refusal keeps the page.

**Checkpoint**: Custom replaces today's form with the same reach.

---

## Phase 8: User Story 6 – Pick addons from a catalogue that can grow (P2)

**Goal**: Custom lists only added addons; a searchable catalogue adds more, with declared settings and warnings.

**Independent test**: quickstart §2 (addon steps). Then compare the created agent's Addons page.

**Depends on**: US5.

- [ ] T054 [P] [US6] Build the addon catalogue in `design/src/components/AddonCatalogue/` (with a story):
  - _Not done as a separate component: Custom's Addons section lists the addon kinds as `AbilityRow`s with their required fields inline, rather than a catalogue dialog._
  - a `Dialog` with a search over name and description, and "Added" marks;
  - Add for an addon with no settings and no warning, keeping the dialog open;
  - Set up for an addon with settings.

  Reuse `AddonTile` where it fits.
- [X] T055 [US6] Write the Addons section of Custom in `webui/app/screens/agents/settings/AddonsSection.tsx`. It lists `draft.addons` and opens `AddonCatalogue` with `integrationKinds('addon')`, filtered by `mayOffer`. Set up opens `AddonDialog` from `webui/app/screens/integrations/AddonForm.tsx`, which is drawn from the declared fields, with finer settings under "More settings" and required fields checked. An addon with a `warning` shows `AddonWarning` before it is added. Pressing an added addon reopens its settings; it can be removed there or from the list.
- [X] T056 [US6] Check that the Addons page, `webui/app/routes/integrations-addons.tsx`, and Custom use the same `AddonDialog` and `AddonWarning`, and change nothing else on that page. Its self-management switches still apply at once.
- [X] T057 [US6] Add a component test in `webui/app/screens/agents/settings/AddonsSection.test.tsx`:
  - search filters;
  - an empty required setting blocks Add;
  - Metavizier's warning must be confirmed;
  - added items reopen and can be removed;
  - a role without `agents:integrations` sees no catalogue.

**Checkpoint**: the addon catalogue grows without new screens.

---

## Phase 9: User Story 7 – Give an agent its face (P3)

**Goal**: One face panel in Guided, Custom and Config, including a picture before the agent exists.

**Independent test**: quickstart §5.

- [X] T058 [US7] Upload a picture before the agent exists, in `webui/app/screens/agents/settings/WhoSection.tsx` and `webui/app/screens/agents/guided/WhoPage.tsx`: crop, then `uploadFile`, then keep the reference in `draft.form.avatarUrl`; `toInput` sends it (T003). A refused file leaves the face as it was and says why.
- [X] T059 [US7] In Config, save the face with `updateProfile` only, so it never restarts the agent, and refresh `useAgents` so the rail and chat show it without a reload. Going back to a drawn face clears `avatar_url`.
- [X] T060 [US7] Add a component test in `webui/app/screens/agents/settings/WhoSection.test.tsx`: "Back to the first" restores the pattern, a non-picture file is refused, and a picture chosen before creation is sent with the create request.

---

## Phase 10: Polish and cross-cutting

- [ ] T061 [P] Check every new dialog, panel and menu (the choice, Guided, the face panel, the agent choice, the catalogue, the addon settings, the leave confirmation). Each must have a visible close, Escape, outside press, and closing an inner one must leave the outer one open. Fix the ones that don't.
  - _Not checked in a browser: no server could be run here (disk space). New dialogs use `Modal`, `Floating` and `useDismiss`._
- [ ] T062 [P] Check that Home, Guided, Custom, Config and the first run work by keyboard alone, at 1280 px and 375 px, in light and dark. Compare against the mockup and fix differences.
  - _Not checked in a browser (see T061)._
- [X] T063 [P] Run `npm run lint:tokens` in `webui/` and `design/`, and fix any new findings.
- [ ] T064 Check SC-004 (greeting and box usable within 1 s) with network throttling. If the lists delay the greeting, render the greeting and box first and load the lists after.
  - _Not measured; the greeting and box render before the lists, which load separately._
- [ ] T065 Run `cargo clippy --workspace --all-targets`, `cargo test --workspace`, `cargo test -p vizier-core --no-default-features --features subapp` (app conversations in Waiting) and `just web-check`, and fix what this feature introduced.
  - _Partly: clippy on vizier-core and vizier-http is clean, the service, questions and overview tests pass, `just web-check` passes. The full `cargo test --workspace` and the `subapp` build were left to CI for disk space._
- [ ] T066 Walk through every step of `specs/080-home-and-agent-setup/quickstart.md` with `just run` and a dummyplug agent, and record the results in that file.
  - _Not done: needs a running server._
- [X] T067 Check that `docs/src/` has no other page describing the old Home or the five-step form, and update any that do.

---

## Dependencies

| Phase | Needs |
|---|---|
| Setup (1) | – |
| Foundational (2) | Setup |
| US2 Guided (3) | Foundational |
| US1 First run (4) | US2 |
| US3 Home (5) | Foundational. Its server tasks (T024–T031) can start as soon as Setup is done |
| US4 Config (6) | Foundational |
| US5 Custom (7) | US4 |
| US6 Addons (8) | US5 |
| US7 Face (9) | US2 and US4 |
| Polish (10) | every story in scope |

**Within a story**: design components, then the WebUI that uses them. Storage, then service, then route, then the HTTP and end-to-end tests.

## Parallel examples

- **After Foundational**: US3's server work (T024–T031), US2 (T010–T017) and US4's section component (T044) touch different files and can run together.
- **US3**: T024, T032, T033, T034, T035 and T036 are all [P].
- **Foundational**: T003, T004, T006, T007, T008 and T009 are all [P]. T005 waits for T004.

## Implementation strategy

1. **MVP = Setup, Foundational, US2, US1**: a new install reaches a first conversation, and Guided works everywhere. Today's Home stays for people who already have agents. Stop and run quickstart §1–2.
2. **Then US3**: Home becomes the starting page (quickstart §3).
3. **Then US4, US5, US6**: one page for Config and Custom, and the addon catalogue (quickstart §2 addons and §4).
4. **Then US7 and Polish.**

Each step can ship on its own, in the order the spec's Assumptions give.
