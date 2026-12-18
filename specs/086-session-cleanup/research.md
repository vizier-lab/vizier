# Research: Automatic Cleanup of Old Conversations and Files

## What exists today

- `session_files/mod.rs` is the one service for clearing a conversation's files and deleting a conversation's records: it refuses while a turn is active, deletes records before blobs, and deletes an upload only when `session_file_reference_count(file_id)` is 0. Its header says "deliberately no timer, retention setting or automatic collection". This feature reverses that on purpose; the header changes with it.
- `service/topics.rs::delete` is the full manual delete of a WebUI topic: refuse on active turn → detached scripts → UI pages → subagent workers and their conversations → `SessionFiles::delete_conversation` → inbox `Stale` event → revoke share links. It is reachable only for `VizierChannelId::from_web` channels.
- `scheduler/mod.rs` already has a once-a-day housekeeping block (trigger purge, notification purge, expired connect codes) on the scheduler tick, which runs only while the control gate is open, so on one node.
- History lives in `session_history` (`timestamp` and `seq` indexed). `message_reaction`, `reply_audio` and `platform_message_link` cascade from it. `session_file.history_uid` ties a file to the message it arrived with.
- `learning_progress` holds, per chat, `reflected_seq` and when it is due.
- Roles hold permission strings from `storage/user.rs::AVAILABLE_PERMISSIONS`; `migrate_users` brings a new permission to the system role only (pinned by `install_integrations_permission_reaches_only_the_system_role`).
- The command socket (`CommandRequest`, answered in `transport/mod.rs`) serves `vizier shutdown` and `vizier agent ps`.
- Dream commands reach the scheduler over the bus (`Subject::dream_cmd`), so they work on any node of a cluster.
- `BlobStore::list(prefix)` returns `BlobMeta { key, size, modified }`.

## Decisions

### R1. Where the settings live

- **Decision**: One `CleanupSettings` value, `{ conversations: Option<Days>, files: Option<Days> }` (`None` = off). Its source is chosen by the host through `RuntimeOptions.cleanup_source`:
  - `ConfigFile` (the default, servers): read from the YAML section `vizier.cleanup`. It can't be changed at run time; the service refuses edits with `ManagedByConfig`.
  - `Stored` (the desktop app): kept in `global_config` as a new `GlobalConfigValue::Cleanup` variant, edited through the service. The YAML section is ignored.
- **Rationale**:
  - The WebUI reads and writes one HTTP route on both editions. The route goes through the embedded dispatcher on the desktop, so there's no desktop-only IPC or `desktop.json` field to keep in step with the engine.
  - A change takes effect at once because the scheduler reads the value on its next check.
  - Following the `apps`/`share_workspace` pattern, the host decides what is editable, not a config flag.
- **Alternatives**:
  - `desktop.json` with a live push into the engine: needs a second channel into core and a second read path for the WebUI.
  - Editable in the DB on servers too: the spec says servers are configured by file.

### R2. The countdown

- **Decision**: State key `cleanup.schedule` holds, per kind, `{ after_days, armed_at, next_due }`. At startup and on each scheduler check, the effective settings are compared with it:
  - newly on, or a changed period → `armed_at = now`, `next_due = now + period`;
  - off → the kind's entry is removed;
  - unchanged → kept.

  A kind runs when `now >= next_due`; afterwards `next_due += period` (or `now + period` if several periods were missed, so it runs once).
- **Rationale**:
  - Restarts with the same settings keep the countdown (FR-005).
  - A config-file change counts as a change made at that start, with no extra bookkeeping.
  - The `state` table already survives restarts and works on both backends.
- **Alternatives**:
  - A cron expression: the spec asks for "every N days from turning it on", not wall-clock times.
  - A new table: one JSON value is enough.

### R3. Where a run happens, and only one at a time

- **Decision**:
  - **Automatic runs**: the scheduler tick checks `next_due` (cheap) every tick.
  - **Manual runs** (WebUI and CLI): published on a new bus subject `cleanup.cmd` as a request with a reply. The scheduler serves it next to `dream_cmd`, and only while the gate is open.
  - **Overlap**: the scheduler owns one `tokio::sync::Mutex`; a manual request that finds it locked is answered `InProgress`.
  - **Time budget**: a run stops after 5 minutes or between batches of 200 conversations. It sets `cleanup.backlog = true`, so the next tick continues the same kinds without waiting a period.
  - **Reply to manual requests**: sent when the run ends. Because of the budget, it always arrives within a bounded time; the requester waits up to 6 minutes.
- **Rationale**:
  - The gate already makes the scheduler a single runner across nodes.
  - Going through the bus makes "Clean up now" on a gateway node reach the leader, the same way dream commands do.
- **Alternatives**:
  - A DB lease row: duplicates what the gate gives.
  - Running on the node that received the request: two nodes could run at once.

### R4. What a "conversation" is, per channel

- **Decision**: A new exhaustive method `VizierChannelId::retention() -> Retention`, placed beside `reflects()` so a new channel must be classified:
  - `Whole`: HTTP, App, Consultation, Task, Trigger, Dream, Reflection, Project, Workspace. Each is one bounded conversation; it is deleted whole once its last message is older than the period.
  - `Stream`: DiscordChanel, TelegramChannel, WhatsApp, InterAgent, System. These are one never-ending conversation. Messages older than the period are trimmed and the conversation stays.
  - `WithParent`: Subagent. It goes with its parent conversation, as manual delete already does. A worker conversation whose parent no longer exists is treated as `Whole`.
- **Task and trigger runs**: each firing is its own conversation (`Task(slug, time)`, `Trigger(slug, time)`), so deleting old run conversations is the trim the spec asks for. Their `task_run` rows go too: the run history page reads a run's response from its conversation, which would be gone.
- **Rationale**: Principle II. One classification on the type, no branching on channel kind in the cleanup loop.

### R5. Age of a conversation

- **Decision**: The age is `max(session_history.timestamp)` for the session. A conversation with no history (a topic created and never used) uses its `session_detail` time. One aggregate query per agent, grouped by `(channel, topic)` and filtered by `HAVING max(timestamp) < cutoff`, returns the candidates in batches.
- **Rationale**: "Old" means quiet, per the spec. `idx_sh_agent_time` and `idx_sh_session` exist.

### R6. One definition of deleting a conversation

- **Decision**: Move the body of `service/topics.rs::delete`, after authorization, into `session_files` (or a new `conversations` module beside it) as `delete_conversation_fully(deps, session, revoke_as: RevokeScope) -> Result<Deleted, ClearError>`.
  - The manual delete calls it with the person's revoke scope; cleanup calls it with `AllHolders`. This needs a storage method `revoke_shares_by_topic_any`, or the existing one with `Option<user>`.
  - The inbox `Stale` event is published without a user, so every viewer reloads.
- **Rationale**: Spec assumption: one definition of deleting a conversation. It also brings detached scripts, pages and workers to non-web conversations, which the manual path never reached.

### R7. Trimming a stream conversation

- **Decision**: A new storage method `trim_history(session, cutoff, max_seq) -> TrimResult` runs in one transaction. It collects and then deletes:
  - the `session_history` rows with `timestamp < cutoff AND seq <= max_seq`;
  - the `reply_audio` attachments of those rows, collected before the delete;
  - the `session_file` rows whose `history_uid` is among them;
  - the dependent `message_reaction` and `platform_message_link` rows, through the cascade.

  `max_seq` is `learning_progress.reflected_seq` when the agent has learning on (so unlearned messages stay, FR-012), and unbounded otherwise. Messages of a running turn are newer than any cutoff of 1 day or more, and the session is skipped anyway while a turn is active. Blobs are deleted after the commit through `SessionFiles::delete_blobs` (reference-counted). The reply audio wavs are deleted by key.
- **Fencing**: Not needed. Like manual delete, trimming removes history of conversations that are not in flight; it does not advance in-flight work. A turn starting between the active-turn check and the trim writes rows newer than the cutoff.

### R8. File cleanup

- **Decision**:
  - `Whole` conversations quiet for longer than the file period: `SessionFiles::clear(session)`, the existing manual "clear files".
  - `Stream` conversations: `session_file` rows with `added_at < cutoff` are removed through a new `SessionFiles::clear_before(session, cutoff)`, using the same reference-counted blob delete.
- **Rationale**: Reuses the one service. A shared file stays (FR-010).

### R9. Orphan files

- **Decision**: In a file cleanup run, list `uploads/` with `BlobStore::list`. A `file_id` is an orphan when:
  - its blob's `modified` is older than 24 hours, and
  - it appears in no `session_file` row and no `reply_audio.attachment`, and
  - no other holder of upload ids refers to it.

  **Verification before implementation:**
  - Inventory every reader that may keep an `uploads/<file_id>` key: apps (`apps/files.rs`, `apps/database.rs`), artifacts (`artifacts/mod.rs`), telegram, provider uploads (`service/providers.rs`), `schema/request.rs` attachments.
  - Each holder either copies (no reference) or gets an "is referenced" query in a new `UploadReferences` storage method.
  - A test pins the list.
- **Rationale**: This is the one delete that has no conversation behind it, so it carries the most risk. The inventory turns "orphan" into a checked fact.

### R10. Permission

- **Decision**:
  - A new role permission `settings:cleanup` ("Clean up old conversations and files", detail "Deletes everyone's conversations"), appended to `AVAILABLE_PERMISSIONS` after `settings:integrations`.
  - `migrate_users` brings it to the system role only, with a test copied from the integrations one.
  - The WebUI hides the Settings entry without it.
  - The desktop principal holds the system role, so the owner has it.
  - If `vizier-grpc` exposes the routes, it gets the same entry in `auth.rs`.
- **Rationale**: This follows the integrations precedent exactly.

### R11. CLI

- **Decision**:
  - `vizier cleanup [--dry-run] [-c PATH]` sends `CommandRequest::Cleanup { dry_run }` over the command socket.
  - The node's command handler calls the same core service as the WebUI: the preview for `--dry-run`, or a bus request otherwise.
  - The JSON report is printed as text lines.
  - An old daemon answers "unsupported command", and the CLI says to upgrade the server.
- **Who may run it**: no role check. Anyone who can reach the command socket can already stop the server.

### R12. Defaults and validation

- **Decision**:
  - A missing `cleanup` section means both kinds are off.
  - `after_days` must be an integer from 1 to 3650; anything else fails `VizierConfig` deserialization with the field path, which stops startup (FR-018).
  - The same bounds apply to the service's PUT, which answers `BadRequest`.
- **Alternatives**: A duration string (`90d`). The UI and the spec speak only in days, so a plain integer is simpler.
