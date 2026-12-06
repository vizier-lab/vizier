//! Agent apps: the app rows, their versions and
//! schedules. The page HTML and app files are in the blob store, and each app's own
//! data is a separate SQLite file (`crate::apps::database`); neither is reached from here.
//!
//! Apps run only on the desktop, whose backend is always SQLite, so there is no PostgreSQL
//! migration for these tables.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::storage::VizierStorage;

/// An app, without its versions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppRecord {
    pub id: String,
    pub owner_user_id: String,
    pub name: String,
    /// An `IconName` of the WebUI's icon set; `None` shows a monogram.
    pub icon: Option<String>,
    pub description: String,
    /// The version the app runs; 0 while it is a draft.
    pub current_version: u32,
    /// The newest version saved; rolling back leaves it.
    pub latest_version: u32,
    /// The agent driving the app, or `None` when it has no driver.
    pub driver_agent_id: Option<String>,
    /// The conversation the app reopens on.
    pub last_topic: String,
    /// The count on the app's rail tile.
    pub badge: Option<i64>,
    /// Whether the driver may change the app's definition.
    pub locked: bool,
    pub locked_at: Option<i64>,
    /// Cached sizes, for limits and the owner's view.
    pub db_bytes: u64,
    pub files_bytes: u64,
    /// Epoch milliseconds.
    pub created_at: i64,
    pub updated_at: i64,
}

impl AppRecord {
    /// An app with no saved version yet.
    pub fn is_draft(&self) -> bool {
        self.current_version == 0
    }
}

/// One saved version of an app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppVersionRecord {
    pub app_id: String,
    pub version: u32,
    /// Hex sha256 of the page HTML, which names its blob.
    pub page_sha256: String,
    pub page_size: u64,
    /// The manifest as JSON.
    pub manifest: String,
    pub base_version: Option<u32>,
    /// `driver:{agent_id}` or `page:{page_id}`.
    pub origin: String,
    /// The verification outcome, as spec 063 records it.
    pub verification: Value,
    /// The conversation step that made it.
    pub history_uid: Option<String>,
    pub created_at: i64,
}

/// What a new version carries; the store assigns its number.
#[derive(Debug, Clone, PartialEq)]
pub struct NewAppVersion {
    pub page_sha256: String,
    pub page_size: u64,
    pub manifest: String,
    pub base_version: Option<u32>,
    pub origin: String,
    /// The version saves the driver's staged change, which goes with it. Any other version
    /// leaves the staged change, so its save is later refused as stale.
    pub from_staged: bool,
}

/// An app's one change the driver has staged and not saved yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StagedRecord {
    pub app_id: String,
    /// The latest version when staging began; 0 for a draft.
    pub base_version: u32,
    /// The staged page's blob; `None` only for a draft with no page staged.
    pub page_sha256: Option<String>,
    /// The manifest as it would be saved, as JSON.
    pub manifest: String,
    /// The name, icon and description staged, as JSON.
    pub details: String,
    pub updated_at: i64,
}

/// The app's own details a change may set; `None` leaves one as it is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AppDetails {
    pub name: Option<String>,
    pub icon: Option<String>,
    pub description: Option<String>,
}

/// What saving a version did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppVersionOutcome {
    Added(u32),
    /// The app is running another version than the one the change was based on.
    Stale { current: u32, latest: u32 },
    /// The owner locked the app, and this save does not ignore the lock.
    Locked,
    NotFound,
}

/// What locking or unlocking did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppLockOutcome {
    Done,
    /// A draft cannot be locked.
    Draft,
    NotFound,
}

/// What a schedule does when it is due.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppScheduleKind {
    /// Call a function of the app.
    Run,
    /// Ask the driver, in the schedule's own conversation.
    Ask,
}

impl AppScheduleKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Ask => "ask",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "run" => Some(Self::Run),
            "ask" => Some(Self::Ask),
            _ => None,
        }
    }
}

/// A schedule of the app's current version.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppScheduleRecord {
    pub app_id: String,
    pub name: String,
    pub cron: String,
    pub kind: AppScheduleKind,
    /// The function (`run`) or the instruction (`ask`).
    pub target: String,
    /// The conversation an `ask` schedule posts into.
    pub topic: Option<String>,
    /// The open failure episode, if its last runs failed.
    pub episode: Option<String>,
    pub last_run_at: Option<i64>,
    pub created_at: i64,
}

/// The state of one schedule run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppRunState {
    Running,
    Ok,
    Failed,
    Skipped,
}

impl AppRunState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Ok => "ok",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "running" => Some(Self::Running),
            "ok" => Some(Self::Ok),
            "failed" => Some(Self::Failed),
            "skipped" => Some(Self::Skipped),
            _ => None,
        }
    }
}

/// One run of a schedule.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppScheduleRun {
    pub id: String,
    pub app_id: String,
    pub schedule: String,
    pub driver_agent_id: Option<String>,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub state: AppRunState,
    pub reason: Option<String>,
}

/// What outlives a removed app, for the conversations that stay with their agents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovedApp {
    pub owner_user_id: String,
    pub name: String,
}

/// What an app is called where only its id is at hand: its name, a removed one marked so.
pub async fn app_label(storage: &crate::storage::VizierStorage, app_id: &str) -> String {
    match storage.get_app(app_id).await {
        Ok(Some(app)) => app.name,
        _ => match storage.removed_app(app_id).await {
            Ok(Some(app)) => format!("{} (removed)", app.name),
            _ => "Removed app".into(),
        },
    }
}

#[async_trait::async_trait]
pub trait AppStorage {
    async fn create_app(&self, app: &AppRecord) -> Result<()>;
    async fn get_app(&self, app_id: &str) -> Result<Option<AppRecord>>;
    /// A person's apps, oldest first.
    async fn list_apps_for_owner(&self, owner_user_id: &str) -> Result<Vec<AppRecord>>;
    /// Every app an agent drives.
    async fn list_apps_for_driver(&self, agent_id: &str) -> Result<Vec<AppRecord>>;
    /// The agents `username` has chatted with on the WebUI or in an app, most recent first.
    async fn agents_by_last_chat(&self, username: &str) -> Result<Vec<String>>;
    /// Delete the app and everything recorded about it; `false` when there was none. Its name
    /// is kept for the conversations that outlive it, and notification links into those lead to
    /// them in their agent's chat.
    async fn delete_app(&self, app_id: &str) -> Result<bool>;
    /// What is kept of a removed app.
    async fn removed_app(&self, app_id: &str) -> Result<Option<RemovedApp>>;
    /// The `(id, name)` of the deleted agent that drove the app, until it gets another.
    async fn lost_app_driver(&self, app_id: &str) -> Result<Option<(String, String)>>;

    /// Change the owner-visible details; `false` when there is no such app.
    async fn update_app_details(&self, app_id: &str, details: &AppDetails) -> Result<bool>;
    async fn set_app_lock(&self, app_id: &str, locked: bool) -> Result<AppLockOutcome>;
    /// Set or clear the driver; `false` when there is no such app.
    async fn set_app_driver(&self, app_id: &str, driver: Option<&str>) -> Result<bool>;
    /// Give the app another driver, in one transaction: `topic` becomes the conversation it
    /// opens on, and notification links follow the conversations: the old driver's into its
    /// agent's chat, the new driver's earlier ones back beside the app.
    async fn switch_app_driver(&self, app_id: &str, driver: Option<&str>, topic: &str) -> Result<bool>;
    async fn set_app_last_topic(&self, app_id: &str, topic: &str) -> Result<()>;
    async fn set_app_badge(&self, app_id: &str, badge: Option<i64>) -> Result<bool>;
    async fn set_app_sizes(&self, app_id: &str, db_bytes: u64, files_bytes: u64) -> Result<()>;

    /// Save the version after the latest one and make it current, only while the latest is still
    /// `expected_latest`, dropping the staged change when the version saves it. With `refuse_if_locked`, a locked app is refused: the check is in the
    /// save's own transaction, so a lock taken during a turn holds.
    async fn add_app_version(
        &self,
        app_id: &str,
        expected_latest: u32,
        version: &NewAppVersion,
        details: &AppDetails,
        refuse_if_locked: bool,
    ) -> Result<AppVersionOutcome>;
    async fn get_app_version(&self, app_id: &str, version: u32) -> Result<Option<AppVersionRecord>>;
    async fn get_staged(&self, app_id: &str) -> Result<Option<StagedRecord>>;
    /// Replace the app's staged change.
    async fn put_staged(&self, record: &StagedRecord) -> Result<()>;
    /// Drop the app's staged change; whether there was one.
    async fn clear_staged(&self, app_id: &str) -> Result<bool>;
    /// Versions newest first, below `before` when given.
    async fn list_app_versions(
        &self,
        app_id: &str,
        before: Option<u32>,
        limit: usize,
    ) -> Result<Vec<AppVersionRecord>>;
    /// Run another saved version; `false` when the app or version is missing.
    async fn set_app_current_version(&self, app_id: &str, version: u32) -> Result<bool>;
    async fn set_app_verification(&self, app_id: &str, version: u32, verification: &Value) -> Result<()>;
    async fn set_app_history_uid(&self, app_id: &str, version: u32, uid: &str) -> Result<()>;

    /// Replace the app's schedules with `schedules`, keeping the run state of those that stay.
    async fn replace_app_schedules(&self, app_id: &str, schedules: &[AppScheduleRecord]) -> Result<()>;
    async fn list_app_schedules(&self, app_id: &str) -> Result<Vec<AppScheduleRecord>>;
    async fn list_all_app_schedules(&self) -> Result<Vec<AppScheduleRecord>>;
    async fn set_app_schedule_state(
        &self,
        app_id: &str,
        name: &str,
        episode: Option<&str>,
        last_run_at: i64,
    ) -> Result<()>;
    /// Open a run, unless one of this schedule is still running (the overlap lock).
    async fn start_app_run(&self, run: &AppScheduleRun) -> Result<bool>;
    async fn finish_app_run(
        &self,
        run_id: &str,
        state: AppRunState,
        reason: Option<&str>,
        finished_at: i64,
    ) -> Result<()>;
    /// A schedule's runs, newest first.
    async fn list_app_runs(&self, app_id: &str, schedule: &str, limit: usize) -> Result<Vec<AppScheduleRun>>;
    /// Fail every run left `running` by a process that stopped.
    async fn interrupt_app_runs(&self, at: i64) -> Result<usize>;
}

#[async_trait::async_trait]
impl AppStorage for VizierStorage {
    async fn create_app(&self, app: &AppRecord) -> Result<()> {
        self.0.create_app(app).await
    }

    async fn get_app(&self, app_id: &str) -> Result<Option<AppRecord>> {
        self.0.get_app(app_id).await
    }

    async fn list_apps_for_owner(&self, owner_user_id: &str) -> Result<Vec<AppRecord>> {
        self.0.list_apps_for_owner(owner_user_id).await
    }

    async fn list_apps_for_driver(&self, agent_id: &str) -> Result<Vec<AppRecord>> {
        self.0.list_apps_for_driver(agent_id).await
    }

    async fn agents_by_last_chat(&self, username: &str) -> Result<Vec<String>> {
        self.0.agents_by_last_chat(username).await
    }

    async fn delete_app(&self, app_id: &str) -> Result<bool> {
        self.0.delete_app(app_id).await
    }

    async fn removed_app(&self, app_id: &str) -> Result<Option<RemovedApp>> {
        self.0.removed_app(app_id).await
    }

    async fn lost_app_driver(&self, app_id: &str) -> Result<Option<(String, String)>> {
        self.0.lost_app_driver(app_id).await
    }

    async fn update_app_details(&self, app_id: &str, details: &AppDetails) -> Result<bool> {
        self.0.update_app_details(app_id, details).await
    }

    async fn set_app_lock(&self, app_id: &str, locked: bool) -> Result<AppLockOutcome> {
        self.0.set_app_lock(app_id, locked).await
    }

    async fn set_app_driver(&self, app_id: &str, driver: Option<&str>) -> Result<bool> {
        self.0.set_app_driver(app_id, driver).await
    }

    async fn switch_app_driver(&self, app_id: &str, driver: Option<&str>, topic: &str) -> Result<bool> {
        self.0.switch_app_driver(app_id, driver, topic).await
    }

    async fn set_app_last_topic(&self, app_id: &str, topic: &str) -> Result<()> {
        self.0.set_app_last_topic(app_id, topic).await
    }

    async fn set_app_badge(&self, app_id: &str, badge: Option<i64>) -> Result<bool> {
        self.0.set_app_badge(app_id, badge).await
    }

    async fn set_app_sizes(&self, app_id: &str, db_bytes: u64, files_bytes: u64) -> Result<()> {
        self.0.set_app_sizes(app_id, db_bytes, files_bytes).await
    }

    async fn add_app_version(
        &self,
        app_id: &str,
        expected_latest: u32,
        version: &NewAppVersion,
        details: &AppDetails,
        refuse_if_locked: bool,
    ) -> Result<AppVersionOutcome> {
        self.0
            .add_app_version(app_id, expected_latest, version, details, refuse_if_locked)
            .await
    }

    async fn get_app_version(&self, app_id: &str, version: u32) -> Result<Option<AppVersionRecord>> {
        self.0.get_app_version(app_id, version).await
    }

    async fn get_staged(&self, app_id: &str) -> Result<Option<StagedRecord>> {
        self.0.get_staged(app_id).await
    }

    async fn put_staged(&self, record: &StagedRecord) -> Result<()> {
        self.0.put_staged(record).await
    }

    async fn clear_staged(&self, app_id: &str) -> Result<bool> {
        self.0.clear_staged(app_id).await
    }

    async fn list_app_versions(
        &self,
        app_id: &str,
        before: Option<u32>,
        limit: usize,
    ) -> Result<Vec<AppVersionRecord>> {
        self.0.list_app_versions(app_id, before, limit).await
    }

    async fn set_app_current_version(&self, app_id: &str, version: u32) -> Result<bool> {
        self.0.set_app_current_version(app_id, version).await
    }

    async fn set_app_verification(&self, app_id: &str, version: u32, verification: &Value) -> Result<()> {
        self.0.set_app_verification(app_id, version, verification).await
    }

    async fn set_app_history_uid(&self, app_id: &str, version: u32, uid: &str) -> Result<()> {
        self.0.set_app_history_uid(app_id, version, uid).await
    }

    async fn replace_app_schedules(&self, app_id: &str, schedules: &[AppScheduleRecord]) -> Result<()> {
        self.0.replace_app_schedules(app_id, schedules).await
    }

    async fn list_app_schedules(&self, app_id: &str) -> Result<Vec<AppScheduleRecord>> {
        self.0.list_app_schedules(app_id).await
    }

    async fn list_all_app_schedules(&self) -> Result<Vec<AppScheduleRecord>> {
        self.0.list_all_app_schedules().await
    }

    async fn set_app_schedule_state(
        &self,
        app_id: &str,
        name: &str,
        episode: Option<&str>,
        last_run_at: i64,
    ) -> Result<()> {
        self.0.set_app_schedule_state(app_id, name, episode, last_run_at).await
    }

    async fn start_app_run(&self, run: &AppScheduleRun) -> Result<bool> {
        self.0.start_app_run(run).await
    }

    async fn finish_app_run(
        &self,
        run_id: &str,
        state: AppRunState,
        reason: Option<&str>,
        finished_at: i64,
    ) -> Result<()> {
        self.0.finish_app_run(run_id, state, reason, finished_at).await
    }

    async fn list_app_runs(&self, app_id: &str, schedule: &str, limit: usize) -> Result<Vec<AppScheduleRun>> {
        self.0.list_app_runs(app_id, schedule, limit).await
    }

    async fn interrupt_app_runs(&self, at: i64) -> Result<usize> {
        self.0.interrupt_app_runs(at).await
    }
}
