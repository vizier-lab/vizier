# Scheduler

## Scheduler (`crates/vizier-core/src/scheduler/`)

Cron (`croner`, evaluated in the instance's local time, see **Time** below) and one-time task execution, plus `scheduler/dream/` — a periodic dream per agent (`dream_schedule` in the agent config) that tidies up what reflections saved, with a restricted tool subset (`VizierTools::LEARNING_TOOL_NAMES`).

**Task runs** (`specs/011-task-completion-reports/`): every firing is recorded as one `task_run` row (`TaskRunStorage`), opened before dispatch and closed from the `send_request` response channel the way `DreamScheduler` already does — `answered`, `no_response` (dispatch failed or the turn produced no message) or `interrupted` (swept by `recovery::recover_control` when `control` is claimed, since nothing can legitimately be running before the scheduler starts). A fired one-time task is **deactivated, not deleted**; deleting it before dispatch is what used to leave nothing to hang a result on. The `running` row *is* the overlap lock, replacing an in-memory `HashSet` that was inserted and removed within one loop iteration and so never actually spanned a run. Recording failures are logged and never abort the run.

`VizierChannelId::Task::to_slug()` renders its timestamp **in full**, so each firing gets its own conversation; it used to render `timestamp_subsec_nanos()` of a second-truncated time — always `0` — so every run of a task collided into `task__{slug}__0`. A run's response is never stored: it is the last `Response` carrying message content in that run's session, read through `storage::task_run::task_run_response`. Runs surface over `GET /agents/{id}/tasks/{slug}/runs` (key-set cursor on `(ran_at, id)`) and `.../runs/{run_id}/history`, and to the agent itself through `list_task_runs` / `get_task_run_detail` (both in `LEARNING_TOOL_NAMES` — a task's own session is never reflected on, so these are the only route by which a task's outcome reaches memory).

`Task.requester` (a `Requester` enum of `User(String)` / `Agent(AgentId)`) replaced the free-form `Task.user`: `POST`/`PUT /tasks` take it from the authenticated caller and ignore any `user` in the body, and the agent tools have it declare own-initiative versus a named person. A scheduled run's system prompt gains `system_prompt/scheduled_run.rs` and its frontmatter reads `sender: scheduler` with `task` and `requested_by`.

**The one thing to get right here**: the scheduled-run framing is selected on `VizierSession::is_scheduled_task()` — the session's *channel* — never on the request content kind. `VizierRequestContent::Unattended` (renamed from `Task`, since its other senders are dreams and reflections) is sent by them too, which carries its own framing; branching on it double-frames every dream.

## Learning from chats (`crates/vizier-core/src/learning/`, `scheduler/dream/`)

**Reflection is not the scheduler's.** Each agent's own loop (`agents/process.rs`) runs it: a turn that ends makes its chat due `QUIET_PERIOD` later, in the same write that closes the turn (`TurnStorage::finish_turn`), and a checkpoint makes it due at once. Due times live in `learning_progress`, so they survive restarts and moves; the loop only holds the next moment to look. A claimed chat is run by `VizierAgent::reflect` on a `Reflection(chat)` channel: the chat's own prompt and history (so the provider's prompt cache holds), one instruction, nothing written to the chat.

- **What is read** is the next *stretch* after `reflected_seq` (`learning/stretch.rs`): up to the newest row, or up to a checkpoint, which is why a chat that stays quiet never needs one made.
- **Silent reads count as activity**: each one (a group message not addressed to the agent) makes the chat due `QUIET_PERIOD` later again, chime-in or not, so a lively channel is reflected on once it settles. A stretch the agent only read yields no reflection and stays unread until the agent takes part (`next_stretch`).
- **A busy chat waits**, and so does one with a subagent or a detached script still to report.
- **Limits**: `reflection.max_per_agent` and `reflection.max_per_node` (a node-wide semaphore). There is no cluster total.
- **Failures** retry after `RETRY_DELAYS`; a rate limit waits `RATE_LIMIT_DELAY` without counting.
- **Changes are recorded as they happen** (`learning_change`, keyed on the reflection's id), so a retry is told what it already did and a memory's history can link to its entry. A reflection that changed nothing and noticed nothing writes no entry.
- **`learning_since`** (a state key) is the point before which nothing is read: set when an agent is created, when reflection is turned on, and at the upgrade from the last dream.

**A dream** has one stage, `Review`: one turn per batch of unreviewed entries (at most 40, or 24,000 characters), each batch marked reviewed only when its turn answers. With nothing unreviewed no model is called, and the schedule still moves. `DreamStage::Extraction` and `Consolidation` remain only to read old journals.

## Cleanup (`crates/vizier-core/src/cleanup/`)

Deletes old conversations and files. The scheduler calls `cleanup::tick` on every tick; requests from the WebUI and `vizier cleanup` reach the node that runs the scheduler over the `cleanup.cmd` bus subject, so only that node ever cleans up.

- **Settings come from one place.** A server reads `vizier.cleanup` (`CleanupSource::ConfigFile`); the desktop app keeps them in `global_config` under `cleanup` (`Stored`). `PUT /cleanup` is refused (409 `managed_by_config`) on a server.
- **The schedule** (`schedule.rs`) is stored state, `cleanup.schedule`: per kind, its period, when it was armed and when it is next due. `reconcile` compares it with the settings: a new or changed period arms it again one full period out; so nothing is deleted on the day it is turned on. A run that hits its budget (`RUN_BUDGET`, 5 minutes) leaves a `cleanup.backlog` and the next tick carries on, without waiting a period.
- **What a conversation gets** is decided by its channel's `Retention` (`VizierChannelId::retention()`): `Whole` (chats, tasks) is deleted through `session_files::delete_conversation_fully`, the same path as deleting a chat by hand; `Stream` (Discord, Telegram, WhatsApp, agent-to-agent, system) is trimmed by `trim_history`, never past `learned_up_to`; `WithParent` (workers) goes only with its parent.
- **Skips are not failures.** A chat with an active turn, learning pending, or a worker running is counted in `skipped` and tried next run.
- **Uploads** nothing references are swept by `orphans.rs` after a 24-hour grace. `is_upload_referenced` is the one place that knows every column a file id can sit in; `every_place_that_keeps_an_upload_is_checked` fails when a new one appears.
- **One run at a time**: `CleanupLock` on the node. A second request answers `InProgress` (409 `in_progress`).
- **Preview equals run**: `preview` walks the same candidates and counts what `run_at` would do; a test pins that the two agree.
- The last run is kept in state `cleanup.last_run`, for Settings › Cleanup. There is no history of runs.

