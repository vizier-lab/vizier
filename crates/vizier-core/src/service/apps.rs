//! Agent apps for people (`specs/071-agent-apps/contracts/http.md`). Every operation is the
//! owner's: another person's app is the same `404` as no app (FR-002), and with apps off every
//! one is a `404`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{ServiceError, Services, ui_pages};
use crate::{
    access::can_view_agent,
    apps::{
        Apps, Change, Discard, Saved,
        access::usable_driver,
        database::{QueryMode, QueryOutcome},
        limits::{
            MAX_DESCRIPTION_CHARS, MAX_ICON_BYTES, MAX_NAME_CHARS, PAGE_QUERY,
        },
        manifest::Manifest,
        turn::Report,
    },
    auth::Principal,
    schema::{APP_CHANNEL_PREFIX, TopicId},
    storage::{
        agent::AgentStorage,
        app::{AppDetails, AppLockOutcome, AppRecord, AppStorage, AppVersionRecord},
        ui_page::UiPageStorage,
    },
};

/// The most versions one page of the history returns.
const MAX_VERSIONS: usize = 100;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AppDriver {
    pub agent_id: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum AppStatus {
    Ready,
    /// No driver, or one the owner may no longer use.
    NoDriver,
    /// The driver lacks something the app needs.
    Missing,
}

/// An app on the rail.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AppSummary {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub draft: bool,
    /// The agent driving it, when it has one the owner may use.
    pub driver: Option<AppDriver>,
    pub badge: Option<i64>,
    pub locked: bool,
    pub status: AppStatus,
    /// Epoch milliseconds.
    pub created_at: i64,
    pub updated_at: i64,
}

/// Where the app's conversations are: listed and opened through the topic routes of the
/// driver, with this channel id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AppConversationsRef {
    pub channel_id: String,
    pub last_topic: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AppDetail {
    #[serde(flatten)]
    pub summary: AppSummary,
    pub description: String,
    pub current_version: u32,
    pub latest_version: u32,
    pub locked_at: Option<i64>,
    pub conversations: AppConversationsRef,
    /// What the page may use through `window.vizier`.
    pub abilities: Vec<String>,
    /// The running version's manifest.
    pub manifest: Value,
    pub report: Report,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AppVersionSummary {
    pub version: u32,
    pub base_version: Option<u32>,
    /// `driver:{agent}` or `page:{page}`.
    pub origin: String,
    pub size: u64,
    pub verification: Value,
    pub created_at: i64,
    /// The version the app runs.
    pub current: bool,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct CreateAppRequest {
    /// The agent to drive it; the person's most recently used one by default.
    #[serde(default)]
    pub driver: Option<String>,
}

/// A page drawn in a conversation, to put on the rail.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AppFromPageRequest {
    pub agent_id: String,
    pub channel_id: String,
    pub topic_id: String,
    pub page_id: String,
    pub version: u32,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct UpdateAppRequest {
    #[serde(default)]
    pub name: Option<String>,
    /// A line-icon name; empty takes the icon away, so the app shows its name's first letter.
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub locked: Option<bool>,
    /// The conversation the app reopens on.
    #[serde(default)]
    pub last_topic: Option<String>,
}

/// A removed app, as its conversations name it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct RemovedAppSummary {
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AppQueryRequest {
    pub sql: String,
    #[serde(default)]
    pub params: Vec<Value>,
    /// `read` (the default) or `write`.
    #[serde(default)]
    pub mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AppQueryResponse {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changes: Option<u64>,
}

impl From<QueryOutcome> for AppQueryResponse {
    fn from(outcome: QueryOutcome) -> Self {
        Self {
            columns: outcome.columns,
            rows: outcome.rows,
            changes: outcome.changes,
        }
    }
}

fn internal(e: impl std::fmt::Display) -> ServiceError {
    ServiceError::Internal(e.to_string())
}

fn not_found() -> ServiceError {
    ServiceError::NotFound("app not found".into())
}

fn apps(s: &Services) -> Result<&Apps, ServiceError> {
    s.deps().apps.as_ref().ok_or_else(not_found)
}

/// The caller's own app, or the `404` every other id gets.
async fn own<'a>(
    s: &'a Services,
    who: &Principal,
    app_id: &str,
) -> Result<(&'a Apps, AppRecord), ServiceError> {
    let apps = apps(s)?;
    match apps.get(app_id).await.map_err(internal)? {
        Some(app) if app.owner_user_id == who.user_id => Ok((apps, app)),
        _ => Err(not_found()),
    }
}

async fn summary(s: &Services, app: &AppRecord) -> AppSummary {
    let driver = match usable_driver(&s.deps().storage, app).await {
        Some(agent_id) => {
            let name = match s.deps().storage.get_agent(&agent_id).await {
                Ok(Some(config)) => config.name,
                _ => agent_id.clone(),
            };
            Some(AppDriver { agent_id, name })
        }
        None => None,
    };
    AppSummary {
        id: app.id.clone(),
        name: app.name.clone(),
        icon: app.icon.clone(),
        draft: app.is_draft(),
        status: if driver.is_some() { AppStatus::Ready } else { AppStatus::NoDriver },
        driver,
        badge: app.badge,
        locked: app.locked,
        created_at: app.created_at,
        updated_at: app.updated_at,
    }
}

async fn detail(s: &Services, app_id: &str) -> Result<AppDetail, ServiceError> {
    let apps = apps(s)?;
    let app = apps.get(app_id).await.map_err(internal)?.ok_or_else(not_found)?;
    let manifest = apps
        .manifest(&app, app.current_version)
        .await
        .map_err(internal)?
        .unwrap_or_else(Manifest::draft);
    Ok(AppDetail {
        summary: summary(s, &app).await,
        description: app.description.clone(),
        current_version: app.current_version,
        latest_version: app.latest_version,
        locked_at: app.locked_at,
        conversations: AppConversationsRef {
            channel_id: format!("{APP_CHANNEL_PREFIX}{}", app.id),
            last_topic: app.last_topic.clone(),
        },
        abilities: crate::apps::frame::ABILITIES.iter().map(|a| a.to_string()).collect(),
        manifest: serde_json::to_value(manifest).map_err(internal)?,
        report: Report::default(),
    })
}

/// The caller's apps, oldest first.
pub async fn list(s: &Services, who: &Principal) -> Result<Vec<AppSummary>, ServiceError> {
    let apps = apps(s)?;
    let records = apps
        .storage()
        .list_apps_for_owner(&who.user_id)
        .await
        .map_err(internal)?;
    let mut out = Vec::with_capacity(records.len());
    for record in &records {
        out.push(summary(s, record).await);
    }
    Ok(out)
}

pub async fn get(s: &Services, who: &Principal, app_id: &str) -> Result<AppDetail, ServiceError> {
    own(s, who, app_id).await?;
    detail(s, app_id).await
}

/// The agent a new app is driven by when none is named: the one the person chatted with most
/// recently that they may still use, else the first by name.
async fn default_driver(s: &Services, who: &Principal) -> Result<Option<String>, ServiceError> {
    let storage = &s.deps().storage;
    let mut agents: Vec<(String, String)> = storage
        .list_agents()
        .await
        .map_err(internal)?
        .into_iter()
        .filter(|(_, config)| can_view_agent(who, config))
        .map(|(id, config)| (id, config.name))
        .collect();
    agents.sort_by(|a, b| a.1.cmp(&b.1));
    let recent = storage
        .agents_by_last_chat(&who.username)
        .await
        .map_err(internal)?;
    Ok(recent
        .into_iter()
        .find(|id| agents.iter().any(|(agent, _)| agent == id))
        .or_else(|| agents.first().map(|(id, _)| id.clone())))
}

/// A new draft app, with its first conversation (FR-003a).
pub async fn create(
    s: &Services,
    who: &Principal,
    request: CreateAppRequest,
) -> Result<AppDetail, ServiceError> {
    let apps = apps(s)?;
    let driver = match request.driver {
        Some(driver) => {
            super::topics::authorize_view(s, who, &driver).await?;
            Some(driver)
        }
        None => default_driver(s, who).await?,
    };
    let app = apps
        .create_draft(&who.user_id, driver.as_deref())
        .await
        .map_err(internal)?;
    detail(s, &app.id).await
}

/// Add to rail: a page of one of the caller's conversations becomes an app, driven by the
/// agent that drew it, with the page's saved state (Story 1).
pub async fn from_page(
    s: &Services,
    who: &Principal,
    request: AppFromPageRequest,
) -> Result<AppDetail, ServiceError> {
    let apps = apps(s)?;
    if crate::schema::app_channel_app_id(&request.channel_id).is_some() {
        return Err(ServiceError::invalid("this page already belongs to an app"));
    }
    let topic: TopicId = request.topic_id.clone();
    // Refuses a conversation that is not the caller's, or a page not made in it.
    let page = ui_pages::own_page(
        s,
        who,
        &request.agent_id,
        &request.channel_id,
        &topic,
        &request.page_id,
    )
    .await?;
    let html = s
        .deps()
        .ui_pages
        .html(&page, request.version)
        .await
        .map_err(internal)?
        .ok_or_else(|| ServiceError::NotFound("version not found".into()))?;
    let state = s
        .deps()
        .storage
        .get_ui_page(&page.id)
        .await
        .map_err(internal)?
        .and_then(|page| page.state);
    let app = apps
        .create_draft(&who.user_id, Some(&page.agent_id))
        .await
        .map_err(internal)?;
    let name: String = page.title.trim().chars().take(MAX_NAME_CHARS).collect();
    let name = if name.is_empty() { "App".to_string() } else { name };
    let mut manifest = Manifest::draft();
    manifest.name = name.clone();
    let saved = apps
        .save(
            &app.id,
            Change {
                expected_current: 0,
                page: html,
                manifest,
                details: AppDetails {
                    name: Some(name),
                    icon: None,
                    description: None,
                },
                origin: format!("page:{}", page.id),
                refuse_if_locked: false,
            },
        )
        .await;
    let saved = match saved {
        Ok(Saved::Added { .. }) => Ok(()),
        Ok(other) => Err(internal(format!("the page could not be saved: {other:?}"))),
        Err(e) => Err(internal(e)),
    };
    let state = match (saved, state) {
        (Ok(()), Some(state)) => apps
            .save_state(&app.id, state, None)
            .await
            .map(|_| ())
            .map_err(internal),
        (saved, _) => saved,
    };
    // Never leave half an app behind.
    if let Err(e) = state {
        if let Err(remove) = apps.remove(&app.id).await {
            tracing::warn!(app_id = %app.id, "could not remove a half-made app: {remove}");
        }
        return Err(e);
    }
    detail(s, &app.id).await
}

fn checked(
    value: Option<String>,
    what: &str,
    max: usize,
    required: bool,
) -> Result<Option<String>, ServiceError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let value = value.trim().to_string();
    if value.chars().count() > max || (required && value.is_empty()) {
        return Err(ServiceError::invalid(format!(
            "{what} must be {}at most {max} characters",
            if required { "1 to " } else { "" }
        )));
    }
    Ok(Some(value))
}

/// Rename, lock or unlock, or remember the open conversation. The owner's changes ignore the
/// lock.
pub async fn update(
    s: &Services,
    who: &Principal,
    app_id: &str,
    request: UpdateAppRequest,
) -> Result<AppDetail, ServiceError> {
    let (apps, _) = own(s, who, app_id).await?;
    let details = AppDetails {
        name: checked(request.name, "the name", MAX_NAME_CHARS, true)?,
        icon: checked(request.icon, "the icon", MAX_ICON_BYTES, false)?,
        description: checked(request.description, "the description", MAX_DESCRIPTION_CHARS, false)?,
    };
    // The lock first: if it is refused, nothing else changes.
    if let Some(locked) = request.locked {
        match apps.set_lock(app_id, locked).await.map_err(internal)? {
            AppLockOutcome::Done => {}
            AppLockOutcome::Draft => {
                return Err(ServiceError::Unprocessable {
                    code: "draft_cannot_lock".into(),
                    message: "a draft cannot be locked: it has no version yet".into(),
                    data: Value::Null,
                });
            }
            AppLockOutcome::NotFound => return Err(not_found()),
        }
    }
    if details != AppDetails::default() {
        apps.set_details(app_id, &details).await.map_err(internal)?;
    }
    if let Some(topic) = request.last_topic {
        if topic.is_empty() || topic.len() > 128 {
            return Err(ServiceError::invalid("last_topic is not a conversation id"));
        }
        apps.storage()
            .set_app_last_topic(app_id, &topic)
            .await
            .map_err(internal)?;
    }
    detail(s, app_id).await
}

/// Remove the app; with `if_draft_unused`, only a draft nobody sent anything to.
pub async fn delete(
    s: &Services,
    who: &Principal,
    app_id: &str,
    if_draft_unused: bool,
) -> Result<(), ServiceError> {
    let (apps, _) = own(s, who, app_id).await?;
    if if_draft_unused {
        return match apps.discard_unused_draft(app_id).await.map_err(internal)? {
            Discard::Removed => Ok(()),
            Discard::InUse => Err(ServiceError::Conflict {
                message: "the draft is in use".into(),
                code: Some("draft_in_use".into()),
                data: None,
            }),
            Discard::NotFound => Err(not_found()),
        };
    }
    if apps.remove(app_id).await.map_err(internal)? {
        Ok(())
    } else {
        Err(not_found())
    }
}

/// What the caller's removed app was called, for the conversations it left behind.
pub async fn removed(
    s: &Services,
    who: &Principal,
    app_id: &str,
) -> Result<RemovedAppSummary, ServiceError> {
    apps(s)?;
    match s.deps().storage.removed_app(app_id).await.map_err(internal)? {
        Some(app) if app.owner_user_id == who.user_id => Ok(RemovedAppSummary { name: app.name }),
        _ => Err(not_found()),
    }
}

fn version_summary(record: AppVersionRecord, current: u32) -> AppVersionSummary {
    AppVersionSummary {
        current: record.version == current,
        version: record.version,
        base_version: record.base_version,
        origin: record.origin,
        size: record.page_size,
        verification: record.verification,
        created_at: record.created_at,
    }
}

/// Versions newest first, below `before` when given.
pub async fn versions(
    s: &Services,
    who: &Principal,
    app_id: &str,
    before: Option<u32>,
    limit: Option<usize>,
) -> Result<Vec<AppVersionSummary>, ServiceError> {
    let (apps, app) = own(s, who, app_id).await?;
    let limit = limit.unwrap_or(MAX_VERSIONS).clamp(1, MAX_VERSIONS);
    Ok(apps
        .storage()
        .list_app_versions(app_id, before, limit)
        .await
        .map_err(internal)?
        .into_iter()
        .map(|record| version_summary(record, app.current_version))
        .collect())
}

/// Run an earlier (or later) version; the data is untouched (FR-017).
pub async fn set_current(
    s: &Services,
    who: &Principal,
    app_id: &str,
    version: u32,
) -> Result<AppDetail, ServiceError> {
    let (apps, _) = own(s, who, app_id).await?;
    if !apps.run_version(app_id, version).await.map_err(internal)? {
        return Err(ServiceError::NotFound("version not found".into()));
    }
    detail(s, app_id).await
}

/// A ticket for the frame of a version, the running one by default.
pub async fn frame_ticket(
    s: &Services,
    who: &Principal,
    app_id: &str,
    version: Option<u32>,
) -> Result<ui_pages::UiFrameTicket, ServiceError> {
    let (apps, app) = own(s, who, app_id).await?;
    let version = version.unwrap_or(app.current_version);
    if version == 0 || version > app.latest_version {
        return Err(ServiceError::NotFound("version not found".into()));
    }
    let (ticket, expires_at) = apps.mint_ticket(app_id, version);
    Ok(ui_pages::UiFrameTicket {
        path: format!("/ui-frames/{ticket}"),
        expires_at,
    })
}

/// One query from the app's page, under the page's limits. No model is involved (FR-018).
pub async fn query(
    s: &Services,
    who: &Principal,
    app_id: &str,
    request: AppQueryRequest,
) -> Result<AppQueryResponse, ServiceError> {
    let (apps, _) = own(s, who, app_id).await?;
    let mode = match request.mode.as_deref() {
        None | Some("read") => QueryMode::Read,
        Some("write") => QueryMode::Write,
        Some(other) => {
            return Err(ServiceError::invalid(format!("mode is read or write, not {other}")));
        }
    };
    match apps
        .query(app_id, request.sql, request.params, mode, PAGE_QUERY)
        .await
        .map_err(internal)?
    {
        Ok(outcome) => Ok(outcome.into()),
        Err(e) => Err(ServiceError::Unprocessable {
            code: e.status().into(),
            message: e.reason(),
            data: Value::Null,
        }),
    }
}
