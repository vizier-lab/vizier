//! The notification inbox. One creation path: every notable
//! event calls [`Notifications`] at the moment it completes, with a deterministic `event_key`
//! so a retried transition stores nothing twice. Discord and Telegram activity creates no
//! notification.
//!
//! Writing a notification is always best-effort: a failure is logged and never fails the task
//! run, dream, background job, integration write or turn that caused it.

pub mod cursor;
pub mod excerpt;
pub mod text;

use crate::time::Timestamp;
use std::sync::{Arc, RwLock};

use anyhow::Result;


use crate::{
    schema::{
        EventAction, InsertedNotification, IntegrationFamily,
        NotificationCategory, NotificationDraft, NotificationTone, Requester, TaskRunState,
        SessionHistory, SessionHistoryContent, VizierChannelId, VizierSession, APP_CHANNEL_PREFIX,
        agent_change::AgentChange,
    },
    storage::{
        VizierStorage, agent::AgentStorage, app::AppStorage, history::HistoryStorage,
        notification::NotificationStorage, task_run::TaskRunStorage, user::UserStorage,
    },
    transport::{InboxEvent, VizierTransport},
};

#[derive(Clone)]
pub struct Notifications {
    storage: Arc<VizierStorage>,
    /// Where inserted rows are announced for the live inbox stream, once the transport exists.
    /// A row inserted before then is simply not announced; the table is the replay buffer.
    transport: Arc<RwLock<Option<VizierTransport>>>,
}

impl Notifications {
    pub fn new(storage: Arc<VizierStorage>) -> Self {
        Self { storage, transport: Arc::default() }
    }

    pub fn storage(&self) -> &VizierStorage {
        &self.storage
    }

    /// Announce new rows on the inbox stream from now on. Called once, when the transport
    /// exists, like `SetupBoard::install_publisher`.
    pub fn install_transport(&self, transport: VizierTransport) {
        if let Ok(mut slot) = self.transport.write() {
            *slot = Some(transport);
        }
    }

    /// Tell the inbox stream a row now exists. Publishing never fails the caller.
    fn announce(&self, inserted: Vec<InsertedNotification>) {
        if inserted.is_empty() {
            return;
        }
        let Some(transport) = self.transport.read().ok().and_then(|slot| slot.clone()) else {
            return;
        };
        for InsertedNotification { item, audience, author } in inserted {
            let source_session = item.source_session.clone();
            transport.publish_inbox_event(InboxEvent::Created { item, audience, source_session, author });
        }
    }

    /// Record one notification, best-effort. A row for an agent that no longer exists is
    /// skipped: this closes the delete/insert race. A category that outlives its agent is
    /// recorded all the same.
    pub async fn record(&self, draft: NotificationDraft) {
        if draft.category.outlives_agent() {
            self.record_all(vec![draft]).await;
            return;
        }
        match self.storage.get_agent(&draft.agent_id).await {
            Ok(Some(_)) => {}
            Ok(None) => return,
            Err(e) => {
                tracing::warn!(
                    event_key = %draft.event_key,
                    "could not confirm the notification's agent still exists: {e}"
                );
                return;
            }
        }
        match self.storage.insert_notifications(&[draft]).await {
            Ok(inserted) => self.announce(inserted),
            Err(e) => tracing::warn!("failed to record a notification: {e}"),
        }
    }

    /// Record several drafts in one best-effort batch (the reply projection, integration
    /// writes). Storage skips drafts for missing agents.
    pub async fn record_all(&self, drafts: Vec<NotificationDraft>) -> usize {
        match self.storage.insert_notifications(&drafts).await {
            Ok(inserted) => {
                let count = inserted.len();
                self.announce(inserted);
                count
            }
            Err(e) => {
                tracing::warn!("failed to record {} notification(s): {e}", drafts.len());
                0
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Sources
    // -----------------------------------------------------------------------------------------

    /// A trigger run's reply, addressed to one person. The reply
    /// itself is the excerpt; the run page holds the whole of it.
    #[allow(clippy::too_many_arguments)]
    pub async fn trigger_result(
        &self,
        agent_id: &str,
        audience: Option<String>,
        trigger_slug: &str,
        title: &str,
        run_id: i64,
        session: VizierSession,
        reply: &str,
        at: Timestamp,
    ) {
        let mut draft = draft(
            format!("trigger_result:{run_id}"),
            agent_id,
            NotificationCategory::TriggerResult,
            NotificationTone::Default,
            text::trigger_result(title),
            text::trigger_href(agent_id, trigger_slug, Some(run_id)),
            at,
        );
        draft.audience_user_id = audience;
        draft.source_title = Some(title.to_string());
        draft.source_session = Some(session);
        draft.excerpt = excerpt::from_markdown(reply);
        self.record(draft).await;
    }

    /// A notice about a trigger itself, at most one per `key`. The caller builds `key` so
    /// a repeat within the same hour is the same row.
    #[allow(clippy::too_many_arguments)]
    pub async fn trigger_notice(
        &self,
        agent_id: &str,
        audience: Option<String>,
        key: String,
        trigger_slug: &str,
        title: &str,
        summary: String,
        detail: Option<String>,
        tone: NotificationTone,
        at: Timestamp,
    ) {
        let mut draft = draft(
            key,
            agent_id,
            NotificationCategory::TriggerNotice,
            tone,
            summary,
            text::trigger_href(agent_id, trigger_slug, None),
            at,
        );
        draft.audience_user_id = audience;
        draft.source_title = Some(title.to_string());
        draft.excerpt = detail;
        self.record(draft).await;
    }

    /// A task run that has just closed. `title` falls back to the slug when the task is gone.
    pub async fn task_run_ended(
        &self,
        agent_id: &str,
        task_slug: &str,
        title: &str,
        run_id: i64,
        state: TaskRunState,
        at: Timestamp,
    ) {
        let Some((summary, tone)) = text::task_run(title, state) else {
            return;
        };
        let mut draft = draft(
            format!("task_run:{run_id}"),
            agent_id,
            NotificationCategory::TaskRun,
            tone,
            summary,
            text::task_href(agent_id, task_slug, run_id),
            at,
        );
        // A task has no conversation to name, so its title is kept as written now.
        draft.source_title = Some(title.to_string());
        draft.excerpt = self.task_excerpt(agent_id, task_slug, run_id).await;
        self.record(draft).await;
    }

    /// What an answered run said, from the run's own conversation.
    async fn task_excerpt(&self, agent_id: &str, task_slug: &str, run_id: i64) -> Option<String> {
        let runs = self
            .storage
            .list_task_runs(agent_id.to_string(), task_slug.to_string(), None, None, 10)
            .await
            .ok()?;
        let run = runs.into_iter().find(|run| run.id == run_id)?;
        let answer = crate::storage::task_run::task_run_response(&self.storage, &run).await?;
        excerpt::from_markdown(&answer)
    }

    pub async fn dream_ended(
        &self,
        agent_id: &str,
        cycle_id: &str,
        entries: u64,
        at: Timestamp,
    ) {
        if entries == 0 {
            return;
        }
        self.record(draft(
            format!("dream:{cycle_id}"),
            agent_id,
            NotificationCategory::DreamCycle,
            NotificationTone::Default,
            text::dream(entries),
            text::dream_href(agent_id, cycle_id),
            at,
        ))
        .await;
    }

    /// One notification per final, non-cancelled detached script. Discord and
    /// Telegram conversations get none, as for every agent-side event, and neither does a
    /// consultation: its consulting agent is the one told.
    pub async fn detached_finished(&self, script: &crate::schema::DetachedScript) {
        let origin = &script.session;
        if origin.1.platform().is_some()
            || matches!(origin.1, crate::schema::VizierChannelId::Consultation(_))
        {
            return;
        }
        let Some((summary, tone)) = text::background_work(&script.intent, script.state) else {
            return;
        };
        let mut draft = draft(
            format!("detached:{}", script.id),
            &origin.0,
            NotificationCategory::BackgroundWork,
            tone,
            summary,
            self.href_of(origin).await,
            script.finished_at.unwrap_or_else(crate::time::now),
        );
        draft.source_session = Some(origin.clone());
        self.record(draft).await;
    }

    /// One notification per affected agent after an integration write committed. Never
    /// includes a setting value.
    #[allow(clippy::too_many_arguments)]
    pub async fn integration_event(
        &self,
        integration_id: &str,
        name: &str,
        family: IntegrationFamily,
        actor: &Requester,
        action: EventAction,
        ordinal: usize,
        agent_ids: &[String],
        at: Timestamp,
    ) {
        let who = self.actor_name(actor).await;
        let summary = text::integration_changed(&who, action, name);
        let href = |agent_id: &str| text::integrations_href(agent_id, family);
        let drafts = agent_ids
            .iter()
            .map(|agent_id| {
                draft(
                    format!(
                        "integration:{integration_id}:{}:{}:{ordinal}:{agent_id}",
                        action.as_str(),
                        at.timestamp_millis()
                    ),
                    agent_id,
                    NotificationCategory::Integration,
                    NotificationTone::Default,
                    summary.clone(),
                    href(agent_id),
                    at,
                )
            })
            .collect();
        self.record_all(drafts).await;
    }

    /// The integration needs a person: its grant cannot be used, or a reason a person can act on.
    /// One notification per distinct reason; never carries a setting value.
    pub async fn integration_attention(
        &self,
        integration_id: &str,
        name: &str,
        family: IntegrationFamily,
        reason: crate::schema::AttentionReason,
        agent_ids: &[String],
        at: Timestamp,
    ) {
        let summary = format!("{name}: {}", reason.message());
        let drafts: Vec<_> = agent_ids
            .iter()
            .map(|agent_id| {
                draft(
                    format!(
                        "integration:{integration_id}:attention:{}:{agent_id}:{}",
                        reason.as_str(),
                        at.timestamp_millis()
                    ),
                    agent_id,
                    NotificationCategory::Integration,
                    NotificationTone::Failed,
                    summary.clone(),
                    text::integrations_href(agent_id, family),
                    at,
                )
            })
            .collect();
        self.record_all(drafts).await;
    }

    /// A connection was connected or reconnected by a callback.
    pub async fn integration_connected(
        &self,
        integration_id: &str,
        name: &str,
        family: IntegrationFamily,
        agent_ids: &[String],
        at: Timestamp,
    ) {
        let summary = format!("{name} is connected.");
        let drafts: Vec<_> = agent_ids
            .iter()
            .map(|agent_id| {
                draft(
                    format!(
                        "integration:{integration_id}:connected:{agent_id}:{}",
                        at.timestamp_millis()
                    ),
                    agent_id,
                    NotificationCategory::Integration,
                    NotificationTone::Default,
                    summary.clone(),
                    text::integrations_href(agent_id, family),
                    at,
                )
            })
            .collect();
        self.record_all(drafts).await;
    }

    /// A self-management grant switched on or off.
    pub async fn integration_grant(
        &self,
        agent_id: &str,
        family: IntegrationFamily,
        on: bool,
        actor: &Requester,
        at: Timestamp,
    ) {
        let who = self.actor_name(actor).await;
        self.record(draft(
            format!(
                "grant:{agent_id}:{}:{}:{}",
                family.as_str(),
                if on { "on" } else { "off" },
                at.timestamp_millis()
            ),
            agent_id,
            NotificationCategory::Integration,
            NotificationTone::Default,
            text::integration_grant(&who, family, on),
            text::integrations_href(agent_id, family),
            at,
        ))
        .await;
    }

    /// Where a row about a conversation leads. One whose app was removed opens as an ordinary
    /// chat with its agent.
    async fn href_of(&self, session: &VizierSession) -> String {
        // A conversation of a removed app, or of an agent that drives the app no longer, opens
        // in that agent's chat.
        if let (Some(app_id), Some(topic)) = (session.1.app_id(), &session.2)
            && match self.storage.get_app(app_id).await {
                Ok(app) => app.is_none_or(|app| app.driver_agent_id.as_deref() != Some(&session.0)),
                Err(_) => false,
            }
        {
            return format!(
                "/{}/chat/{topic}?channel={APP_CHANNEL_PREFIX}{app_id}",
                session.0
            );
        }
        conversation_href(session)
    }

    /// A WebUI conversation's reply, addressed to the person whose conversation it is: the
    /// session's channel carries their username, which resolves to the id read state uses.
    /// Discord and Telegram conversations never notify: only a WebUI conversation has a
    /// `web_user`.
    pub async fn chat_replied(
        &self,
        session: &VizierSession,
        history_uid: &str,
        at: Timestamp,
    ) {
        let Some(username) = session.1.web_user() else {
            return;
        };
        let audience = self
            .storage
            .get_user(username)
            .await
            .ok()
            .flatten()
            .map(|user| user.user_id);
        let Some(audience) = audience else {
            return;
        };
        let href = self.href_of(session).await;
        let mut draft = draft(
            format!("chat:{history_uid}"),
            &session.0,
            NotificationCategory::ChatReply,
            NotificationTone::Default,
            text::chat_replied().to_string(),
            href,
            at,
        );
        draft.audience_user_id = Some(audience);
        draft.source_session = Some(session.clone());
        // From the saved entry, so only what has been through saving (and redaction) can appear.
        draft.excerpt = match self.storage.get_session_history_entry(session, history_uid).await {
            Ok(Some(SessionHistory { content: SessionHistoryContent::Response(reply), .. })) => {
                excerpt::of_response(&reply)
            }
            _ => None,
        };
        self.record(draft).await;
    }

    /// The owner of an app whose driver was deleted is told, once per deletion.
    pub async fn app_driver_lost(
        &self,
        app_id: &str,
        app_name: &str,
        owner_user_id: &str,
        agent_id: &str,
        agent_name: &str,
        at: Timestamp,
    ) {
        let mut row = draft(
            format!("app_driver_lost:{app_id}:{agent_id}:{}", at.timestamp_millis()),
            agent_id,
            NotificationCategory::AppDriverLost,
            NotificationTone::Failed,
            text::app_driver_lost(app_name, agent_name),
            format!("/apps/{app_id}"),
            at,
        );
        row.audience_user_id = Some(owner_user_id.to_string());
        self.record(row).await;
    }

    /// An agent changed somebody's agent for another person: the owner is told. Nobody is told of
    /// a change they asked for themselves.
    pub async fn agent_changed(&self, change: &AgentChange) {
        let Some(owner) = change.owner_id.as_deref().filter(|owner| *owner != change.asked_by) else {
            return;
        };
        let mut row = draft(
            format!("agent_changed:{}", change.id),
            &change.agent_id,
            NotificationCategory::AgentChanged,
            NotificationTone::Default,
            text::agent_changed(change),
            format!("/settings/agent-changes?agent={}", change.agent_id),
            change.at,
        );
        row.audience_user_id = Some(owner.to_string());
        self.record(row).await;
    }

    /// A schedule of an app started failing: the owner is told once per episode.
    pub async fn app_schedule_failed(
        &self,
        app: &crate::storage::app::AppRecord,
        schedule: &str,
        episode: &str,
        driver: &str,
        reason: &str,
        at: Timestamp,
    ) {
        let reason: String = reason.chars().take(120).collect();
        let mut row = draft(
            format!("app_schedule_failed:{}:{schedule}:{episode}", app.id),
            driver,
            NotificationCategory::AppScheduleFailed,
            NotificationTone::Failed,
            text::app_schedule_failed(&app.name, schedule, &reason),
            format!("/apps/{}", app.id),
            at,
        );
        row.audience_user_id = Some(app.owner_user_id.clone());
        self.record(row).await;
    }

    pub async fn agent_ready(&self, agent_id: &str, build_id: &str, name: &str, at: Timestamp) {
        self.record(draft(
            format!("setup_ready:{agent_id}:{build_id}"),
            agent_id,
            NotificationCategory::AgentSetupReady,
            NotificationTone::Success,
            text::agent_ready(name),
            text::chat_href(agent_id),
            at,
        ))
        .await;
    }

    pub async fn agent_start_failed(
        &self,
        agent_id: &str,
        episode_id: &str,
        error: &str,
        retry_secs: Option<i64>,
        at: Timestamp,
    ) {
        self.record(draft(
            format!("start_failed:{agent_id}:{episode_id}"),
            agent_id,
            NotificationCategory::AgentStartFailure,
            NotificationTone::Failed,
            text::agent_start_failed(error, retry_secs),
            text::config_href(agent_id),
            at,
        ))
        .await;
    }

    /// `Requester::User` resolves to the username, `Requester::Agent` to the agent's name, and
    /// either falls back to the id.
    async fn actor_name(&self, actor: &Requester) -> String {
        crate::utils::actor_display_name(&self.storage, actor).await
    }

    // -----------------------------------------------------------------------------------------
    // Retention
    // -----------------------------------------------------------------------------------------

    /// Retention: delete rows older than `at`. Called at startup and once a day.
    pub async fn purge_before(&self, at: Timestamp) -> Result<usize> {
        self.storage.purge_notifications_before(at).await
    }

    /// The startup orphan cleanup, for a delete/insert race that left a row behind.
    pub async fn purge_orphans(&self) -> Result<usize> {
        self.storage.purge_orphaned_notifications().await
    }
}

#[allow(clippy::too_many_arguments)]
fn draft(
    event_key: String,
    agent_id: &str,
    category: NotificationCategory,
    tone: NotificationTone,
    summary: String,
    href: String,
    at: Timestamp,
) -> NotificationDraft {
    NotificationDraft {
        event_key,
        agent_id: agent_id.to_string(),
        audience_user_id: None,
        category,
        tone,
        summary,
        href,
        created_at: at,
        source_session: None,
        source_title: None,
        excerpt: None,
        workspace_id: None,
        author: None,
    }
}

/// The WebUI route of one conversation.
fn conversation_href(session: &VizierSession) -> String {
    // An app conversation opens in the app, on that conversation.
    if let Some(app_id) = session.1.app_id() {
        return match &session.2 {
            Some(topic) => format!("/apps/{app_id}/{topic}"),
            None => format!("/apps/{app_id}"),
        };
    }
    match &session.2 {
        Some(topic) => format!("/{}/chat/{}", session.0, topic),
        None => text::chat_href(&session.0),
    }
}

#[cfg(test)]
mod tests {
    use crate::storage::sql::{SqlStore, params};

    use super::*;
    use crate::{
        schema::{NotificationFilter, SessionHistoryContent},
        storage::{
            notification::NotificationStorage,
            sqlite::{SqlStorage, init_history_schema, init_notification_schema},
        },
    };

    fn setup() -> (Notifications, SqlStore, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        init_notification_schema(&conn).unwrap();
        init_history_schema(&conn).unwrap();
        conn.execute_batch(
            "CREATE TABLE agent_config (agent_id TEXT PRIMARY KEY, data TEXT NOT NULL);
             CREATE TABLE state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE \"user\" (user_id TEXT PRIMARY KEY, username TEXT NOT NULL UNIQUE, data TEXT NOT NULL);",
        )
        .unwrap();
        let conn = SqlStore::sqlite(conn);
        let storage = VizierStorage::new(SqlStorage::new(
            conn.clone(),
        ));
        (Notifications::new(Arc::new(storage)), conn, dir)
    }

    fn agent(conn: &SqlStore, id: &str) {
        let config = crate::schema::AgentConfig {
            name: format!("Agent {id}"),
            owner_id: None,
            shared_to: vec![],
            system_prompt: None,
            description: None,
            provider: crate::config::provider::ProviderId::DUMMYPLUG,
            model: "dummyplug".into(),
            thinking_depth: 1,
            checkpoint_threshold: 0.8,
            tools: Default::default(),
            silent_read_initiative_chance: 0.0,
            max_tokens: None,
            context_window: None,
            include_documents: None,
            prompt_timeout: Default::default(),
            documents: vec![],
            heartbeat_interval: Default::default(),
            core: None,
            dream_enabled: false,
            dream_schedule: None,
            dream_provider: None,
            dream_model: None,
            avatar_url: None,
            profile: None,
            embedding: None,
            indexer: None,
            chunking: Default::default(),
            limits: Default::default(),
            auto_context: Default::default(),
            completion_retry: Default::default(),
        };
        conn.lock()
            .unwrap()
            .execute(
                "INSERT OR IGNORE INTO agent_config (agent_id, data) VALUES (?1, ?2)",
                params![id, serde_json::to_string(&config).unwrap()],
            )
            .unwrap();
    }

    #[tokio::test]
    async fn a_missing_agent_records_nothing() {
        let (n, conn, _d) = setup();
        agent(&conn, "a");
        n.task_run_ended("gone", "t", "T", 1, TaskRunState::Answered, crate::time::now())
            .await;
        assert_eq!(
            n.storage
                .notification_counts("u", &["gone".into()])
                .await
                .unwrap()
                .all,
            0
        );
    }

    #[tokio::test]
    async fn a_duplicate_event_key_is_one_row() {
        let (n, conn, _d) = setup();
        agent(&conn, "a");
        let at = crate::time::now();
        n.task_run_ended("a", "brief", "Brief", 7, TaskRunState::Answered, at)
            .await;
        n.task_run_ended("a", "brief", "Brief", 7, TaskRunState::Answered, at)
            .await;
        let items = n
            .storage
            .list_notifications("u", &["a".into()], NotificationFilter::All, None, 10)
            .await
            .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].text, "Task “Brief” answered.");
        assert_eq!(items[0].href, "/a/tasks?task=brief&run=7");
    }

    #[tokio::test]
    async fn a_new_row_is_announced_once_and_a_duplicate_event_key_announces_nothing() {
        let (n, conn, _d) = setup();
        agent(&conn, "a");
        let transport = VizierTransport::new();
        n.install_transport(transport.clone());
        let mut rx = transport.subscribe_inbox_events();
        let at = crate::time::now();
        n.task_run_ended("a", "brief", "Brief", 7, TaskRunState::Answered, at).await;
        n.task_run_ended("a", "brief", "Brief", 7, TaskRunState::Answered, at).await;

        let got = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
            .await
            .expect("an announcement in time")
            .unwrap();
        let InboxEvent::Created { item, audience, .. } = got else { panic!("expected created") };
        assert_eq!(item.agent_id, "a");
        assert_eq!(item.text, "Task “Brief” answered.");
        assert!(!item.read);
        assert!(audience.is_none(), "an agent-wide row has no audience");

        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        assert!(rx.try_recv().is_err(), "the duplicate was announced");
    }

    #[tokio::test]
    async fn a_row_is_stored_even_when_nothing_is_listening() {
        let (n, conn, _d) = setup();
        agent(&conn, "a");
        // No transport installed: the table is still the source of truth.
        n.task_run_ended("a", "brief", "Brief", 1, TaskRunState::Answered, crate::time::now()).await;
        assert_eq!(n.storage.notification_counts("u", &["a".into()]).await.unwrap().all, 1);
    }

    fn finished(origin: VizierSession) -> crate::schema::DetachedScript {
        let now = crate::time::now();
        crate::schema::DetachedScript {
            id: "d_k3x9a1b2".into(),
            agent_id: origin.0.clone(),
            session: origin,
            parent_id: None,
            depth: 0,
            intent: "check the pages".into(),
            state: crate::schema::DetachedScriptState::Succeeded,
            timeout_secs: 600,
            code: String::new(),
            tool_calls: serde_json::json!([]),
            created_at: now,
            finished_at: Some(now),
            outcome: None,
            delivered_at: None,
            cancelled_by: None,
        }
    }

    #[tokio::test]
    async fn a_script_launched_from_discord_or_telegram_notifies_nobody() {
        let (n, conn, _d) = setup();
        agent(&conn, "a");
        for channel in [VizierChannelId::DiscordChanel(1), VizierChannelId::TelegramChannel(2)] {
            n.detached_finished(&finished(VizierSession("a".into(), channel, None))).await;
        }
        assert_eq!(n.storage.notification_counts("u", &["a".into()]).await.unwrap().all, 0);
    }

    #[tokio::test]
    async fn a_script_launched_from_the_webui_links_its_conversation() {
        let (n, conn, _d) = setup();
        agent(&conn, "a");
        let origin = VizierSession(
            "a".into(),
            VizierChannelId::HTTP("ana".into(), "vizier-webui".into()),
            Some("topic-1".into()),
        );
        n.detached_finished(&finished(origin.clone())).await;
        // Exactly once: the same script again is the same row.
        n.detached_finished(&finished(origin.clone())).await;
        let items = n
            .storage
            .list_notifications("u", &["a".into()], NotificationFilter::All, None, 10)
            .await
            .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].category, NotificationCategory::BackgroundWork);
        assert_eq!(items[0].href, "/a/chat/topic-1");
        assert_eq!(items[0].source_session.as_ref(), Some(&origin));
    }

    fn user(conn: &SqlStore, id: &str, username: &str) {
        let user = crate::storage::user::User {
            user_id: id.into(),
            username: username.into(),
            password_hash: String::new(),
            role_id: "r".into(),
            created_at: crate::time::now(),
        };
        conn.lock()
            .unwrap()
            .execute(
                r#"INSERT OR IGNORE INTO "user" (user_id, username, data) VALUES (?1, ?2, ?3)"#,
                params![id, username, serde_json::to_string(&user).unwrap()],
            )
            .unwrap();
    }

    #[tokio::test]
    async fn an_app_reply_links_to_the_app_on_that_conversation() {
        let (n, conn, _d) = setup();
        agent(&conn, "a");
        user(&conn, "u-ana", "ana");
        let session = VizierSession(
            "a".into(),
            VizierChannelId::App("ana".into(), "ap_7Habits".into()),
            Some("sched-review".into()),
        );
        n.chat_replied(&session, "h-app", crate::time::now()).await;
        let mine = n
            .storage
            .list_notifications("u-ana", &["a".into()], NotificationFilter::All, None, 10)
            .await
            .unwrap();
        assert_eq!(mine[0].href, "/apps/ap_7Habits/sched-review");
        assert_eq!(mine[0].category, NotificationCategory::ChatReply);
        assert_eq!(mine[0].agent_id, "a");
    }

    #[tokio::test]
    async fn a_webui_reply_is_addressed_to_its_person_and_a_platform_reply_is_not() {
        let (n, conn, _d) = setup();
        agent(&conn, "a");
        user(&conn, "u-ana", "ana");

        let session = VizierSession(
            "a".into(),
            VizierChannelId::HTTP("ana".into(), "vizier-webui".into()),
            Some("topic-1".into()),
        );
        n.chat_replied(&session, "h-1", crate::time::now()).await;

        let mine = n
            .storage
            .list_notifications("u-ana", &["a".into()], NotificationFilter::All, None, 10)
            .await
            .unwrap();
        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].category, NotificationCategory::ChatReply);
        assert_eq!(mine[0].text, "Replied in your conversation.");
        assert_eq!(mine[0].href, "/a/chat/topic-1");
        assert_eq!(
            n.storage
                .list_notifications("u-bob", &["a".into()], NotificationFilter::All, None, 10)
                .await
                .unwrap()
                .len(),
            0,
            "only the person whose conversation it is sees it"
        );

        // Discord and Telegram create no conversation notification at all.
        let discord = VizierSession("a".into(), VizierChannelId::DiscordChanel(1), None);
        n.chat_replied(&discord, "h-2", crate::time::now()).await;
        assert_eq!(
            n.storage
                .list_notifications("u-ana", &["a".into()], NotificationFilter::All, None, 10)
                .await
                .unwrap()
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn a_chat_row_carries_its_session_and_an_excerpt_from_the_saved_entry() {
        use crate::schema::{VizierResponse, VizierResponseContent};
        let (n, conn, _d) = setup();
        agent(&conn, "a");
        user(&conn, "u-ana", "ana");
        let session = VizierSession(
            "a".into(),
            VizierChannelId::HTTP("ana".into(), "vizier-webui".into()),
            Some("topic-1".into()),
        );
        // What is saved is already redacted; the excerpt can only show what was saved.
        let saved = VizierResponse {
            content: VizierResponseContent::Message {
                content: "The key is [redacted]. **Keep** it safe.".into(),
                stats: None,
            },
            ..Default::default()
        };
        let uid = n
            .storage
            .save_session_history(session.clone(), SessionHistoryContent::Response(saved))
            .await
            .unwrap();
        n.chat_replied(&session, &uid, crate::time::now()).await;
        let rows = n
            .storage
            .list_notifications("u-ana", &["a".into()], NotificationFilter::All, None, 10)
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].excerpt.as_deref(), Some("The key is [redacted]. Keep it safe."));
        assert_eq!(rows[0].source_session.as_ref(), Some(&session));
        assert_eq!(rows[0].text, "Replied in your conversation.", "the summary stays free of model output");
    }

    #[tokio::test]
    async fn a_task_row_keeps_the_title_it_had_when_the_run_ended() {
        let (n, conn, _d) = setup();
        agent(&conn, "a");
        n.task_run_ended("a", "brief", "Weekly brief", 3, TaskRunState::Answered, crate::time::now()).await;
        let rows = n
            .storage
            .list_notifications("u", &["a".into()], NotificationFilter::All, None, 10)
            .await
            .unwrap();
        assert_eq!(rows[0].title.as_deref(), Some("Weekly brief"));
    }

    #[tokio::test]
    async fn rows_are_found_by_their_source_session_so_a_conversation_delete_can_remove_them() {
        let (n, conn, _d) = setup();
        agent(&conn, "a");
        conn.lock()
            .unwrap()
            .execute_batch("CREATE TABLE session_detail (agent_id TEXT, channel TEXT, topic TEXT, data TEXT);")
            .ok();
        let kept = VizierSession("a".into(), VizierChannelId::HTTP("ana".into(), "x".into()), Some("keep".into()));
        let gone = VizierSession("a".into(), VizierChannelId::HTTP("ana".into(), "x".into()), Some("gone".into()));
        for (key, session) in [("k", &kept), ("g", &gone)] {
            let mut d = draft(key.into(), "a", NotificationCategory::ChatReply, NotificationTone::Default, "r".into(), "/a/chat".into(), crate::time::now());
            d.source_session = Some(session.clone());
            n.record(d).await;
        }
        let source = serde_json::to_string(&gone).unwrap();
        conn.lock()
            .unwrap()
            .execute("DELETE FROM notification WHERE source_session = ?1", params![source])
            .unwrap();
        let rows = n
            .storage
            .list_notifications("u", &["a".into()], NotificationFilter::All, None, 10)
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].source_session.as_ref(), Some(&kept));
    }

    #[tokio::test]
    async fn purge_removes_rows_older_than_the_cutoff() {
        let (n, conn, _d) = setup();
        agent(&conn, "a");
        n.task_run_ended("a", "t", "T", 1, TaskRunState::Answered, crate::time::now())
            .await;
        assert_eq!(
            n.purge_before(crate::time::now() + chrono::Duration::days(1))
                .await
                .unwrap(),
            1
        );
    }
}
