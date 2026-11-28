//! The app service (`specs/071-agent-apps`): the one write path for apps. Rows go through
//! [`AppStorage`], page HTML to the blob store (`apps/{id}/pages/{sha256}.html`), and data to the
//! app's own database. Authorization is the caller's: `service::apps` checks the person owns the
//! app, and the app tools check the turn is the driver's.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use anyhow::{Context, Result, anyhow};
use bytes::Bytes;
use rand::RngExt;
use sha2::{Digest, Sha256};

use super::{
    database::{
        AppDatabase, MigrationError, PageState, QueryError, QueryMode, QueryOutcome, StateSaved,
        folder,
    },
    events::AppEvent,
    limits::{DRAFT_MAX_AGE, QueryLimits},
    manifest::{Manifest, Migration},
    turn::TableInfo,
};
use crate::{
    schema::{APP_ID_PREFIX, TOPIC_ID_LEN, VizierSession},
    storage::{
        VizierStorage,
        app::{
            AppDetails, AppLockOutcome, AppRecord, AppScheduleKind, AppScheduleRecord, AppStorage,
            AppVersionOutcome, NewAppVersion,
        },
        blob::{BlobKey, BlobStore},
    },
    transport::{InboxEvent, VizierTransport},
    ui_pages::{limits::MAX_VERSION_BYTES, ticket::TicketKey},
};

/// The blob folder of every app.
const ROOT: &str = "apps";

/// A new app id: `ap_` and 22 base62 characters.
pub fn new_app_id() -> String {
    const ALPHABET: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let mut rng = rand::rng();
    let tail: String = (0..22)
        .map(|_| ALPHABET[rng.random_range(0..ALPHABET.len())] as char)
        .collect();
    format!("{APP_ID_PREFIX}{tail}")
}

/// A new conversation id of an app.
pub fn new_topic_id() -> String {
    nanoid::nanoid!(TOPIC_ID_LEN)
}

/// The conversation an `ask` schedule posts into.
pub fn schedule_topic(schedule: &str) -> String {
    format!("sched-{schedule}")
}

fn digest(html: &str) -> String {
    Sha256::digest(html.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn app_prefix(app_id: &str) -> Result<BlobKey> {
    BlobKey::new(ROOT)?.join(app_id)
}

fn page_key(app_id: &str, sha256: &str) -> Result<BlobKey> {
    app_prefix(app_id)?.join("pages")?.join(&format!("{sha256}.html"))
}

/// One change to save as a new version.
#[derive(Debug, Clone)]
pub struct Change {
    /// The version the app runs when the change was made from it; 0 for a draft.
    pub expected_current: u32,
    pub page: String,
    /// Validated, with the app's name, icon and description.
    pub manifest: Manifest,
    /// What the app's own row takes from this change.
    pub details: AppDetails,
    /// `driver:{agent_id}` or `page:{page_id}`.
    pub origin: String,
    /// Refuse when the app is locked: true for the driver, false for the owner.
    pub refuse_if_locked: bool,
}

/// What saving a version did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saved {
    Added { version: u32, migrations: Vec<u32> },
    Stale { current: u32, latest: u32 },
    Locked,
    NotFound,
    /// A migration failed or changed an applied one; nothing was saved.
    MigrationFailed(String),
    TooLarge { size: usize, limit: usize },
}

/// What discarding a draft did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Discard {
    Removed,
    /// It is no longer a draft, or one of its conversations holds a message.
    InUse,
    NotFound,
}

/// A browser tab watching one app conversation, until dropped.
pub struct ViewGuard {
    views: Arc<Mutex<HashMap<String, usize>>>,
    session: String,
}

impl Drop for ViewGuard {
    fn drop(&mut self) {
        let mut views = self.views.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(count) = views.get_mut(&self.session) {
            *count -= 1;
            if *count == 0 {
                views.remove(&self.session);
            }
        }
    }
}

#[derive(Clone)]
pub struct Apps {
    storage: Arc<VizierStorage>,
    blobs: Arc<dyn BlobStore>,
    transport: VizierTransport,
    workspace: PathBuf,
    tickets: TicketKey,
    /// The app conversations open in a tab of this process, by session slug.
    views: Arc<Mutex<HashMap<String, usize>>>,
}

impl Apps {
    pub fn new(
        storage: Arc<VizierStorage>,
        blobs: Arc<dyn BlobStore>,
        transport: VizierTransport,
        workspace: PathBuf,
    ) -> Self {
        Self {
            storage,
            blobs,
            transport,
            workspace,
            tickets: TicketKey::generate(),
            views: Arc::default(),
        }
    }

    pub fn storage(&self) -> &Arc<VizierStorage> {
        &self.storage
    }

    pub fn transport(&self) -> &VizierTransport {
        &self.transport
    }

    pub fn publish(&self, event: AppEvent) {
        self.transport.publish_app_event(event);
    }

    /// Make a draft app for `owner_user_id` with its first conversation.
    pub async fn create_draft(&self, owner_user_id: &str, driver: Option<&str>) -> Result<AppRecord> {
        let now = crate::time::now().timestamp_millis();
        let app = AppRecord {
            id: new_app_id(),
            owner_user_id: owner_user_id.to_string(),
            name: super::manifest::DRAFT_NAME.to_string(),
            icon: None,
            description: String::new(),
            current_version: 0,
            latest_version: 0,
            driver_agent_id: driver.map(str::to_string),
            last_topic: new_topic_id(),
            badge: None,
            locked: false,
            locked_at: None,
            db_bytes: 0,
            files_bytes: 0,
            created_at: now,
            updated_at: now,
        };
        self.storage.create_app(&app).await?;
        Ok(app)
    }

    pub async fn get(&self, app_id: &str) -> Result<Option<AppRecord>> {
        self.storage.get_app(app_id).await
    }

    /// The manifest of `version`; the draft's for 0.
    pub async fn manifest(&self, app: &AppRecord, version: u32) -> Result<Option<Manifest>> {
        if version == 0 {
            let mut draft = Manifest::draft();
            draft.name = app.name.clone();
            return Ok(Some(draft));
        }
        let Some(record) = self.storage.get_app_version(&app.id, version).await? else {
            return Ok(None);
        };
        let manifest = serde_json::from_str(&record.manifest)
            .with_context(|| format!("app {} v{version} has an unreadable manifest", app.id))?;
        Ok(Some(manifest))
    }

    /// The migrations the app database has run: the latest version's.
    pub async fn applied_migrations(&self, app: &AppRecord) -> Result<Vec<Migration>> {
        Ok(self
            .manifest(app, app.latest_version)
            .await?
            .map(|manifest| manifest.migrations)
            .unwrap_or_default())
    }

    /// The page of `version`, or `None` when the version (or its file) is gone.
    pub async fn page(&self, app_id: &str, version: u32) -> Result<Option<String>> {
        let Some(record) = self.storage.get_app_version(app_id, version).await? else {
            return Ok(None);
        };
        match self.blobs.get(&page_key(app_id, &record.page_sha256)?).await? {
            Some(bytes) => Ok(Some(
                String::from_utf8(bytes.to_vec())
                    .map_err(|_| anyhow!("app {app_id} v{version} is not UTF-8"))?,
            )),
            None => Ok(None),
        }
    }

    pub fn database(&self, app_id: &str) -> Result<AppDatabase> {
        AppDatabase::of(&self.workspace, app_id)
    }

    /// Run one statement on the app database; a write that changed rows is told to every view.
    pub async fn query(
        &self,
        app_id: &str,
        sql: String,
        params: Vec<serde_json::Value>,
        mode: QueryMode,
        limits: QueryLimits,
    ) -> Result<std::result::Result<QueryOutcome, QueryError>> {
        let database = self.database(app_id)?;
        let outcome = tokio::task::spawn_blocking(move || {
            let outcome = database.query(&sql, &params, mode, limits);
            (outcome, database.size())
        })
        .await?;
        let (outcome, size) = outcome;
        if let Ok(done) = &outcome
            && done.changes.is_some_and(|changes| changes > 0)
        {
            self.record_database_size(app_id, size).await;
            self.publish(AppEvent::DataChanged {
                app_id: app_id.to_string(),
                tables: done.changed_tables.clone(),
            });
        }
        Ok(outcome)
    }

    async fn record_database_size(&self, app_id: &str, size: u64) {
        let files = match self.storage.get_app(app_id).await {
            Ok(Some(app)) => app.files_bytes,
            _ => return,
        };
        if let Err(e) = self.storage.set_app_sizes(app_id, size, files).await {
            tracing::debug!(app_id, "could not record the app's size: {e}");
        }
    }

    /// The page state the app's frames start with.
    pub async fn state(&self, app_id: &str) -> Result<PageState> {
        let database = self.database(app_id)?;
        tokio::task::spawn_blocking(move || database.state()).await?
    }

    pub async fn save_state(
        &self,
        app_id: &str,
        value: serde_json::Value,
        expected_seq: Option<u64>,
    ) -> Result<StateSaved> {
        let database = self.database(app_id)?;
        tokio::task::spawn_blocking(move || database.save_state(&value, expected_seq)).await?
    }

    pub async fn tables(&self, app_id: &str) -> Result<Vec<TableInfo>> {
        let database = self.database(app_id)?;
        tokio::task::spawn_blocking(move || database.tables()).await?
    }

    /// Save `change` as the next version and run it. The new migrations are applied in an open
    /// transaction that is kept only once the version row is saved, so a refused save leaves the
    /// database as it was.
    pub async fn save(&self, app_id: &str, change: Change) -> Result<Saved> {
        if change.page.len() > MAX_VERSION_BYTES {
            return Ok(Saved::TooLarge {
                size: change.page.len(),
                limit: MAX_VERSION_BYTES,
            });
        }
        let Some(app) = self.storage.get_app(app_id).await? else {
            return Ok(Saved::NotFound);
        };
        // Checked again inside the save's transaction; refusing early keeps the database
        // untouched in the ordinary case.
        if change.refuse_if_locked && app.locked {
            return Ok(Saved::Locked);
        }
        if app.current_version != change.expected_current {
            return Ok(Saved::Stale {
                current: app.current_version,
                latest: app.latest_version,
            });
        }
        let sha256 = digest(&change.page);
        self.blobs
            .put(
                &page_key(app_id, &sha256)?,
                Bytes::copy_from_slice(change.page.as_bytes()),
            )
            .await?;

        let database = self.database(app_id)?;
        let migrations = change.manifest.migrations.clone();
        let version = app.latest_version + 1;
        let pending = tokio::task::spawn_blocking(move || {
            database.begin_migration(&migrations, version)
        })
        .await?;
        let pending = match pending {
            Ok(pending) => pending,
            Err(MigrationError::Other(e)) => return Err(e),
            Err(e) => return Ok(Saved::MigrationFailed(e.to_string())),
        };

        let record = NewAppVersion {
            page_sha256: sha256,
            page_size: change.page.len() as u64,
            manifest: serde_json::to_string(&change.manifest)?,
            base_version: (change.expected_current > 0).then_some(change.expected_current),
            origin: change.origin.clone(),
        };
        let outcome = self
            .storage
            .add_app_version(
                app_id,
                change.expected_current,
                &record,
                &change.details,
                change.refuse_if_locked,
            )
            .await?;
        // Dropping `pending` on any other outcome undoes the migrations.
        let version = match outcome {
            AppVersionOutcome::Added(version) => version,
            AppVersionOutcome::Stale { current, latest } => {
                return Ok(Saved::Stale { current, latest });
            }
            AppVersionOutcome::Locked => return Ok(Saved::Locked),
            AppVersionOutcome::NotFound => return Ok(Saved::NotFound),
        };
        let applied = pending.applied.clone();
        // Should this fail, the next save applies the same migrations: what is applied is read
        // from the database itself.
        tokio::task::spawn_blocking(move || pending.commit()).await??;
        self.refresh_schedules(app_id, &change.manifest).await?;
        if let Ok(database) = self.database(app_id) {
            self.record_database_size(app_id, database.size()).await;
        }
        self.publish(AppEvent::VersionSaved {
            app_id: app_id.to_string(),
            version,
        });
        Ok(Saved::Added {
            version,
            migrations: applied,
        })
    }

    /// The schedules of the running version.
    async fn refresh_schedules(&self, app_id: &str, manifest: &Manifest) -> Result<()> {
        let now = crate::time::now().timestamp_millis();
        let schedules: Vec<AppScheduleRecord> = manifest
            .schedules
            .iter()
            .filter_map(|schedule| {
                let (kind, target, topic) = match (&schedule.run, &schedule.ask) {
                    (Some(function), _) => (AppScheduleKind::Run, function.clone(), None),
                    (None, Some(ask)) => (
                        AppScheduleKind::Ask,
                        ask.clone(),
                        Some(schedule_topic(&schedule.name)),
                    ),
                    (None, None) => return None,
                };
                Some(AppScheduleRecord {
                    app_id: app_id.to_string(),
                    name: schedule.name.clone(),
                    cron: schedule.cron.clone(),
                    kind,
                    target,
                    topic,
                    episode: None,
                    last_run_at: None,
                    created_at: now,
                })
            })
            .collect();
        self.storage.replace_app_schedules(app_id, &schedules).await
    }

    /// Run another saved version. The data is never touched (FR-017).
    pub async fn run_version(&self, app_id: &str, version: u32) -> Result<bool> {
        let Some(app) = self.storage.get_app(app_id).await? else {
            return Ok(false);
        };
        let Some(manifest) = self.manifest(&app, version).await?.filter(|_| version > 0) else {
            return Ok(false);
        };
        if !self.storage.set_app_current_version(app_id, version).await? {
            return Ok(false);
        }
        self.refresh_schedules(app_id, &manifest).await?;
        self.publish(AppEvent::VersionSaved {
            app_id: app_id.to_string(),
            version,
        });
        Ok(true)
    }

    pub async fn set_lock(&self, app_id: &str, locked: bool) -> Result<AppLockOutcome> {
        let outcome = self.storage.set_app_lock(app_id, locked).await?;
        if outcome == AppLockOutcome::Done {
            self.publish(AppEvent::LockChanged {
                app_id: app_id.to_string(),
                locked,
            });
        }
        Ok(outcome)
    }

    /// Delete the app with its versions, data, files, approvals and schedules. Its conversations
    /// stay with their agents (FR-034).
    pub async fn remove(&self, app_id: &str) -> Result<bool> {
        let Some(app) = self.storage.get_app(app_id).await? else {
            return Ok(false);
        };
        let removed = self.storage.delete_app(app_id).await?;
        if removed {
            self.remove_files(app_id).await;
            self.publish(AppEvent::Removed {
                app_id: app_id.to_string(),
            });
            // Its notification links changed under the owner's open inbox.
            self.transport.publish_inbox_event(InboxEvent::Stale {
                user: Some(app.owner_user_id),
                agent_id: None,
            });
        }
        Ok(removed)
    }

    /// Change the name, icon or description; `false` when there is no such app.
    pub async fn set_details(&self, app_id: &str, details: &AppDetails) -> Result<bool> {
        let changed = self.storage.update_app_details(app_id, details).await?;
        if changed {
            self.publish(AppEvent::DetailsChanged {
                app_id: app_id.to_string(),
            });
        }
        Ok(changed)
    }

    async fn remove_files(&self, app_id: &str) {
        match app_prefix(app_id) {
            Ok(prefix) => {
                if let Err(e) = self.blobs.delete_prefix(&prefix).await {
                    tracing::warn!(app_id, "could not remove an app's files: {e}");
                }
            }
            Err(e) => tracing::warn!(app_id, "no blob folder for this app: {e}"),
        }
        match folder(&self.workspace, app_id) {
            Ok(path) => {
                if let Err(e) = tokio::fs::remove_dir_all(&path).await
                    && e.kind() != std::io::ErrorKind::NotFound
                {
                    tracing::warn!(app_id, "could not remove an app's database: {e}");
                }
            }
            Err(e) => tracing::warn!(app_id, "no folder for this app: {e}"),
        }
    }

    /// Remove a draft nobody sent anything to (FR-003b).
    pub async fn discard_unused_draft(&self, app_id: &str) -> Result<Discard> {
        let Some(app) = self.storage.get_app(app_id).await? else {
            return Ok(Discard::NotFound);
        };
        if !app.is_draft() || self.storage.app_has_requests(app_id).await? {
            return Ok(Discard::InUse);
        }
        self.remove(app_id).await?;
        Ok(Discard::Removed)
    }

    /// At startup: drop day-old drafts a closed window left unused, and fail the schedule runs
    /// the last process left open.
    pub async fn recover(&self) -> Result<()> {
        let now = crate::time::now().timestamp_millis();
        let before = now - DRAFT_MAX_AGE.as_millis() as i64;
        for draft in self.storage.list_draft_apps_before(before).await? {
            if self.discard_unused_draft(&draft.id).await? == Discard::Removed {
                tracing::info!(app_id = %draft.id, "removed an unused draft app");
            }
        }
        let interrupted = self.storage.interrupt_app_runs(now).await?;
        if interrupted > 0 {
            tracing::info!("marked {interrupted} app schedule run(s) interrupted");
        }
        Ok(())
    }

    /// A ticket that opens the app's page at `version` in a frame, and when it expires. The
    /// caller has checked the person owns the app.
    pub fn mint_ticket(&self, app_id: &str, version: u32) -> (String, i64) {
        self.tickets
            .mint(app_id, version, crate::time::now().timestamp_millis())
    }

    /// The app, version and page a ticket opens, or `None` for a ticket that is not this app
    /// host's, forged, expired, or of a version that is gone.
    pub async fn open_ticket(&self, ticket: &str) -> Result<Option<(AppRecord, u32, String)>> {
        let Some(opened) = self
            .tickets
            .verify(ticket, crate::time::now().timestamp_millis())
        else {
            return Ok(None);
        };
        let Some(app) = self.storage.get_app(&opened.page_id).await? else {
            return Ok(None);
        };
        Ok(self
            .page(&app.id, opened.version)
            .await?
            .map(|html| (app, opened.version, html)))
    }

    /// Count a tab as watching `session` until the guard is dropped.
    pub fn view(&self, session: &VizierSession) -> ViewGuard {
        let slug = session.to_slug();
        *self
            .views
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(slug.clone())
            .or_insert(0) += 1;
        ViewGuard {
            views: self.views.clone(),
            session: slug,
        }
    }

    /// Whether a tab of this process has the app conversation open.
    pub fn is_open(&self, session: &VizierSession) -> bool {
        self.views
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(&session.to_slug())
    }
}
