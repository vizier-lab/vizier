# Implementation Plan: Automatic Cleanup of Old Conversations and Files

**Branch**: `086-session-cleanup` | **Date**: 2026-12-18 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/086-session-cleanup/spec.md`

## Summary

This adds an install-wide cleanup with two kinds: conversations and files. It is off by default. When a kind is turned on, it runs one period later, then every period after that. It can also be started by hand from WebUI Settings or with `vizier cleanup`.

**What a conversations run does**:
- Deletes bounded conversations (WebUI and app chats, task and trigger runs, consultations, dreams, reflections) that have been quiet longer than the period. It uses one shared delete, pulled out of today's manual topic delete.
- Trims old messages from never-ending channels (Discord, Telegram, WhatsApp, agent-to-agent).

**What a files run does**:
- Clears the files of quiet conversations through the existing session-files service.
- Removes uploads that no conversation uses, once they are 24 hours old.

**Where it runs**: in the scheduler, under the control gate, so on one node only. Manual runs reach it over a new bus subject.

**Where the settings come from**:
- Servers: the config file.
- The desktop app: a `global_config` row, edited through a new `/api/v1/cleanup` route on both editions.

A new `settings:cleanup` role permission guards the WebUI. On upgrade, only administrators get it.

## Technical Context

**Language/Version**: Rust (workspace edition), TypeScript/React for the WebUI

**Primary Dependencies**: existing only. tokio, serde, axum (`vizier-http`), clap (`vizier`), the bus (`vizier-schema`), React Router and the `design/` components. No new crates.

**Storage**: SQLite (default) and PostgreSQL through `SqlStorage`/`Dialect`. Blobs through `BlobStore`, local or S3. No new tables. It uses two `state` keys, a `global_config` variant and new storage methods (`trim_history`, candidate queries, the upload-reference check, revoking shares by topic for every holder).

**Testing**:
- Unit and storage tests with `cargo test --workspace`, using a fixed `now` and both backends where the SQL is new.
- Conformance vectors for `/api/v1/cleanup`, run through the network router and the dispatcher.
- `cargo test -p vizier-core --no-default-features` for the core paths with no channel flags.
- WebUI tests with vitest under `just web-check`.
- End to end: the dummyplug steps in [quickstart.md](quickstart.md), with the automatable ones in `tests/dummyplug_e2e.rs`.

**Target Platform**: Linux, macOS and Docker servers; the desktop app on macOS, Linux and Windows.

**Project Type**: a Rust workspace (engine library, HTTP gateway, CLI binary) with a web frontend and a Tauri desktop host.

**Performance Goals**:
- A run over 10,000 old conversations doesn't noticeably slow chat replies.
- Runs work in batches of 200 conversations, with a short yield between batches.
- A run stops at its 5-minute budget and continues on the next tick.

**Constraints**:
- Nothing is deleted while cleanup is off.
- A conversation with a running turn, a running worker or pending learning is never deleted or trimmed.
- A file still used by a kept conversation is never removed.
- At most one run at a time across the install.

**Scale/Scope**: installs with up to around 10⁵ conversations and 10⁶ history rows. Candidate queries use the existing `session_history` indexes.

## Constitution Check

| Gate | Status | Notes |
|---|---|---|
| I. Lean by default | ✅ | No new crate, table or trait. Two state keys and one config section. The source switch is one enum on `RuntimeOptions`, needed because the two editions really do differ. |
| II. DRY via traits | ✅ | The per-channel shape is one exhaustive method on `VizierChannelId` (as `reflects()` is), not branches in the loop. Deleting and clearing files reuse one implementation each. Manual delete moves onto the shared delete, so no second copy exists. |
| III. Self-contained | ✅ | Works on SQLite and local files; PostgreSQL and S3 go through the same traits. |
| IV. Portability | ✅ | No OS calls. Blobs and storage go through their abstractions. |
| V. Errors and observability | ✅ | `crate::Result`. Every deletion is a `tracing::info!` with agent and conversation; failures are `warn!` and don't stop the run. |
| Ownership fencing | ✅ (n/a) | A delete or trim of a conversation that isn't in flight is not a fenced write (research R7). `learning_progress` rows are only deleted, as the manual delete already does. |
| Agent seam | ✅ | Cleanup is engine-side storage and blob work. It doesn't read a running agent's memory; active-turn checks use `TurnStorage`, as manual delete does. |
| Authorization in core | ✅ | `service::cleanup` checks `settings:cleanup`; handlers are thin. |
| Time | ✅ | `Timestamp = DateTime<Local>`, `time::now()`, and stored text times through `time::stored`. |
| Storage | ✅ | New methods on the shared `SqlStorage`. PostgreSQL needs no schema change (no new tables). |
| Scheduled-run framing, side chats, reflections | ✅ (n/a) | No agent requests are sent. |
| Integrations, platform senders, apps, telemetry | ✅ (n/a) | Apps' files are not touched. |
| Compatibility code (#82) | ✅ | None added. The permission upgrade uses the existing `migrate_users` path, as `settings:integrations` did. |
| Feature flags | ✅ | Cleanup is core behaviour, so no flag. `channel-*` flags only decide whether stream channels exist. |
| Design before UI code | ⏳ gate | A Settings › Cleanup mockup (both themes, desktop and server read-only states, preview and confirm, last run) must be approved before any `design/` or `webui/` code. It is the first task of the UI phase. |
| E2E via dummyplug | ✅ | quickstart.md scripts every story. |
| Matching submodule branches | ⏳ | Run `just checkout 086-session-cleanup` to create the branch in `landing` and `dummyplug`. Neither changes. |
| Lint hygiene | ✅ | Zero clippy warnings in both workspaces and no token-lint findings. |

Re-check after design: no violations, so Complexity Tracking is empty.

## Project Structure

### Documentation (this feature)

```text
specs/086-session-cleanup/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── http-api.md
│   └── cli-and-config.md
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code

```text
crates/vizier-core/src/
├── schema/cleanup.rs              # CleanupSettings, CleanupRun, CleanupPreview, CleanupCommand/Reply
├── schema/session.rs              # VizierChannelId::retention() -> Retention
├── schema/global_config.rs        # GlobalConfigValue::Cleanup
├── schema/commands.rs             # CommandRequest::Cleanup { dry_run }
├── config/mod.rs                  # VizierConfig.cleanup (YAML), validation 1–3650
├── runtime.rs                     # RuntimeOptions.cleanup_source
├── cleanup/                       # new module
│   ├── mod.rs                     # run(deps, settings, trigger) -> CleanupRun; preview(...)
│   ├── schedule.rs                # countdown reconcile against state keys
│   ├── candidates.rs              # batched queries for quiet conversations
│   ├── orphans.rs                 # uploads sweep with UploadReferences
│   └── tests.rs
├── session_files/mod.rs           # delete_conversation_fully (moved from service/topics.rs), clear_before
├── storage/{history,session_file,shares,…}.rs + sqlite/ impls   # trim_history, candidates, upload refs
├── scheduler/mod.rs               # due check per tick, serve cleanup.cmd, mutex
├── transport/mod.rs               # send/serve cleanup command (request/reply); CommandRequest::Cleanup handling
├── service/cleanup.rs             # get / put / preview / run, permission check
├── service/topics.rs              # manual delete calls the shared delete
├── storage/user.rs, dependencies.rs  # settings:cleanup + migrate_users
└── access.rs                      # perm::SETTINGS_CLEANUP

crates/vizier-schema/src/          # Subject::cleanup_cmd()
crates/vizier-http/src/api/v1/cleanup.rs  (+ mod.rs nest, error.rs mapping, OpenAPI, conformance group)
crates/vizier-grpc/src/auth.rs     # permission entries if the routes are exposed there
crates/vizier/src/cli/cleanup.rs   # `vizier cleanup [--dry-run]` (+ cli/mod.rs)
app/src-tauri/src/engine.rs        # RuntimeOptions.cleanup_source = Stored

design/                            # CleanupSettings section story (after the mockup is approved)
webui/app/
├── routes/settings-cleanup.tsx
├── screens/settings/SettingsSidebar.tsx   # entry, only with settings:cleanup
├── lib/permissions.ts             # label for settings:cleanup
└── api/schema.d.ts                # regenerated

docs/architecture/scheduler.md     # a "Cleanup" section (the invariants above)
docs/src/configuration/…           # the cleanup section and `vizier cleanup`
```

**Structure Decision**:
- The engine work goes in `vizier-core` (a new `cleanup` module, with storage methods on the shared `SqlStorage`).
- The route goes in `vizier-http`, the CLI command in `vizier`, and the host choice in `app/src-tauri`.
- The UI is built in `design/` first and then used in `webui/`, after the mockup is approved.

## Phases

1. **Foundation**:
   - settings type, config section and validation, `global_config` variant, `RuntimeOptions.cleanup_source`;
   - `retention()`;
   - the permission and its upgrade test.
2. **Shared delete**: move manual delete into `delete_conversation_fully`, with manual delete calling it. Existing topic-delete tests must stay green.
3. **Engine**:
   - candidates, trim and orphans;
   - `cleanup::run` and `preview` with the budget and batches;
   - the countdown in the scheduler;
   - the bus command and mutex.

   Unit tests use a fixed clock, for each FR from 001 to 013, 015, 020 and 021.
4. **Surfaces**: `service::cleanup`, the HTTP routes and conformance vectors, and `vizier cleanup`.
5. **UI**: mockup → approval → `design/` story → `webui` route, sidebar entry and permission label.
6. **Docs and checks**: the architecture note, user docs, and the quickstart run on dummyplug. Change the `session_files` header comment, which now says the opposite.

## Risks

- **Orphan sweep deleting a live file**. Mitigation: the upload-holder inventory and a pinning test (research R9), plus the 24-hour grace period.
- **Deleting task runs changes the Tasks page history.** This is intended (the spec trims task history), but the Tasks page should show "older runs were cleaned up" instead of a gap. The mockup covers it.
- **A leader change mid-run on a cluster** could, very rarely, start a second run. Deletions are idempotent and each conversation's delete is self-contained, so the worst case is a skipped count reported twice.

## Complexity Tracking

None.
