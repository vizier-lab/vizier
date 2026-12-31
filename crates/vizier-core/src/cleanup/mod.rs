//! Deleting old conversations and files on a schedule, or when someone asks.
//!
//! Two cleanups, each off unless given a period: conversations quiet for longer are deleted the
//! way a person deletes them (and channels that keep going, such as a Telegram chat, have their
//! old messages trimmed), and files of conversations quiet for longer are cleared, along with
//! uploads nothing uses. Artifacts, memory and the learning journal are never touched.
//!
//! Automatic runs happen on the scheduler, under the control gate. A run asked for from the
//! WebUI or the command line goes over the bus to that same node, so only one runs at a time.

pub(crate) mod candidates;
pub(crate) mod orphans;
pub mod schedule;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use std::time::{Duration as StdDuration, Instant};

use chrono::Duration;

use crate::dependencies::VizierDependencies;
use crate::schema::cleanup::{
    CleanupCommand, CleanupKind, CleanupPreview, CleanupReply, CleanupRun, CleanupSettings,
    CleanupStatus, CleanupTrigger, SkipReason, SkippedCount,
};
use crate::schema::{GlobalConfigEntry, GlobalConfigValue};
use crate::session_files::ClearError;
use crate::storage::cleanup::{CleanupStorage, DatedSession};
use crate::storage::global_config::GlobalConfigStorage;
use crate::storage::session_file::SessionFileStorage;
use crate::storage::state::StateStorage;
use crate::time::Timestamp;

use candidates::{Learners, Pages, Treatment};

pub use crate::schema::cleanup::CleanupSource;

/// A run stops after this long and carries on at the next check.
pub const RUN_BUDGET: StdDuration = StdDuration::from_secs(5 * 60);
/// The key of the stored settings in `global_config`.
pub const SETTINGS_KEY: &str = "cleanup";
const LAST_RUN_KEY: &str = "cleanup.last_run";
/// Kept in a run's report; the rest are only counted.
const MAX_ERROR_MESSAGES: usize = 10;
/// Recorded on the share links a cleanup revokes.
const REVOKED_BY: &str = "cleanup";

/// Only one run at a time on this node; a second request is told one is in progress.
#[derive(Clone, Default)]
pub struct CleanupLock(Arc<tokio::sync::Mutex<()>>);

impl CleanupLock {
    pub(crate) fn try_take(&self) -> Option<tokio::sync::OwnedMutexGuard<()>> {
        self.0.clone().try_lock_owned().ok()
    }

    pub fn is_held(&self) -> bool {
        self.0.try_lock().is_err()
    }
}

/// The periods in force: the config file's on a server, the stored ones in the desktop app.
pub async fn effective_settings(deps: &VizierDependencies) -> anyhow::Result<CleanupSettings> {
    match deps.cleanup_source {
        CleanupSource::ConfigFile => Ok(deps.config.cleanup.settings()),
        CleanupSource::Stored => stored_settings(deps).await,
    }
}

/// The periods saved from Settings; off when none were saved.
pub async fn stored_settings(deps: &VizierDependencies) -> anyhow::Result<CleanupSettings> {
    Ok(match deps.storage.get_global_config(SETTINGS_KEY).await? {
        Some(GlobalConfigEntry { value: GlobalConfigValue::Cleanup(settings), .. }) => settings,
        _ => CleanupSettings::default(),
    })
}

pub async fn save_stored_settings(deps: &VizierDependencies, settings: CleanupSettings) -> anyhow::Result<()> {
    deps.storage
        .upsert_global_config(&GlobalConfigEntry {
            key: SETTINGS_KEY.to_string(),
            value: GlobalConfigValue::Cleanup(settings),
        })
        .await
}

pub async fn last_run(deps: &VizierDependencies) -> Option<CleanupRun> {
    match deps.storage.get_state(LAST_RUN_KEY.to_string()).await {
        Ok(Some(value)) => serde_json::from_value(value).ok(),
        _ => None,
    }
}

async fn save_last_run(deps: &VizierDependencies, run: &CleanupRun) {
    let saved = match serde_json::to_value(run) {
        Ok(value) => deps.storage.save_state(LAST_RUN_KEY.to_string(), value).await,
        Err(e) => Err(e.into()),
    };
    if let Err(e) = saved {
        tracing::warn!("cleanup: could not record the run: {e}");
    }
}

/// What the Settings page shows. The countdown is read, never armed, here.
pub async fn status(deps: &VizierDependencies) -> anyhow::Result<CleanupStatus> {
    let settings = effective_settings(deps).await?;
    let stored = schedule::load_schedule(&deps.storage).await?;
    let schedule = schedule::reconciled(stored, settings, crate::time::now());
    Ok(CleanupStatus {
        source: deps.cleanup_source,
        settings,
        next_runs: schedule.next_runs(),
        running: deps.cleanup_lock.is_held(),
        last_run: last_run(deps).await,
    })
}

/// One scheduler check: arm or move the countdowns, and start a run when one is due or a run
/// before stopped with work left. The run goes on its own task.
pub async fn tick(deps: &VizierDependencies) {
    let now = crate::time::now();
    let settings = match effective_settings(deps).await {
        Ok(settings) => settings,
        Err(e) => {
            tracing::warn!("cleanup: could not read the settings: {e}");
            return;
        }
    };
    let schedule = match schedule::reconcile(&deps.storage, settings, now).await {
        Ok(schedule) => schedule,
        Err(e) => {
            tracing::warn!("cleanup: could not update the schedule: {e}");
            return;
        }
    };
    let backlog = schedule::load_backlog(&deps.storage).await.unwrap_or_default();
    let due = schedule::due(&schedule, now);
    let kinds: Vec<CleanupKind> = CleanupKind::ALL
        .into_iter()
        .filter(|kind| settings.days(*kind).is_some() && (due.contains(kind) || backlog.get(*kind)))
        .collect();
    if kinds.is_empty() {
        return;
    }
    let Some(guard) = deps.cleanup_lock.try_take() else {
        return;
    };
    let only = CleanupSettings {
        conversations: settings.conversations.filter(|_| kinds.contains(&CleanupKind::Conversations)),
        files: settings.files.filter(|_| kinds.contains(&CleanupKind::Files)),
    };
    let deps = deps.clone();
    tokio::spawn(async move {
        let _guard = guard;
        let (run, left) = run_at(&deps, only, CleanupTrigger::Automatic, None, now, RUN_BUDGET).await;
        for kind in &due {
            if kinds.contains(kind)
                && let Err(e) = schedule::advance(&deps.storage, *kind, crate::time::now()).await
            {
                tracing::warn!("cleanup: could not move the {} countdown: {e}", kind.as_str());
            }
        }
        let mut backlog = schedule::load_backlog(&deps.storage).await.unwrap_or_default();
        for kind in &kinds {
            backlog.set(*kind, left.contains(kind));
        }
        if let Err(e) = schedule::save_backlog(&deps.storage, backlog).await {
            tracing::warn!("cleanup: could not record what is left: {e}");
        }
        save_last_run(&deps, &run).await;
    });
}

/// Remove speech a call left behind more than a day ago: whoever asked for it reads and deletes it
/// at once, unless it went away first. Runs whether or not a cleanup is turned on.
pub(crate) async fn purge_speech(deps: &VizierDependencies, now: Timestamp) {
    let cutoff = now - Duration::hours(orphans::GRACE_HOURS);
    let swept = async {
        let prefix = crate::storage::blob::BlobKey::new(crate::live_voice::SPEECH_BLOBS)?;
        for object in deps.blobs.list(&prefix).await? {
            if object.modified.is_some_and(|at| at < cutoff) {
                deps.blobs.delete(&object.key).await?;
            }
        }
        anyhow::Ok(())
    };
    if let Err(e) = swept.await {
        tracing::warn!("could not remove speech left behind: {e}");
    }
}

/// How long what hooks did can be looked up.
const PLUGIN_EVENT_DAYS: i64 = 30;

/// Forget what hooks did long ago. Runs whether or not a cleanup is turned on.
pub(crate) async fn purge_plugin_events(deps: &VizierDependencies, now: Timestamp) {
    use crate::storage::plugin::PluginStorage;
    if let Err(e) = deps.storage.forget_plugin_events(now - Duration::days(PLUGIN_EVENT_DAYS)).await {
        tracing::warn!("could not forget old plugin events: {e}");
    }
}

/// Answer a request for a run now. The countdowns don't move.
pub async fn serve(deps: &VizierDependencies, command: CleanupCommand) -> CleanupReply {
    let settings = match command.settings {
        Some(settings) => settings,
        None => match effective_settings(deps).await {
            Ok(settings) => settings,
            Err(e) => {
                tracing::warn!("cleanup: could not read the settings: {e}");
                CleanupSettings::default()
            }
        },
    };
    if settings.is_off() {
        return CleanupReply::NothingToClean;
    }
    let Some(_guard) = deps.cleanup_lock.try_take() else {
        return CleanupReply::InProgress;
    };
    let (run, _) =
        run_at(deps, settings, command.trigger, command.started_by, crate::time::now(), RUN_BUDGET).await;
    save_last_run(deps, &run).await;
    CleanupReply::Done(Box::new(run))
}

/// Answer `vizier cleanup`: count with the configured periods, or ask the scheduler for a run.
pub async fn answer_command(deps: &VizierDependencies, dry_run: bool) -> crate::schema::CommandResponse {
    use crate::schema::CommandResponse;
    use crate::schema::cleanup::CleanupAnswer;
    let settings = match effective_settings(deps).await {
        Ok(settings) => settings,
        Err(e) => return CommandResponse::Error(format!("could not read the cleanup settings: {e}")),
    };
    let answer = if settings.is_off() {
        CleanupAnswer::NothingToClean
    } else if dry_run {
        CleanupAnswer::Preview(preview(deps, settings).await)
    } else {
        let command = CleanupCommand { trigger: CleanupTrigger::Cli, started_by: None, settings: Some(settings) };
        match deps.transport.send_cleanup_command(command).await {
            Ok(CleanupReply::Done(run)) => CleanupAnswer::Run(*run),
            Ok(CleanupReply::InProgress) => CleanupAnswer::InProgress,
            Ok(CleanupReply::NothingToClean) => CleanupAnswer::NothingToClean,
            Err(crate::transport::CleanupCommandError::NoScheduler) => {
                return CommandResponse::Error("cleanup is not running on any node".into());
            }
            Err(crate::transport::CleanupCommandError::Failed(e)) => {
                return CommandResponse::Error(format!("cleanup failed: {e}"));
            }
        }
    };
    match serde_json::to_string(&answer) {
        Ok(json) => CommandResponse::Ok(json),
        Err(e) => CommandResponse::Error(e.to_string()),
    }
}

/// Run a cleanup with `settings` now. The caller holds the lock.
pub async fn run(
    deps: &VizierDependencies,
    settings: CleanupSettings,
    trigger: CleanupTrigger,
    started_by: Option<String>,
) -> CleanupRun {
    run_at(deps, settings, trigger, started_by, crate::time::now(), RUN_BUDGET).await.0
}

/// Count what a run with `settings` would remove, removing nothing.
pub async fn preview(deps: &VizierDependencies, settings: CleanupSettings) -> CleanupPreview {
    preview_at(deps, settings, crate::time::now()).await
}

pub(crate) async fn preview_at(deps: &VizierDependencies, settings: CleanupSettings, now: Timestamp) -> CleanupPreview {
    // A preview has no time limit to stop at: it only reads.
    let tally = walk(deps, settings, now, true, Instant::now() + StdDuration::from_secs(24 * 3600)).await;
    CleanupPreview {
        settings,
        conversations_to_delete: tally.conversations_deleted,
        messages_to_trim: tally.messages_trimmed,
        channels_to_trim: tally.channels_trimmed,
        conversations_files_to_clear: tally.conversations_files_cleared,
        files_to_remove: tally.files_removed,
        unused_files: tally.unused_files,
        bytes_to_free: tally.bytes,
    }
}

/// A run, and the cleanups it stopped before finishing.
pub(crate) async fn run_at(
    deps: &VizierDependencies,
    settings: CleanupSettings,
    trigger: CleanupTrigger,
    started_by: Option<String>,
    now: Timestamp,
    budget: StdDuration,
) -> (CleanupRun, Vec<CleanupKind>) {
    let started_at = crate::time::now();
    tracing::info!(
        trigger = ?trigger,
        conversations = ?settings.conversations,
        files = ?settings.files,
        "cleanup: starting"
    );
    let tally = walk(deps, settings, now, false, Instant::now() + budget).await;
    let run = CleanupRun {
        trigger,
        started_by,
        started_at,
        finished_at: crate::time::now(),
        settings,
        conversations_deleted: tally.conversations_deleted,
        messages_trimmed: tally.messages_trimmed,
        conversations_files_cleared: tally.conversations_files_cleared,
        files_removed: tally.files_removed,
        bytes_freed: tally.bytes,
        skipped: tally
            .skipped
            .iter()
            .map(|(reason, count)| SkippedCount { reason: *reason, count: *count })
            .collect(),
        errors: tally.errors,
        error_messages: tally.error_messages.into_iter().take(MAX_ERROR_MESSAGES).collect(),
        complete: tally.unfinished.is_empty(),
    };
    tracing::info!(
        conversations_deleted = run.conversations_deleted,
        messages_trimmed = run.messages_trimmed,
        files_removed = run.files_removed,
        bytes_freed = run.bytes_freed,
        skipped = run.skipped_total(),
        errors = run.errors,
        complete = run.complete,
        "cleanup: finished"
    );
    (run, tally.unfinished)
}

/// The counts a run makes, or a preview would.
#[derive(Default)]
struct Tally {
    conversations_deleted: usize,
    messages_trimmed: usize,
    channels_trimmed: usize,
    conversations_files_cleared: usize,
    files_removed: usize,
    unused_files: usize,
    bytes: u64,
    skipped: BTreeMap<SkipReason, usize>,
    errors: usize,
    error_messages: Vec<String>,
    unfinished: Vec<CleanupKind>,
    /// Conversations a preview counted as deleted, so their files aren't counted twice.
    deleted: HashSet<String>,
}

impl Tally {
    fn skip(&mut self, reason: SkipReason) {
        *self.skipped.entry(reason).or_default() += 1;
    }

    fn error(&mut self, session: &crate::schema::VizierSession, what: &str, e: impl std::fmt::Display) {
        tracing::warn!(agent_id = %session.0, channel = %session.1.to_slug(), topic = ?session.2, "cleanup: could not {what}: {e}");
        self.errors += 1;
        if self.error_messages.len() < MAX_ERROR_MESSAGES {
            self.error_messages.push(format!("{} {}: could not {what}: {e}", session.0, session.to_slug()));
        }
    }
}

fn key(session: &crate::schema::VizierSession) -> String {
    format!("{}\u{0}{}", session.0, session.to_slug())
}

fn cutoff(now: Timestamp, days: u16) -> Timestamp {
    now - Duration::days(i64::from(days))
}

async fn walk(
    deps: &VizierDependencies,
    settings: CleanupSettings,
    now: Timestamp,
    dry_run: bool,
    deadline: Instant,
) -> Tally {
    let mut tally = Tally::default();
    let learners = Learners::load(deps).await;
    if let Some(days) = settings.conversations
        && !conversations(deps, &learners, cutoff(now, days), dry_run, deadline, &mut tally).await
    {
        tally.unfinished.push(CleanupKind::Conversations);
    }
    if let Some(days) = settings.files {
        let finished = files(deps, &learners, cutoff(now, days), dry_run, deadline, &mut tally).await
            && {
                let (swept, finished) =
                    orphans::sweep(deps, now, dry_run, deadline, &mut tally.error_messages).await;
                tally.files_removed += swept.files;
                tally.unused_files += swept.files;
                tally.bytes += swept.bytes;
                tally.errors += swept.errors;
                finished
            };
        if !finished {
            tally.unfinished.push(CleanupKind::Files);
        }
    }
    tally
}

/// Delete quiet conversations and trim channels. `false` when it stopped at the deadline.
async fn conversations(
    deps: &VizierDependencies,
    learners: &Learners,
    cutoff: Timestamp,
    dry_run: bool,
    deadline: Instant,
    tally: &mut Tally,
) -> bool {
    let cutoff_ms = cutoff.timestamp_millis();
    let mut pages = Pages::new(cutoff_ms);
    loop {
        let page = match pages.next(deps).await {
            Ok(Some(page)) => page,
            Ok(None) => return true,
            Err(e) => {
                tracing::warn!("cleanup: could not list old conversations: {e}");
                tally.errors += 1;
                tally.error_messages.push(format!("could not list old conversations: {e}"));
                return true;
            }
        };
        for dated in page {
            if Instant::now() >= deadline {
                return false;
            }
            match candidates::treatment(deps, &dated.session).await {
                Treatment::Leave => {}
                Treatment::Whole if dated.last_at < cutoff_ms => {
                    delete_whole(deps, learners, &dated, dry_run, tally).await;
                }
                Treatment::Whole => {}
                Treatment::Stream => trim(deps, learners, &dated, cutoff, dry_run, tally).await,
            }
        }
        tokio::task::yield_now().await;
    }
}

async fn delete_whole(
    deps: &VizierDependencies,
    learners: &Learners,
    dated: &DatedSession,
    dry_run: bool,
    tally: &mut Tally,
) {
    let session = &dated.session;
    if let Some(reason) = candidates::blocked(deps, learners, dated, true).await {
        tally.skip(reason);
        return;
    }
    if dry_run {
        match deps.storage.list_session_files(session).await {
            Ok(files) => {
                tally.files_removed += files.len();
                tally.bytes += files.iter().map(|f| f.size).sum::<u64>();
            }
            Err(e) => tally.error(session, "list its files", e),
        }
        tally.conversations_deleted += 1;
        tally.deleted.insert(key(session));
        return;
    }
    match crate::session_files::delete_conversation_fully(deps, session, REVOKED_BY, None).await {
        Ok(result) => {
            tracing::info!(agent_id = %session.0, channel = %session.1.to_slug(), topic = ?session.2, "cleanup: deleted a conversation");
            tally.conversations_deleted += 1;
            tally.files_removed += result.removed;
            tally.bytes += result.bytes;
            // A task's run whose conversation is gone has nothing left to show.
            if let Err(e) = deps.storage.delete_task_runs_of(session).await {
                tally.error(session, "delete its task run", e);
            }
        }
        Err(ClearError::TurnActive) => tally.skip(SkipReason::TurnActive),
        Err(e) => tally.error(session, "delete it", format!("{e:?}")),
    }
}

async fn trim(
    deps: &VizierDependencies,
    learners: &Learners,
    dated: &DatedSession,
    cutoff: Timestamp,
    dry_run: bool,
    tally: &mut Tally,
) {
    let session = &dated.session;
    let cutoff_ms = cutoff.timestamp_millis();
    // Messages the agent has yet to learn from stay until it has.
    let up_to = match candidates::learned_up_to(deps, learners, session).await {
        Ok(up_to) => up_to,
        Err(reason) => {
            tally.skip(reason);
            return;
        }
    };
    if dry_run {
        match deps.storage.count_history_before(session, cutoff_ms, up_to).await {
            Ok(0) => {}
            Ok(n) => {
                tally.messages_trimmed += n;
                tally.channels_trimmed += 1;
            }
            Err(e) => tally.error(session, "count its old messages", e),
        }
        count_old_files(deps, session, cutoff, tally).await;
        return;
    }
    match deps.storage.trim_history(session, cutoff_ms, up_to).await {
        Ok(trimmed) => {
            if trimmed.messages > 0 {
                tracing::info!(agent_id = %session.0, channel = %session.1.to_slug(), messages = trimmed.messages, "cleanup: trimmed a channel");
                tally.messages_trimmed += trimmed.messages;
                tally.channels_trimmed += 1;
            }
            tally.files_removed += deps.session_files.delete_unused_uploads(&trimmed.reply_audio).await;
        }
        Err(e) => {
            tally.error(session, "trim it", e);
            return;
        }
    }
    clear_old_files(deps, session, cutoff, tally).await;
}

async fn count_old_files(
    deps: &VizierDependencies,
    session: &crate::schema::VizierSession,
    cutoff: Timestamp,
    tally: &mut Tally,
) -> usize {
    match deps.storage.list_session_files(session).await {
        Ok(files) => {
            let old: Vec<_> = files.into_iter().filter(|f| f.added_at < cutoff).collect();
            tally.files_removed += old.len();
            tally.bytes += old.iter().map(|f| f.size).sum::<u64>();
            old.len()
        }
        Err(e) => {
            tally.error(session, "list its files", e);
            0
        }
    }
}

async fn clear_old_files(
    deps: &VizierDependencies,
    session: &crate::schema::VizierSession,
    cutoff: Timestamp,
    tally: &mut Tally,
) -> usize {
    match deps.session_files.clear_before(session, cutoff).await {
        Ok(result) => {
            tally.files_removed += result.removed;
            tally.bytes += result.bytes;
            result.removed
        }
        Err(e) => {
            tally.error(session, "clear its old files", format!("{e:?}"));
            0
        }
    }
}

/// Clear the files of quiet conversations and channels' old files. `false` when it stopped at
/// the deadline.
async fn files(
    deps: &VizierDependencies,
    learners: &Learners,
    cutoff: Timestamp,
    dry_run: bool,
    deadline: Instant,
    tally: &mut Tally,
) -> bool {
    let cutoff_ms = cutoff.timestamp_millis();
    let mut pages = Pages::new(cutoff_ms);
    loop {
        let page = match pages.next(deps).await {
            Ok(Some(page)) => page,
            Ok(None) => return true,
            Err(e) => {
                tracing::warn!("cleanup: could not list old conversations: {e}");
                tally.errors += 1;
                tally.error_messages.push(format!("could not list old conversations: {e}"));
                return true;
            }
        };
        for dated in page {
            if Instant::now() >= deadline {
                return false;
            }
            if tally.deleted.contains(&key(&dated.session)) {
                continue;
            }
            match candidates::treatment(deps, &dated.session).await {
                Treatment::Leave => {}
                Treatment::Whole if dated.last_at < cutoff_ms => {
                    clear_whole(deps, learners, &dated, dry_run, tally).await;
                }
                Treatment::Whole => {}
                Treatment::Stream => {
                    let cleared = if dry_run {
                        count_old_files(deps, &dated.session, cutoff, tally).await
                    } else {
                        clear_old_files(deps, &dated.session, cutoff, tally).await
                    };
                    if cleared > 0 {
                        tally.conversations_files_cleared += 1;
                    }
                }
            }
        }
        tokio::task::yield_now().await;
    }
}

async fn clear_whole(
    deps: &VizierDependencies,
    learners: &Learners,
    dated: &DatedSession,
    dry_run: bool,
    tally: &mut Tally,
) {
    let session = &dated.session;
    let files = match deps.storage.list_session_files(session).await {
        Ok(files) if files.is_empty() => return,
        Ok(files) => files,
        Err(e) => {
            tally.error(session, "list its files", e);
            return;
        }
    };
    // Learning reads the messages, not the files.
    if let Some(reason) = candidates::blocked(deps, learners, dated, false).await {
        tally.skip(reason);
        return;
    }
    if dry_run {
        tally.conversations_files_cleared += 1;
        tally.files_removed += files.len();
        tally.bytes += files.iter().map(|f| f.size).sum::<u64>();
        return;
    }
    match deps.session_files.clear(session).await {
        Ok(result) => {
            tracing::info!(agent_id = %session.0, channel = %session.1.to_slug(), topic = ?session.2, files = result.removed, "cleanup: cleared a conversation's files");
            tally.conversations_files_cleared += 1;
            tally.files_removed += result.removed;
            tally.bytes += result.bytes;
        }
        Err(ClearError::TurnActive) => tally.skip(SkipReason::TurnActive),
        Err(e) => tally.error(session, "clear its files", format!("{e:?}")),
    }
}
