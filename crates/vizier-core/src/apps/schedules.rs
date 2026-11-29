//! An app's schedules (`specs/071-agent-apps` research D9): work on a clock, with nothing open.
//! A `run` schedule calls a function in the driver's host; an `ask` schedule asks the driver in
//! a conversation of the schedule's own. Every run is a row, and a failing schedule tells the
//! owner once per episode.

use std::str::FromStr;

use anyhow::Result;
use croner::Cron;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{access::usable_driver, requirements, schedule_topic};
use crate::{
    dependencies::VizierDependencies,
    schema::{
        AppCall, AppCallOutcome, AppCaller, AppScheduledAsk, VizierChannelId, VizierRequest,
        VizierRequestContent, VizierResponseContent, VizierSession,
    },
    storage::{
        VizierStorage,
        agent::AgentStorage,
        app::{
            AppRecord, AppRunState, AppScheduleKind, AppScheduleRecord, AppScheduleRun, AppStorage,
        },
        user::UserStorage,
    },
    time::Timestamp,
};

/// The longest a reason kept with a run, in characters.
const MAX_REASON_CHARS: usize = 500;
/// How far back an open failure episode is counted.
const EPISODE_RUNS: usize = 50;

/// One run of a schedule, as the owner and the driver see it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ScheduleRun {
    /// Epoch milliseconds.
    pub started_at: i64,
    /// `running`, `ok`, `failed` or `skipped`.
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// A streak of failures not yet followed by a success.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ScheduleEpisode {
    /// When its first failure started, in epoch milliseconds.
    pub since: i64,
    pub failures: usize,
    pub last_reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ScheduleSummary {
    pub name: String,
    /// Five-field cron, in local time.
    pub cron: String,
    /// `run` or `ask`.
    pub kind: String,
    /// The function it calls, or what it asks.
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_due_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episode: Option<ScheduleEpisode>,
    /// Newest first.
    pub runs: Vec<ScheduleRun>,
}

/// The failures at the head of `runs` (newest first): a skipped run neither ends nor adds to
/// a streak.
fn streak(runs: &[AppScheduleRun]) -> Option<ScheduleEpisode> {
    let failed: Vec<&AppScheduleRun> = runs
        .iter()
        .take_while(|run| run.state != AppRunState::Ok)
        .filter(|run| run.state == AppRunState::Failed)
        .collect();
    Some(ScheduleEpisode {
        since: failed.last()?.started_at,
        failures: failed.len(),
        last_reason: failed.first()?.reason.clone().unwrap_or_default(),
    })
}

/// An app's schedules with their next time, their last `runs` runs and any open episode.
pub async fn summaries(
    storage: &VizierStorage,
    app_id: &str,
    runs: usize,
) -> Result<Vec<ScheduleSummary>> {
    let mut out = vec![];
    for schedule in storage.list_app_schedules(app_id).await? {
        let history = storage
            .list_app_runs(app_id, &schedule.name, EPISODE_RUNS.max(runs))
            .await?;
        out.push(ScheduleSummary {
            next_due_at: next_due(&schedule.cron, anchor(&schedule).max(crate::time::now().timestamp_millis() - 60_000))
                .map(|t| t.timestamp_millis()),
            episode: schedule.episode.is_some().then(|| streak(&history)).flatten(),
            runs: history
                .into_iter()
                .take(runs)
                .map(|run| ScheduleRun {
                    started_at: run.started_at,
                    state: run.state.as_str().to_string(),
                    reason: run.reason,
                })
                .collect(),
            kind: schedule.kind.as_str().to_string(),
            name: schedule.name,
            cron: schedule.cron,
            target: schedule.target,
        });
    }
    Ok(out)
}

/// When the schedule is next due after `since_ms`, in local time.
pub fn next_due(cron: &str, since_ms: i64) -> Option<Timestamp> {
    let cron = Cron::from_str(cron).ok()?;
    let since = chrono::DateTime::from_timestamp_millis(since_ms)?.with_timezone(&chrono::Local);
    cron.find_next_occurrence(&since, false).ok()
}

/// The moment the schedule waits from: its last run, or when it was made.
fn anchor(schedule: &AppScheduleRecord) -> i64 {
    schedule.last_run_at.unwrap_or(schedule.created_at)
}

fn is_due(schedule: &AppScheduleRecord, now: Timestamp) -> bool {
    next_due(&schedule.cron, anchor(schedule)).is_some_and(|due| due <= now)
}

/// How a run ended.
enum Ended {
    Ok,
    Failed(String),
    /// It was not tried: no driver, or the driver lacks something it needs.
    Skipped(String),
}

/// Start every schedule that came due, each as its own task. Called once a minute; one that was
/// due while vizier was off runs once.
pub async fn tick(deps: &VizierDependencies, now: Timestamp) {
    if deps.apps.is_none() {
        return;
    }
    let schedules = match deps.storage.list_all_app_schedules().await {
        Ok(schedules) => schedules,
        Err(e) => {
            tracing::warn!("could not read the apps' schedules: {e}");
            return;
        }
    };
    for schedule in schedules.into_iter().filter(|s| is_due(s, now)) {
        match open(deps, &schedule, now).await {
            Ok(Some((app, run))) => {
                let deps = deps.clone();
                tokio::spawn(async move {
                    let ended = perform(&deps, &app, &schedule, run.driver_agent_id.as_deref()).await;
                    close(&deps, &app, &schedule.name, &run, ended).await;
                });
            }
            Ok(None) => {}
            Err(e) => tracing::warn!(
                app_id = %schedule.app_id,
                schedule = %schedule.name,
                "could not start a scheduled run: {e}"
            ),
        }
    }
}

/// Record the run as started; `None` while the one before is still going.
async fn open(
    deps: &VizierDependencies,
    schedule: &AppScheduleRecord,
    now: Timestamp,
) -> Result<Option<(AppRecord, AppScheduleRun)>> {
    let Some(app) = deps.storage.get_app(&schedule.app_id).await? else {
        return Ok(None);
    };
    let at = now.timestamp_millis();
    // Marked first, so the next tick does not fire it again whatever happens to this run.
    deps.storage
        .set_app_schedule_state(&app.id, &schedule.name, schedule.episode.as_deref(), at)
        .await?;
    let run = AppScheduleRun {
        id: uuid::Uuid::new_v4().to_string(),
        app_id: app.id.clone(),
        schedule: schedule.name.clone(),
        driver_agent_id: usable_driver(&deps.storage, &app).await,
        started_at: at,
        finished_at: None,
        state: AppRunState::Running,
        reason: None,
    };
    Ok(deps
        .storage
        .start_app_run(&run)
        .await?
        .then_some((app, run)))
}

async fn perform(
    deps: &VizierDependencies,
    app: &AppRecord,
    schedule: &AppScheduleRecord,
    driver: Option<&str>,
) -> Ended {
    let Some(driver) = driver else {
        return Ended::Skipped("no_driver".into());
    };
    let Some(apps) = &deps.apps else {
        return Ended::Skipped("apps are off".into());
    };
    let manifest = match apps.manifest(app, app.current_version).await {
        Ok(Some(manifest)) => manifest,
        Ok(None) => return Ended::Failed("the running version is missing".into()),
        Err(e) => return Ended::Failed(format!("the app could not be read: {e}")),
    };
    let report = requirements::reports(deps, &manifest, &[driver.to_string()])
        .await
        .pop()
        .unwrap_or_default();
    match schedule.kind {
        AppScheduleKind::Run => {
            if let Some(reason) = report.unavailable(&schedule.target) {
                return Ended::Skipped(format!("missing: {reason}"));
            }
            let timeout = match deps.storage.get_agent(driver).await {
                Ok(Some(config)) => *config.tools.timeout,
                _ => return Ended::Failed("the driver could not be read".into()),
            };
            let call = AppCall {
                app_id: app.id.clone(),
                version: app.current_version,
                function: schedule.target.clone(),
                input: serde_json::json!({}),
                caller: AppCaller::Schedule {
                    name: schedule.name.clone(),
                },
                deadline_ms: timeout.as_millis() as u64,
            };
            match deps.agents.app_function(driver, call).await {
                Ok(AppCallOutcome::Ok { .. }) => Ended::Ok,
                Ok(AppCallOutcome::Refused { reason, .. }) => Ended::Failed(reason),
                Ok(AppCallOutcome::Failed { report }) => Ended::Failed(
                    report["error"]["message"]
                        .as_str()
                        .unwrap_or("the function failed")
                        .to_string(),
                ),
                Err(e) => Ended::Failed(e.to_string()),
            }
        }
        AppScheduleKind::Ask => {
            if !report.ready {
                let lacking: Vec<&str> = report.gaps.iter().map(|g| g.reason.as_str()).collect();
                return Ended::Skipped(format!("missing: {}", lacking.join("; ")));
            }
            ask(deps, app, schedule, driver).await
        }
    }
}

/// Ask the driver in the schedule's conversation, and wait for the turn to end.
async fn ask(
    deps: &VizierDependencies,
    app: &AppRecord,
    schedule: &AppScheduleRecord,
    driver: &str,
) -> Ended {
    let owner = match deps.storage.get_user_by_id(&app.owner_user_id).await {
        Ok(Some(user)) => user.username,
        _ => return Ended::Failed("the app's owner is gone".into()),
    };
    let topic = schedule
        .topic
        .clone()
        .unwrap_or_else(|| schedule_topic(&schedule.name));
    let session = VizierSession(
        driver.to_string(),
        VizierChannelId::App(owner, app.id.clone()),
        Some(topic),
    );
    let request = VizierRequest {
        timestamp: crate::time::now(),
        user: "scheduler".into(),
        content: VizierRequestContent::AppScheduled(AppScheduledAsk {
            schedule: schedule.name.clone(),
            instruction: schedule.target.clone(),
        }),
        metadata: serde_json::json!({}),
        ..Default::default()
    };
    let mut turn = match deps.agents.request(driver, &session, request).await {
        Ok(turn) => turn,
        Err(e) => return Ended::Failed(e.to_string()),
    };
    let mut answered = false;
    while let Some(frame) = turn.recv().await {
        match &frame.content {
            VizierResponseContent::Message { .. } => answered = true,
            VizierResponseContent::Error { message, .. } => {
                return Ended::Failed(message.clone());
            }
            _ => {}
        }
        if frame.ends_turn() {
            break;
        }
    }
    if answered {
        Ended::Ok
    } else {
        Ended::Failed("the driver gave no answer".into())
    }
}

/// Record how the run ended. A first failure opens an episode and tells the owner; the next
/// success closes it.
async fn close(
    deps: &VizierDependencies,
    app: &AppRecord,
    schedule: &str,
    run: &AppScheduleRun,
    ended: Ended,
) {
    let (state, reason) = match &ended {
        Ended::Ok => (AppRunState::Ok, None),
        Ended::Failed(reason) => (AppRunState::Failed, Some(reason)),
        Ended::Skipped(reason) => (AppRunState::Skipped, Some(reason)),
    };
    let reason: Option<String> = reason.map(|r| r.chars().take(MAX_REASON_CHARS).collect());
    let at = crate::time::now();
    if let Err(e) = deps
        .storage
        .finish_app_run(&run.id, state, reason.as_deref(), at.timestamp_millis())
        .await
    {
        tracing::error!(app_id = %app.id, schedule, "could not record the end of a scheduled run: {e}");
        return;
    }
    // The episode as it is now: another run may have moved it.
    let held = match deps.storage.list_app_schedules(&app.id).await {
        Ok(schedules) => schedules.into_iter().find(|s| s.name == schedule),
        Err(e) => {
            tracing::warn!(app_id = %app.id, schedule, "could not read the schedule: {e}");
            return;
        }
    };
    // The schedule may be gone with a newer version.
    let Some(held) = held else { return };
    let episode = match (&ended, held.episode) {
        (Ended::Failed(_), None) => {
            let episode = uuid::Uuid::new_v4().to_string();
            if let Some(driver) = &run.driver_agent_id {
                deps.notifications
                    .app_schedule_failed(
                        app,
                        schedule,
                        &episode,
                        driver,
                        reason.as_deref().unwrap_or("it failed"),
                        at,
                    )
                    .await;
            }
            Some(episode)
        }
        (Ended::Ok, Some(_)) => None,
        (_, held) => held,
    };
    if let Err(e) = deps
        .storage
        .set_app_schedule_state(&app.id, schedule, episode.as_deref(), run.started_at)
        .await
    {
        tracing::warn!(app_id = %app.id, schedule, "could not record the schedule's state: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(hour: u32, minute: u32) -> Timestamp {
        chrono::Local.with_ymd_and_hms(2026, 11, 29, hour, minute, 0).unwrap()
    }

    fn schedule(cron: &str, created: Timestamp, last: Option<Timestamp>) -> AppScheduleRecord {
        AppScheduleRecord {
            app_id: "ap_x".into(),
            name: "morning".into(),
            cron: cron.into(),
            kind: AppScheduleKind::Run,
            target: "sync".into(),
            topic: None,
            episode: None,
            last_run_at: last.map(|t| t.timestamp_millis()),
            created_at: created.timestamp_millis(),
        }
    }

    #[test]
    fn a_streak_is_the_failures_since_the_last_success() {
        let run = |started_at: i64, state: AppRunState| AppScheduleRun {
            id: started_at.to_string(),
            app_id: "ap_x".into(),
            schedule: "s".into(),
            driver_agent_id: None,
            started_at,
            finished_at: Some(started_at),
            state,
            reason: Some(format!("r{started_at}")),
        };
        use AppRunState::{Failed, Ok as Fine, Skipped};
        let runs = [run(5, Skipped), run(4, Failed), run(3, Skipped), run(2, Failed), run(1, Fine)];
        let episode = streak(&runs).unwrap();
        assert_eq!((episode.since, episode.failures, episode.last_reason.as_str()), (2, 2, "r4"));
        assert_eq!(streak(&[run(2, Fine), run(1, Failed)]), None);
    }

    #[test]
    fn a_schedule_is_due_after_the_next_time_since_it_last_ran() {
        let daily = schedule("0 8 * * *", at(7, 0), None);
        assert!(!is_due(&daily, at(7, 59)));
        assert!(is_due(&daily, at(8, 0)));
        // Run at 8, not due again that day; made after 8, due the next day.
        assert!(!is_due(&schedule("0 8 * * *", at(7, 0), Some(at(8, 0))), at(23, 0)));
        assert!(!is_due(&schedule("0 8 * * *", at(9, 0), None), at(23, 0)));
        // Missed while off: due once, however many times passed.
        assert!(is_due(&schedule("* * * * *", at(1, 0), Some(at(1, 0))), at(12, 0)));
        assert!(!is_due(&schedule("not a cron", at(1, 0), None), at(12, 0)));
    }
}
