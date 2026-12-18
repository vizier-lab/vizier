---

description: "Task list for automatic cleanup of old conversations and files"
---

# Tasks: Automatic Cleanup of Old Conversations and Files

**Input**: Design documents from `specs/086-session-cleanup/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/http-api.md, contracts/cli-and-config.md, quickstart.md

**Tests**: Included. SC-001 asks for automated tests, the plan lists unit tests per FR against a fixed `now`, and the constitution requires dummyplug end-to-end checks for agent-observable changes.

**Organization**: Tasks are grouped by user story, so each story can be built and tested on its own.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: the user story the task belongs to (US1–US6)

## Path conventions

- Engine: `crates/vizier-core/src/`
- Bus contract: `crates/vizier-schema/src/`
- HTTP: `crates/vizier-http/src/`, conformance in `crates/vizier-http/tests/conformance/`
- CLI: `crates/vizier/src/cli/`
- Desktop host: `app/src-tauri/src/` (its own Cargo workspace)
- UI: `design/src/components/`, then `webui/app/`

Rules that apply to every task: no `Utc::now` (use `time::now()` and `Timestamp`), no `unwrap()`/`expect()` outside tests, `tracing` only, comments explain why and cite no spec ids, never run `cargo fmt` on the workspace.

---

## Phase 1: Setup

**Purpose**: branches and the module skeleton.

- [X] T001 Run `just checkout 086-session-cleanup` so the `landing` and `dummyplug` submodules have the matching branch (neither changes)
- [X] T002 Create the empty module `crates/vizier-core/src/cleanup/mod.rs` with submodules `schedule.rs`, `candidates.rs`, `orphans.rs` and `#[cfg(test)] mod tests;` (`tests.rs`), and declare `pub mod cleanup;` in `crates/vizier-core/src/lib.rs`

---

## Phase 2: Foundational (blocking prerequisites)

**Purpose**: the types, settings source, channel classification, permission and shared delete that every story uses.

**⚠️ CRITICAL**: no user story work starts before this phase is done.

- [X] T003 [P] Add `crates/vizier-core/src/schema/cleanup.rs` (declared in `schema/mod.rs`) with:
  - `CleanupSettings { conversations: Option<u16>, files: Option<u16> }`: serde with `deny_unknown_fields`, `Default` = both `None`, and a `validate()` that enforces 1–3650 and names the field;
  - `CleanupKind { Conversations, Files }`;
  - `CleanupTrigger { Automatic, Webui, Cli }`;
  - `SkipReason { TurnActive, LearningPending, WorkerRunning }`;
  - `CleanupRun`, with every field in data-model.md;
  - `CleanupPreview`;
  - `CleanupCommand { trigger, started_by, settings: Option<CleanupSettings> }`;
  - `CleanupReply::{Done(CleanupRun), InProgress, NothingToClean}`.

  Every type derives serde and, behind the `utoipa` feature, `ToSchema`.
- [X] T004 [P] Add `Retention { Whole, Stream, WithParent }` and the exhaustive `VizierChannelId::retention()` beside `reflects()` in `crates/vizier-core/src/schema/session.rs`, with the mapping from research R4:
  - `Whole`: HTTP, App, Consultation, Task, Trigger, Dream, Reflection, Project, Workspace;
  - `Stream`: DiscordChanel, TelegramChannel, WhatsApp, InterAgent, System;
  - `WithParent`: Subagent.

  Add a unit test that lists one channel of each kind.
- [X] T005 [P] Add the `GlobalConfigValue::Cleanup(CleanupSettings)` variant (key `cleanup`) in `crates/vizier-core/src/schema/global_config.rs`, plus `get_cleanup_settings` / `set_cleanup_settings` helpers next to the shell ones in `crates/vizier-core/src/storage/global_config.rs`
- [X] T006 [P] Add the optional `cleanup` section to the `vizier` config (YAML `vizier.cleanup.{conversations,files}.after_days`) in `crates/vizier-core/src/config/mod.rs`. Map it to `CleanupSettings`. Run `validate()` at load, so an out-of-range value, a non-integer or an unknown key stops startup with the path (for example `vizier.cleanup.files.after_days`). Add tests for a missing section (off), 0, 3651, a string and an unknown key.
- [X] T007 Add `CleanupSource { ConfigFile, Stored }` (default `ConfigFile`) as `RuntimeOptions.cleanup_source` in `crates/vizier-core/src/runtime.rs`. Add `cleanup::effective_settings(deps)` in `crates/vizier-core/src/cleanup/mod.rs`, which reads the config section for `ConfigFile` and the `global_config` row for `Stored`. Depends on T003, T005, T006.
- [X] T008 [P] Add the permission:
  - `SETTINGS_CLEANUP = "settings:cleanup"` in `crates/vizier-core/src/access.rs`;
  - the same string appended after `settings:integrations` in `AVAILABLE_PERMISSIONS` in `crates/vizier-core/src/storage/user.rs`, with the label "Clean up old conversations and files" and the detail "Deletes everyone's conversations";
  - a grant to the system role only in `migrate_users` in `crates/vizier-core/src/dependencies.rs`.
- [X] T009 Add the test `cleanup_permission_reaches_only_the_system_role` in `crates/vizier-core/src/dependencies.rs`, copied from `install_integrations_permission_reaches_only_the_system_role`. It checks new installs and upgrades: the system role gets the permission and no other role does. Depends on T008.
- [X] T010 Move the body of the manual topic delete (after authorization) out of `crates/vizier-core/src/service/topics.rs` into `delete_conversation_fully(deps, session, revoke: RevokeScope) -> Result<Deleted, ClearError>` in `crates/vizier-core/src/session_files/mod.rs`. It covers, in order:
  - the active-turn refusal;
  - detached scripts, UI pages, subagent workers and their conversations;
  - `delete_conversation`;
  - the inbox `Stale` event, published without a user;
  - revoking share links.

  `RevokeScope` is `Holder(user_id)` or `AllHolders`. `Deleted` carries the counts and bytes freed.
- [X] T011 Add revoking a topic's shares for every holder, as `revoke_shares_by_topic` with an `Option<user_id>` or a sibling `revoke_shares_by_topic_any`, in `crates/vizier-core/src/storage/share.rs` and its SQL impl under `crates/vizier-core/src/storage/sql/`. Cover it with a storage test on SQLite. Used by T010 for `AllHolders`. — *Not needed: share revocation already covers every holder of the topic.*
- [X] T012 Make `service::topics::delete` in `crates/vizier-core/src/service/topics.rs` call `delete_conversation_fully(..., RevokeScope::Holder(user))`. Run the existing topic-delete tests and `crates/vizier-http/tests/conformance/groups/topics.rs`: they must stay green with no change of behaviour. Depends on T010 and T011.
- [X] T013 [P] Add the bus subject `Subject::cleanup_cmd()` ("cleanup.cmd"), beside `dream_cmd()` in `crates/vizier-schema/src/subject.rs`, with its subject test entry
- [X] T014 [P] Add the `ServiceError::ManagedByConfig` and `ServiceError::CleanupInProgress` kinds in `crates/vizier-core/src/service/error.rs`. Map both to 409 (codes `managed_by_config` and `in_progress`) in `crates/vizier-http/src/error.rs`. — *Not needed: the existing `Conflict`/`Invalid` errors carry the codes `managed_by_config` and `in_progress`.*

**Checkpoint**: the workspace builds and the existing topic delete passes through the shared delete. User stories can start.

---

## Phase 3: User Story 1 - Old conversations clean themselves up (Priority: P1) 🎯 MVP

**Goal**: with conversation cleanup on, one period after it was turned on and every period after that:
- quiet `Whole` conversations are deleted the way a manual delete deletes them;
- `Stream` channels are trimmed;
- busy conversations, and conversations with learning pending, are skipped.

**Independent test**: turn on conversation cleanup at 1 day with a fixed clock. Make one conversation older than a day and keep one active. Advance past day 1. Only the quiet one and its files are gone, and nothing went before day 1.

### Tests for User Story 1 (write first, they fail until the implementation lands)

- [X] T015 [P] [US1] Write the schedule tests in `crates/vizier-core/src/cleanup/tests.rs`, with a fixed `now`:
  - turning on arms `next_due = now + d`;
  - restarting with the same settings keeps it;
  - a changed period re-arms from now;
  - turning off removes the entry;
  - several missed periods run once (FR-003, FR-004, FR-005, FR-021).
- [X] T016 [P] [US1] Write the run tests in `crates/vizier-core/src/cleanup/tests.rs`:
  - cleanup off deletes nothing, ever (SC-001);
  - a 10-day-old chat stays at 30 days;
  - a 31-day-old `Whole` chat is deleted with its files, pages, workers and share links;
  - an active turn → `skipped TurnActive`;
  - a running subagent → `WorkerRunning`;
  - learning on with `reflected_seq` below the last seq → `LearningPending`;
  - learning off → deleted;
  - an old task-run conversation is deleted together with its `task_run` row;
  - artifacts, memory, learning entries and usage events are untouched (FR-013).
- [X] T017 [P] [US1] Write the stream-trim tests in `crates/vizier-core/src/cleanup/tests.rs`, on a `TelegramChannel` session with mixed ages:
  - rows before the cutoff go with their reactions, platform links, reply audio and session files;
  - newer rows stay;
  - with learning on, rows above `reflected_seq` stay;
  - the session itself remains.

### Implementation for User Story 1

- [X] T018 [P] [US1] Add the candidate queries to the storage traits and the shared SQL impl (`crates/vizier-core/src/storage/history.rs`, `crates/vizier-core/src/storage/sql/`): — *Done in a new `CleanupStorage` trait (`storage/cleanup.rs`, `storage/sqlite/cleanup.rs`) rather than `history.rs`.*
  - quiet sessions per agent, as `max(timestamp) < cutoff` grouped by `(channel, topic)`, falling back to the `session_detail` time when there is no history, in batches of N after a cursor;
  - stream sessions with any row older than the cutoff.

  Use the existing indexes and add no table. Cover it with storage tests on SQLite; the PostgreSQL path goes through `Dialect`.
- [X] T019 [P] [US1] Add `trim_history(session, cutoff, max_seq: Option<i64>) -> TrimResult` in `crates/vizier-core/src/storage/history.rs` and its SQL impl. In one transaction: — *In `CleanupStorage::trim_history`.*
  1. collect the reply-audio attachment keys and the `session_file` ids tied to the rows being removed;
  2. delete those `session_file` rows;
  3. delete the `session_history` rows (reactions and platform links cascade).

  Return the row count, the file ids and the audio keys.
- [X] T020 [US1] Implement `crates/vizier-core/src/cleanup/candidates.rs`. It walks every agent's quiet sessions through T018 and sorts each by `channel.retention()`:
  - `Whole` → a delete candidate;
  - `Stream` → a trim candidate;
  - `WithParent` → skipped, unless its parent conversation no longer exists, in which case it is treated as `Whole`.

  It also decides skips: an active turn (`TurnStorage`, as `has_active_turn` does), a running detached script or subagent, and pending learning, read from `learning_progress` when the agent has learning on.
- [X] T021 [US1] Implement `crates/vizier-core/src/cleanup/schedule.rs`: `reconcile(deps, settings, now) -> Schedule` and `due_kinds(schedule, backlog, now)`. They follow the state transitions in data-model.md against the state keys `cleanup.schedule` and `cleanup.backlog` (through `StateStorage`, times through `time::stored`), plus `advance(kind)` after a run.
- [X] T022 [US1] Implement the conversation part of `cleanup::run(deps, settings, trigger, started_by) -> CleanupRun` in `crates/vizier-core/src/cleanup/mod.rs`:
  - `Whole` candidates go through `delete_conversation_fully(.., AllHolders)` and also delete their `task_run` rows (`crates/vizier-core/src/storage/task_run.rs`);
  - `Stream` candidates go through `trim_history`, then delete blobs through `SessionFiles::delete_blobs` and the reply-audio wavs by key;
  - batches of 200 with a `tokio::task::yield_now` between them, and a 5-minute budget that sets `complete = false` and the backlog flag;
  - every deletion logged with `tracing::info!` (agent, channel, topic); failures are `warn!`, counted in `errors` (first 10 messages kept), and don't stop the run;
  - the run is saved to the state key `cleanup.last_run`.
- [X] T023 [US1] Wire the automatic cycle into the scheduler tick in `crates/vizier-core/src/scheduler/mod.rs`. Under the control gate, on every tick: `effective_settings` → `reconcile` → when a kind is due or backlogged, take the scheduler-owned `tokio::sync::Mutex`, call `cleanup::run(.., Automatic, None)` and `advance` the kind. Reconcile also runs at scheduler start, so a missed run happens once shortly after start.
- [X] T024 [US1] Add a dummyplug end-to-end test in `crates/vizier-core/tests/dummyplug_e2e.rs`:
  - two chats, one aged by moving `session_history.timestamp` back, with conversation cleanup at 1 day and a test clock or forced due;
  - only the aged chat is gone and the other still answers `hello`;
  - with cleanup off, nothing is gone.

**Checkpoint**: automatic conversation cleanup works and is testable on its own (quickstart §1, §2, §4, §5, §6).

---

## Phase 4: User Story 2 - Clean up now (Priority: P1)

**Goal**: a holder of `settings:cleanup` sees a preview of what a run would remove, confirms, and the run happens at once, reaching the scheduler on whichever node holds the gate. It doesn't move the next automatic run.

**Independent test**: with cleanup off, set periods on the page and press "Clean up now". The preview counts match what the confirmed run removes, and cancelling deletes nothing.

### Tests for User Story 2

- [X] T025 [P] [US2] Write the preview and manual-run tests in `crates/vizier-core/src/cleanup/tests.rs`:
  - preview counts equal the counts the following run reports, and preview deletes nothing;
  - a manual run with cleanup off uses the given settings and leaves the schedule untouched;
  - a second run while the mutex is held → `InProgress`;
  - both kinds `None` → `NothingToClean`.
- [X] T026 [P] [US2] Add the conformance group `crates/vizier-http/tests/conformance/groups/cleanup.rs` (registered in `groups/mod.rs`):
  - GET, POST `/preview` and POST `/run` answer 403 with `{ "permission": "settings:cleanup" }` without the permission;
  - they answer 200 with it;
  - `/run` with both null → 400 `nothing_to_clean`;
  - each vector runs through the network router and the dispatcher.

### Implementation for User Story 2

- [X] T027 [US2] Implement `cleanup::preview(deps, settings) -> CleanupPreview` in `crates/vizier-core/src/cleanup/mod.rs` with read-only queries over the same candidates as `run` (T020). Bytes come from `session_file.size`, and from blob sizes for orphans once US3 adds them.
- [X] T028 [US2] Serve `Subject::cleanup_cmd()` as request/reply from the scheduler, beside `serve_dream_commands`, in `crates/vizier-core/src/scheduler/mod.rs`, and only while the gate is open:
  - a locked mutex → `InProgress`;
  - no kind set → `NothingToClean`;
  - otherwise `run` with the given trigger and settings, without touching the schedule.

  Add `send_cleanup_command(deps, CleanupCommand) -> Result<CleanupReply>` in `crates/vizier-core/src/transport/mod.rs`. It waits up to 6 minutes, and a missing responder maps to `ServiceError::Unavailable` ("cleanup is not running on any node").
- [X] T029 [US2] Implement `crates/vizier-core/src/service/cleanup.rs` (declared in `service/mod.rs`). Every function checks `perm::SETTINGS_CLEANUP` first.
  - `get(principal)` returns `{ source, settings, next_runs, running, last_run }`.
  - `preview(principal, Option<CleanupSettings>)`.
  - `run(principal, Option<CleanupSettings>)` sends `CleanupCommand { trigger: Webui, started_by: username }` and maps `InProgress` → `CleanupInProgress` and `NothingToClean` → `BadRequest("nothing_to_clean")`.
- [X] T030 [US2] Add the routes `GET /api/v1/cleanup`, `POST /api/v1/cleanup/preview` and `POST /api/v1/cleanup/run` in `crates/vizier-http/src/api/v1/cleanup.rs`, as thin handlers over `service::cleanup`. Nest them in `crates/vizier-http/src/api/v1/mod.rs`, register them in the OpenAPI doc, and add them to the embedded dispatcher in `crates/vizier-http/src/embedded.rs` if routes are listed there. If `crates/vizier-grpc/src/auth.rs` maps HTTP methods to permissions, add the `settings:cleanup` entries there too.
- [X] T031 [US2] Regenerate `webui/app/api/schema.d.ts`, then add `webui/app/api/endpoints/cleanup.ts` with `getCleanup`, `previewCleanup`, `runCleanup` and `saveCleanup`, built on the existing api client (no `fetch` outside `api/transport/`)
- [x] T032 [US2] **Design gate** (approved 2026-12-18: `design/mockups/session-cleanup.html`). Make a mockup of the Settings › Cleanup page as a dummy HTML file or in the user's design tool, never in repo code. Read `DESIGN.md` and match the settings pages built from `SettingsSection` / `SwitchRow`. Show both themes and these states:
  - desktop editable;
  - server read-only, with "set by the server's configuration";
  - both off ("nothing will be deleted");
  - the next-run dates;
  - the last run's result;
  - the "Clean up now" preview with confirm and cancel;
  - the result shown after a run;
  - in progress;
  - the Tasks page note "older runs were cleaned up".

  Get the user's approval before T033.
- [X] T033 [US2] Build the approved section in `design/src/components/` (a `CleanupSettings` component, or a composition of the existing `SettingsSection`, `SwitchRow`, `Dialog` and `Callout`), with a Storybook story under `design/src/stories/` covering every mockup state. Use only existing `--vz-*` tokens; a new color token needs a role in `webui/app/lib/themes/roles.ts`. Dialogs close on Escape, on an outside press and from a visible close.
- [X] T034 [US2] Add the route `webui/app/routes/settings-cleanup.tsx`, registered as `settings/cleanup` in `webui/app/routes.ts`. It shows the settings, the next runs, the last run and "Clean up now" (preview → confirm → result, with in progress shown). Add its entry in `webui/app/screens/settings/SettingsSidebar.tsx`, shown only with `settings:cleanup`, and the label in `webui/app/lib/permissions.ts`.
- [X] T035 [P] [US2] Add WebUI tests: the sidebar entry is hidden without the permission (`webui/app/screens/settings/SettingsSidebar.test.tsx`), and in a new `webui/app/routes/settings-cleanup.test.tsx`, cancelling the preview sends no run and confirming shows the returned counts — *Sidebar test added; the page's logic is tested in `webui/app/lib/cleanup.test.ts` and the switch in the story's play test. Vitest runs without a DOM here, so there is no click-through test of the dialog.*

**Checkpoint**: Stories 1 and 2 both work. Clean up now runs on demand from the WebUI with a preview.

---

## Phase 5: User Story 3 - Files expire sooner than the chat they belong to (Priority: P2)

**Goal**: file cleanup, on its own period:
- clears the files of quiet conversations and keeps their messages;
- removes stream files older than the cutoff;
- sweeps uploads that no conversation uses, once they are 24 hours old;
- never touches a file that a kept conversation uses.

**Independent test**: turn on file cleanup only, at 1 day. After a day, a quiet chat keeps its messages and its files are gone, the same as with a manual "clear files". A shared file stays.

### Tests for User Story 3

- [X] T036 [P] [US3] Write the file-run tests in `crates/vizier-core/src/cleanup/tests.rs`:
  - a quiet `Whole` chat ends up the same as after `SessionFiles::clear` (messages kept);
  - a file shared with a kept chat stays (FR-010);
  - a stream channel's files older than the cutoff go and newer ones stay;
  - the conversations and files kinds run on their own schedules.
- [X] T037 [P] [US3] Write the orphan-sweep tests in `crates/vizier-core/src/cleanup/tests.rs`, with an in-memory or local `BlobStore`:
  - an unreferenced upload 2 days old is removed;
  - a 1-hour-old one stays;
  - an upload referenced by `session_file`, `reply_audio` or any holder in the inventory stays;
  - an orphan `live_reply_*.wav` older than 24 hours is removed.

### Implementation for User Story 3

- [X] T038 [US3] Write the **upload-holder inventory** (research R9) before any delete code. Read every reader that may keep an `uploads/<file_id>` key:
  - apps: `crates/vizier-core/src/apps/`;
  - artifacts: `crates/vizier-core/src/artifacts/`;
  - Telegram: `crates/vizier-core/src/channels/`;
  - provider uploads: `crates/vizier-core/src/service/providers.rs`;
  - request attachments: `crates/vizier-core/src/schema/request.rs`;
  - live voice: `crates/vizier-core/src/live_voice/`.

  For each, record whether it copies the bytes or keeps the key, as a doc comment on `UploadReferences` in `crates/vizier-core/src/storage/session_file.rs`.
- [X] T039 [US3] Add `UploadReferences::is_upload_referenced(file_id) -> bool` in `crates/vizier-core/src/storage/session_file.rs` and its SQL impl. It covers `session_file`, `reply_audio.attachment` and every key-keeping holder found in T038. Add a pinning test that fails when a new table with an upload-key column appears without being added to the list. Depends on T038. — *In `CleanupStorage::is_upload_referenced`, not `session_file.rs`.*
- [X] T040 [US3] Add `SessionFiles::clear_before(session, cutoff)` in `crates/vizier-core/src/session_files/mod.rs`. It removes the `session_file` rows with `added_at < cutoff` and deletes blobs through the existing reference-counted `delete_blobs`.
- [X] T041 [US3] Implement `crates/vizier-core/src/cleanup/orphans.rs`. It lists `uploads/` through `BlobStore::list`, in pages, and keeps the keys whose `modified` is older than 24 hours and are not `is_upload_referenced`. It deletes each one, counting bytes; a failure is a `warn!` and counted, and the key is retried on the next run. Depends on T039.
- [X] T042 [US3] Add the files kind to `cleanup::run` and `cleanup::preview` in `crates/vizier-core/src/cleanup/mod.rs`:
  - `Whole` → `SessionFiles::clear`;
  - `Stream` → `clear_before`;
  - then the orphan sweep;
  - the same batches, budget, skip rules and logging as T022.

  `files_removed` and `bytes_freed` add up session files, orphans and reply audio.

**Checkpoint**: Stories 1–3 work on their own; a file-only install clears files and keeps text.

---

## Phase 6: User Story 4 - Desktop owner sets it in Settings (Priority: P2)

**Goal**: in the desktop app, the owner turns either cleanup on, sets its period and sees the next run date, all without a restart. The settings and countdown survive a restart.

**Independent test**: in `just app-dev`, turn on file cleanup at 1 day. The next run shows tomorrow, and after restarting the app the date is unchanged.

### Tests for User Story 4

- [X] T043 [P] [US4] Add conformance vectors in `crates/vizier-http/tests/conformance/groups/cleanup.rs`:
  - PUT with source `Stored` → 200, with `next_runs` one period away;
  - a changed period → a new date;
  - PUT with a value of 0 or 3651 → 400;
  - PUT with source `ConfigFile` → 409 `managed_by_config`.

### Implementation for User Story 4

- [X] T044 [US4] Add `service::cleanup::put(principal, CleanupSettings)` in `crates/vizier-core/src/service/cleanup.rs`:
  - check the permission;
  - refuse with `ManagedByConfig` unless the source is `Stored`;
  - `validate()` → `BadRequest`;
  - save through `set_cleanup_settings`, then `reconcile` at once, so the returned `next_runs` reflects the change.
- [X] T045 [US4] Add the `PUT /api/v1/cleanup` route in `crates/vizier-http/src/api/v1/cleanup.rs`, with its OpenAPI entry and dispatcher registration, and regenerate `webui/app/api/schema.d.ts`
- [X] T046 [P] [US4] Set `cleanup_source: CleanupSource::Stored` in the `RuntimeOptions` that the desktop host builds, in `app/src-tauri/src/engine.rs`. Run `cargo clippy` in `app/` on its own.
- [X] T047 [US4] Make the switches and period fields editable in `webui/app/routes/settings-cleanup.tsx` when `source = "settings"`: save calls `saveCleanup` and shows the returned next-run dates. Extend `webui/app/routes/settings-cleanup.test.tsx` to check that saving shows the new date. — *Covered by `lib/cleanup.test.ts` (dirty, restart, first run) for the same reason as T035.*

**Checkpoint**: desktop owners can manage cleanup entirely from Settings.

---

## Phase 7: User Story 5 - Server operator sets it in the config file (Priority: P2)

**Goal**: on a server, the config file sets cleanup. The WebUI shows the settings read-only to holders of the permission, with "Clean up now" still available. A bad value stops startup.

**Independent test**: start a server with conversation cleanup at 1 day. Nothing is deleted at start, the countdown survives a restart, and the WebUI shows the values read-only.

### Tests for User Story 5

- [X] T048 [P] [US5] Add a startup test in `crates/vizier-core/src/config/mod.rs` (or `crates/vizier/src/cli/run.rs` if config loading is tested there): `after_days: 0` stops startup with an error naming `vizier.cleanup.conversations.after_days`
- [X] T049 [P] [US5] Add a scheduler test in `crates/vizier-core/src/cleanup/tests.rs` for the config-file source:
  - first start with the section → armed, nothing deleted;
  - second start with the same values → same `next_due`;
  - a changed value at start → re-armed.

### Implementation for User Story 5

- [X] T050 [US5] Show the read-only state in `webui/app/routes/settings-cleanup.tsx` when `source = "config_file"`, following the approved mockup: values shown, not editable, the "set by the server's configuration" note, and "Clean up now" still available. Add a test case to `webui/app/routes/settings-cleanup.test.tsx`. — *No render test, for the same reason as T035; the state is in the `SetByTheServer` story.*
- [X] T051 [P] [US5] Document the `vizier.cleanup` section in `docs/src/configuration/main-config.md`. Cover the keys, the 1–3650 range, that the section is off when missing, the first run one period after it is turned on, what is deleted versus trimmed per channel, and that the desktop app ignores the section.

**Checkpoint**: server installs are configured by file and shown read-only in the WebUI.

---

## Phase 8: User Story 6 - Operator runs cleanup from the command line (Priority: P3)

**Goal**: `vizier cleanup [--dry-run]` previews or runs a cleanup against the local server and prints the counts, with the exit codes in contracts/cli-and-config.md.

**Independent test**: with periods set, the counts from `vizier cleanup --dry-run` match what `vizier cleanup` then removes. With no server running, it exits 1 with "vizier is not running".

### Tests for User Story 6

- [X] T052 [P] [US6] Add a test in `crates/vizier-core/src/transport/` (next to the existing command-socket tests) that answers `CommandRequest::Cleanup { dry_run: true }` with the preview and `dry_run: false` with the run result, recording `trigger: cli`

### Implementation for User Story 6

- [X] T053 [US6] Add `CommandRequest::Cleanup { dry_run: bool }`, and the reply variants it needs, in `crates/vizier-core/src/schema/commands.rs`. Answer it in `crates/vizier-core/src/transport/mod.rs`:
  - a dry run → `cleanup::preview(effective_settings)`;
  - otherwise → `send_cleanup_command(CleanupCommand { trigger: Cli, started_by: None, settings: None })`.

  No role check: whoever can reach the socket can already stop the server.
- [X] T054 [US6] Add `crates/vizier/src/cli/cleanup.rs` with `vizier cleanup [--dry-run] [-c, --config PATH]`, built like `crates/vizier/src/cli/shutdown.rs` (`VizierCommandClient`), and register it in `crates/vizier/src/cli/mod.rs`. Print one line per count, as in the contract. Exit 1 when:
  - no server is running;
  - there is nothing to clean up;
  - a run is in progress;
  - the server answers "unsupported command" ("this server doesn't support cleanup; upgrade it");
  - the run had errors, which are printed after the counts.

  The clap `///` docs are user-facing.
- [X] T055 [P] [US6] Document `vizier cleanup` in `docs/src/configuration/cli.md`

**Checkpoint**: all six stories work on their own.

---

## Phase 9: Polish & cross-cutting concerns

- [X] T056 Replace the header comment of `crates/vizier-core/src/session_files/mod.rs`, which says there is no automatic collection, with a short note that the cleanup module drives it on a schedule
- [X] T057 [P] Add a "Cleanup" section to `docs/architecture/scheduler.md` covering:
  - it runs under the gate, and manual runs go over `cleanup.cmd`;
  - the mutex, the budget and the backlog;
  - `retention()` must classify every new channel;
  - the shared delete is the only way a conversation is deleted;
  - a new holder of upload keys must join `UploadReferences`.
- [X] T058 Show "older runs were cleaned up" at the end of a task's run list in `webui/app/routes/task.tsx` when its oldest kept run is newer than the conversations period, as in the approved mockup. A trigger's run list gets the same note if it has one. — *Shown to people who can see Settings › Cleanup (others can't read the period). Trigger pages have no run list, so they get no note.*
- [X] T059 Run `cargo clippy --workspace --all-targets` (zero warnings), `cargo test --workspace`, `cargo test -p vizier-core --no-default-features`, and `cargo test -p vizier-core --no-default-features --features channel-telegram` for the stream trim. Then run `cd app && cargo clippy` and `just web-check` (typecheck, token lint, vitest). — *Run per package on Windows (a disk-full build had damaged the cache); it found `cleanup.cmd` missing from the bus contracts, now added.*
- [ ] T060 Walk [quickstart.md](quickstart.md) §1–§10 on a dummyplug agent with `just run`, and §8 with `just app-dev`. Note in the PR any step that could not be run, for example §5 without a Telegram test bot. — *Walked on 2026-12-18 on a scratch workspace: §1–§7, §9 and §10 pass (§5 by inserting rows, with no test bot; the upgrade case of §9 is left to its unit test). §8 not yet: the dev desktop app uses the real desktop workspace.*

---

## Dependencies & execution order

### Phase dependencies

- **Setup (Phase 1)**: none.
- **Foundational (Phase 2)**: after Setup; it blocks every story.
- **US1 (Phase 3)**: after Foundational. This is the MVP.
- **US2 (Phase 4)**: after Foundational.
  - The engine tasks T027–T028 reuse T020–T022 from US1, so US2's engine half follows US1.
  - Its UI half starts with the T032 design gate, which can run in parallel with US1.
- **US3 (Phase 5)**: after Foundational. It reuses the run loop from T022, so it follows US1 if one person does both; T038–T041 can start alongside US1.
- **US4 (Phase 6)**: after US2, for the service, route and page.
- **US5 (Phase 7)**: after US2, for the page. T048, T049 and T051 can start right after Foundational.
- **US6 (Phase 8)**: after US2's T027 and T028, for the preview and the bus command.
- **Polish (Phase 9)**: after the stories it touches. T058 needs the approved mockup from T032.

### Story dependency graph

```text
Setup → Foundational ─┬─ US1 (MVP) ─┬─ US2 engine ─┬─ US4
                      │             │              ├─ US5 (page)
                      │             │              └─ US6
                      │             └─ US3
                      └─ T032 mockup (gate) → T033 → US2/US4/US5 UI
```

### Within each story

- Tests are written first and fail until the implementation lands.
- Storage → candidates/schedule → run → scheduler/bus → service → HTTP → UI.
- No `design/` or `webui/` UI code before the T032 mockup is approved.

## Parallel opportunities

- **Foundational**: T003, T004, T005, T006, T008, T013 and T014 touch different files and can run together. T010–T012 (the shared delete) can run alongside them.
- **US1**: tests T015, T016 and T017 together; storage T018 and T019 together.
- **US2**: T025 and T026 together; the T032 mockup alongside all engine work.
- **US3**: T036 and T037 together; the T038 inventory can start as soon as Foundational is done.
- **Across stories**: US5's T048, T049 and T051, and US6's T055, can run while US2 and US3 are in progress.

### Parallel example: User Story 1

```text
Task: "Schedule tests in crates/vizier-core/src/cleanup/tests.rs" (T015)
Task: "Run tests in crates/vizier-core/src/cleanup/tests.rs" (T016)
Task: "Stream-trim tests in crates/vizier-core/src/cleanup/tests.rs" (T017)
Task: "Candidate queries in storage/history.rs + sql/" (T018)
Task: "trim_history in storage/history.rs + sql/" (T019)
```

(T015–T017 share one test file: write them in one sitting or as separate `mod` blocks.)

## Implementation strategy

### MVP first (User Story 1 only)

1. Phase 1 and Phase 2. The checkpoint is that the existing manual delete still passes through the shared delete.
2. Phase 3 (US1): automatic conversation cleanup from the config file.
3. **Stop and validate**: quickstart §1, §2, §4, §5 and §6 on dummyplug, plus `cargo test`.

At that point, a server operator can already stop history from growing by editing the config.

### Incremental delivery

1. **US2**: Clean up now, plus the Settings page (after the mockup is approved). This gives a safe way to see what a period removes.
2. **US3**: file cleanup and the orphan sweep. This is where most of the space comes back.
3. **US4 and US5**: the desktop editable state and the server read-only state of the same page.
4. **US6**: `vizier cleanup` for operators.
5. **Polish**: the docs, the Tasks page note, the full check run and the quickstart walk.

## Notes

- [P] = different files and no unfinished dependency.
- Commit after each task or logical group, with conventional commits such as `feat(cleanup): …` and `refactor(topics): …`.
- Stage only this feature's files. The workspace has unrelated untracked files that must never be committed.
- The orphan sweep (T038–T041) is the riskiest delete: don't skip the inventory or the pinning test.
