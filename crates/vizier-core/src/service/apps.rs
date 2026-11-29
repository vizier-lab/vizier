//! Agent apps for people (`specs/072-agent-apps/contracts/http.md`). Every operation is the
//! owner's: another person's app is the same `404` as no app (FR-002), and with apps off every
//! one is a `404`.

use base64::Engine;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{ServiceError, Services, ui_pages};
use crate::{
    access::can_view_agent,
    agents_client::AgentUnavailable,
    apps::{
        Apps, Change, Saved,
        access::usable_driver,
        database::{QueryMode, QueryOutcome},
        files::{AppFile, FileRefusal},
        functions,
        limits::{
            GESTURE_WINDOW, MAX_APP_FILE_BYTES, MAX_CALL_INPUT_BYTES, MAX_CALL_WAIT,
            MAX_DESCRIPTION_CHARS, MAX_ICON_BYTES, MAX_NAME_CHARS, MAX_SEND_CHARS, MAX_SEND_FILES,
            PAGE_CALLS_PER_MINUTE, PAGE_QUERY, PAGE_SENDS_PER_MINUTE,
        },
        manifest::{Manifest, page_tool_declarations},
        requirements,
        schedules::ScheduleSummary,
        turn::{Report, TableInfo},
    },
    auth::Principal,
    schema::{
        APP_CHANNEL_PREFIX, AppCall, AppCallOutcome, AppCaller, AppOrigin, SessionFileRecord,
        TopicId, VizierAttachment, VizierAttachmentContent, VizierChannelId, VizierRequest,
        VizierRequestContent, VizierResponseContent, VizierSession,
    },
    transport::{SessionEvent, SessionFrame},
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

/// Who drove an app that has no driver now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct FormerDriver {
    pub name: String,
    /// The agent was deleted; otherwise the owner may no longer use it.
    pub deleted: bool,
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
    /// The size of the app's database file.
    pub database_bytes: u64,
    /// Set when the app has no driver and had one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub former_driver: Option<FormerDriver>,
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
    /// What the person calls it.
    #[serde(default)]
    pub name: String,
    /// A line-icon name; without one the app shows its name's first letter.
    #[serde(default)]
    pub icon: Option<String>,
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
    /// What the person calls the app.
    #[serde(default)]
    pub name: String,
    /// A line-icon name; without one the app shows its name's first letter.
    #[serde(default)]
    pub icon: Option<String>,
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

pub use crate::apps::schedules::ScheduleSummary as AppScheduleSummary;
pub use crate::apps::turn::TableInfo as AppTableInfo;

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AppFunctionRequest {
    /// The function's arguments.
    #[serde(default)]
    pub input: Value,
}

/// How a call from the app's page ended. Everything short of an output says why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum AppFunctionResult {
    Ok { output: Value },
    /// The running version doesn't list it for the page.
    NotCallable { reason: String },
    /// The driver lacks something it needs, or isn't running.
    Unavailable { reason: String },
    NoDriver { reason: String },
    RateLimited { reason: String },
    Error { reason: String },
}

/// An agent the owner may make the driver, held against what the app needs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct DriverOption {
    pub agent_id: String,
    pub name: String,
    /// It drives the app now.
    pub current: bool,
    pub report: Report,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SetAppDriverRequest {
    /// The agent to drive the app, or `null` for none.
    #[serde(deserialize_with = "Option::deserialize")]
    pub agent_id: Option<String>,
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

/// What `driver` lacks for the app's running version; ready when there is nothing to check.
async fn report_of(s: &Services, app: &AppRecord, driver: &str) -> Result<Report, ServiceError> {
    let manifest = apps(s)?
        .manifest(app, app.current_version)
        .await
        .map_err(internal)?
        .unwrap_or_else(Manifest::draft);
    Ok(requirements::reports(s.deps(), &manifest, &[driver.to_string()])
        .await
        .pop()
        .unwrap_or_default())
}

async fn summary(s: &Services, app: &AppRecord, report: Option<&Report>) -> AppSummary {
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
        status: match (&driver, report) {
            (None, _) => AppStatus::NoDriver,
            (Some(_), Some(report)) if !report.ready => AppStatus::Missing,
            (Some(_), _) => AppStatus::Ready,
        },
        driver,
        badge: app.badge,
        locked: app.locked,
        created_at: app.created_at,
        updated_at: app.updated_at,
    }
}

/// The driver an app with none had: a deleted one, or one the owner may no longer use.
async fn former_driver(s: &Services, app: &AppRecord) -> Result<Option<FormerDriver>, ServiceError> {
    let storage = &s.deps().storage;
    if let Some(agent_id) = &app.driver_agent_id {
        let name = match storage.get_agent(agent_id).await.map_err(internal)? {
            Some(config) => config.name,
            None => agent_id.clone(),
        };
        return Ok(Some(FormerDriver { name, deleted: false }));
    }
    Ok(storage
        .lost_app_driver(&app.id)
        .await
        .map_err(internal)?
        .map(|(_, name)| FormerDriver { name, deleted: true }))
}

async fn detail(s: &Services, app_id: &str) -> Result<AppDetail, ServiceError> {
    let apps = apps(s)?;
    let app = apps.get(app_id).await.map_err(internal)?.ok_or_else(not_found)?;
    let manifest = apps
        .manifest(&app, app.current_version)
        .await
        .map_err(internal)?
        .unwrap_or_else(Manifest::draft);
    let driver = usable_driver(&s.deps().storage, &app).await;
    let report = match &driver {
        Some(driver) => report_of(s, &app, driver).await?,
        None => Report::default(),
    };
    let former_driver = match driver {
        Some(_) => None,
        None => former_driver(s, &app).await?,
    };
    Ok(AppDetail {
        former_driver,
        database_bytes: apps.database(&app.id).map_err(internal)?.size(),
        summary: summary(s, &app, Some(&report)).await,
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
        report,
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
        let report = match usable_driver(&s.deps().storage, record).await {
            Some(driver) => Some(report_of(s, record, &driver).await?),
            None => None,
        };
        out.push(summary(s, record, report.as_ref()).await);
    }
    Ok(out)
}

pub async fn get(s: &Services, who: &Principal, app_id: &str) -> Result<AppDetail, ServiceError> {
    own(s, who, app_id).await?;
    detail(s, app_id).await
}

/// The agents the caller may chat with, so may make an app's driver: `(id, name)` by name.
async fn drivable(s: &Services, who: &Principal) -> Result<Vec<(String, String)>, ServiceError> {
    let mut agents: Vec<(String, String)> = s
        .deps()
        .storage
        .list_agents()
        .await
        .map_err(internal)?
        .into_iter()
        .filter(|(_, config)| can_view_agent(who, config))
        .map(|(id, config)| (id, config.name))
        .collect();
    agents.sort_by(|a, b| a.1.cmp(&b.1));
    Ok(agents)
}

/// The agent a new app is driven by when none is named: the one the person chatted with most
/// recently that they may still use, else the first by name.
async fn default_driver(s: &Services, who: &Principal) -> Result<Option<String>, ServiceError> {
    let storage = &s.deps().storage;
    let agents = drivable(s, who).await?;
    let recent = storage
        .agents_by_last_chat(&who.username)
        .await
        .map_err(internal)?;
    Ok(recent
        .into_iter()
        .find(|id| agents.iter().any(|(agent, _)| agent == id))
        .or_else(|| agents.first().map(|(id, _)| id.clone())))
}

/// Every agent the caller may make the driver, each with what it lacks for the app (FR-024):
/// the current one first, then those that are ready, then the rest, each by name.
pub async fn drivers(
    s: &Services,
    who: &Principal,
    app_id: &str,
) -> Result<Vec<DriverOption>, ServiceError> {
    let (apps, app) = own(s, who, app_id).await?;
    let manifest = apps
        .manifest(&app, app.current_version)
        .await
        .map_err(internal)?
        .unwrap_or_else(Manifest::draft);
    let agents = drivable(s, who).await?;
    let ids: Vec<String> = agents.iter().map(|(id, _)| id.clone()).collect();
    let reports = requirements::reports(s.deps(), &manifest, &ids).await;
    let mut options: Vec<DriverOption> = agents
        .into_iter()
        .zip(reports)
        .map(|((agent_id, name), report)| DriverOption {
            current: app.driver_agent_id.as_deref() == Some(agent_id.as_str()),
            agent_id,
            name,
            report,
        })
        .collect();
    // A stable sort, so each group stays by name.
    options.sort_by_key(|option| (!option.current, !option.report.ready));
    Ok(options)
}

/// Make another agent the driver, or none (FR-025).
pub async fn set_driver(
    s: &Services,
    who: &Principal,
    app_id: &str,
    request: SetAppDriverRequest,
) -> Result<AppDetail, ServiceError> {
    let (apps, _) = own(s, who, app_id).await?;
    if let Some(agent_id) = &request.agent_id {
        super::topics::authorize_view(s, who, agent_id).await?;
    }
    if !apps
        .set_driver(app_id, request.agent_id.as_deref())
        .await
        .map_err(internal)?
    {
        return Err(not_found());
    }
    detail(s, app_id).await
}

/// A call from the app's page: no model is involved (FR-028). Who may ask is decided here; the
/// function runs in the driver's host.
pub async fn call_function(
    s: &Services,
    who: &Principal,
    app_id: &str,
    function: &str,
    request: AppFunctionRequest,
) -> Result<AppFunctionResult, ServiceError> {
    let (apps, app) = own(s, who, app_id).await?;
    if request.input.to_string().len() > MAX_CALL_INPUT_BYTES {
        return Err(ServiceError::invalid("the input is too large"));
    }
    let manifest = apps
        .manifest(&app, app.current_version)
        .await
        .map_err(internal)?
        .unwrap_or_else(Manifest::draft);
    if manifest.function(function).is_none() {
        return Err(ServiceError::NotFound("function not found".into()));
    }
    let Some(driver) = usable_driver(&s.deps().storage, &app).await else {
        return Ok(AppFunctionResult::NoDriver {
            reason: "the app has no driver".into(),
        });
    };
    if !manifest.page_callable.iter().any(|name| name == function) {
        return Ok(AppFunctionResult::NotCallable {
            reason: format!("{function} is not a function the page may call"),
        });
    }
    if let Some(reason) = report_of(s, &app, &driver).await?.unavailable(function) {
        return Ok(AppFunctionResult::Unavailable { reason });
    }
    if !apps.page_calls.check(&app.id) {
        return Ok(AppFunctionResult::RateLimited {
            reason: format!("the page may call {PAGE_CALLS_PER_MINUTE} functions a minute"),
        });
    }
    let timeout = match s.deps().storage.get_agent(&driver).await.map_err(internal)? {
        Some(config) => (*config.tools.timeout).min(MAX_CALL_WAIT),
        None => MAX_CALL_WAIT,
    };
    let call = AppCall {
        app_id: app.id.clone(),
        version: app.current_version,
        function: function.to_string(),
        input: request.input,
        caller: AppCaller::Page {
            user_id: who.user_id.clone(),
        },
        deadline_ms: timeout.as_millis() as u64,
    };
    Ok(match s.deps().agents.app_function(&driver, call).await {
        Ok(outcome) => outcome.into(),
        Err(e) if AgentUnavailable::parse(&e.0).is_some() => AppFunctionResult::Unavailable {
            reason: "the driver isn't running".into(),
        },
        Err(e) => return Err(internal(e)),
    })
}

impl From<AppCallOutcome> for AppFunctionResult {
    fn from(outcome: AppCallOutcome) -> Self {
        match outcome {
            AppCallOutcome::Ok { output } => Self::Ok { output },
            AppCallOutcome::Refused { status, reason } if status == "unavailable" => {
                Self::Unavailable { reason }
            }
            AppCallOutcome::Refused { reason, .. } => Self::Error { reason },
            AppCallOutcome::Failed { report } => Self::Error {
                reason: report["error"]["message"]
                    .as_str()
                    .unwrap_or("the function failed")
                    .to_string(),
            },
        }
    }
}

/// A message the app's page sends to its own chat.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AppChatRequest {
    pub text: String,
    /// Files to attach: uploads of the conversation, or files of the app.
    #[serde(default)]
    pub files: Vec<String>,
    /// The conversation; the app's open one when left out.
    #[serde(default)]
    pub topic: Option<String>,
    /// When the person pressed or typed what sends it, in epoch milliseconds.
    pub gesture_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AppChatSent {
    pub topic: String,
}

/// A file of the app, or an upload of the open conversation, as the page sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AppFileEntry {
    pub id: String,
    pub name: String,
    pub media_type: String,
    pub size: u64,
    /// `app`, or `conversation`.
    pub scope: String,
}

/// A file with its bytes, in base64.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AppFileContent {
    pub name: String,
    pub media_type: String,
    pub content: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AppFileUpload {
    pub name: String,
    /// The bytes, in base64.
    pub content: String,
    /// `app` (the default) keeps it with the app; `conversation` adds it to a conversation.
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default)]
    pub topic: Option<String>,
}

fn entry_of(file: AppFile) -> AppFileEntry {
    AppFileEntry {
        id: file.id,
        name: file.name,
        media_type: file.media_type,
        size: file.size,
        scope: "app".into(),
    }
}

fn upload_entry(record: SessionFileRecord) -> AppFileEntry {
    AppFileEntry {
        id: record.file_id,
        name: record.filename,
        media_type: record.mime_type,
        size: record.size,
        scope: "conversation".into(),
    }
}

fn refused_file(refusal: FileRefusal) -> ServiceError {
    ServiceError::Unprocessable {
        code: refusal.status().into(),
        message: refusal.reason(),
        data: Value::Null,
    }
}

fn no_driver() -> ServiceError {
    ServiceError::Conflict {
        message: "the app has no driver".into(),
        code: Some("no_driver".into()),
        data: None,
    }
}

/// The app's conversation `topic` (the open one when left out) under its driver.
async fn conversation(
    s: &Services,
    who: &Principal,
    app: &AppRecord,
    topic: Option<String>,
) -> Result<VizierSession, ServiceError> {
    let driver = usable_driver(&s.deps().storage, app)
        .await
        .ok_or_else(no_driver)?;
    let topic = topic.unwrap_or_else(|| app.last_topic.clone());
    if topic.is_empty() || topic.len() > 128 || topic.contains("__") {
        return Err(ServiceError::invalid("topic is not a conversation id"));
    }
    Ok(VizierSession(
        driver,
        VizierChannelId::App(who.username.clone(), app.id.clone()),
        Some(topic),
    ))
}

/// The app's files, then the uploads of conversation `topic`.
pub async fn files(
    s: &Services,
    who: &Principal,
    app_id: &str,
    topic: Option<String>,
) -> Result<Vec<AppFileEntry>, ServiceError> {
    let (apps, app) = own(s, who, app_id).await?;
    let mut entries: Vec<AppFileEntry> = apps
        .files(app_id)
        .await
        .map_err(internal)?
        .into_iter()
        .map(entry_of)
        .collect();
    // Without a driver there is no conversation to list.
    if let Ok(session) = conversation(s, who, &app, topic).await {
        let uploads = crate::apps::files::uploads(&s.deps().storage, &session)
            .await
            .map_err(internal)?;
        entries.extend(uploads.into_iter().map(upload_entry));
    }
    Ok(entries)
}

/// Add a file from the page, to the app or to a conversation of it.
pub async fn add_file(
    s: &Services,
    who: &Principal,
    app_id: &str,
    upload: AppFileUpload,
) -> Result<AppFileEntry, ServiceError> {
    let (apps, app) = own(s, who, app_id).await?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(upload.content.as_bytes())
        .map_err(|e| ServiceError::invalid(format!("the content is not base64: {e}")))?;
    match upload.to.as_deref() {
        None | Some("app") => apps
            .add_file(app_id, &upload.name, bytes, "upload")
            .await
            .map_err(internal)?
            .map(entry_of)
            .map_err(refused_file),
        Some("conversation") => {
            let session = conversation(s, who, &app, upload.topic).await?;
            if bytes.is_empty() {
                return Err(refused_file(FileRefusal::Empty));
            }
            if bytes.len() as u64 > MAX_APP_FILE_BYTES {
                return Err(refused_file(FileRefusal::TooLarge {
                    size: bytes.len() as u64,
                    limit: MAX_APP_FILE_BYTES,
                }));
            }
            apps.add_upload(&session, &upload.name, bytes)
                .await
                .map(upload_entry)
                .map_err(internal)
        }
        Some(other) => Err(ServiceError::invalid(format!(
            "to is app or conversation, not {other}"
        ))),
    }
}

/// One of the app's own files with its bytes.
pub async fn file(
    s: &Services,
    who: &Principal,
    app_id: &str,
    file_id: &str,
) -> Result<AppFileContent, ServiceError> {
    let (apps, _) = own(s, who, app_id).await?;
    let (file, bytes) = apps
        .file(app_id, file_id)
        .await
        .map_err(internal)?
        .ok_or_else(|| ServiceError::NotFound("file not found".into()))?;
    Ok(AppFileContent {
        name: file.name,
        media_type: file.media_type,
        content: base64::engine::general_purpose::STANDARD.encode(bytes),
    })
}

/// Keep an upload of a conversation with the app.
pub async fn keep_file(
    s: &Services,
    who: &Principal,
    app_id: &str,
    file_id: &str,
    topic: Option<String>,
) -> Result<AppFileEntry, ServiceError> {
    let (apps, app) = own(s, who, app_id).await?;
    let session = conversation(s, who, &app, topic).await?;
    let upload = crate::apps::files::uploads(&s.deps().storage, &session)
        .await
        .map_err(internal)?
        .into_iter()
        .find(|record| record.file_id == file_id)
        .ok_or_else(|| ServiceError::NotFound("file not found".into()))?;
    let (_, bytes) = apps
        .file_manager()
        .get(&upload.file_id)
        .await
        .map_err(internal)?;
    apps.add_file(app_id, &upload.filename, bytes, "conversation")
        .await
        .map_err(internal)?
        .map(entry_of)
        .map_err(refused_file)
}

/// Copy an app file into a conversation of the app.
pub async fn share_file(
    s: &Services,
    who: &Principal,
    app_id: &str,
    file_id: &str,
    topic: Option<String>,
) -> Result<AppFileEntry, ServiceError> {
    let (apps, app) = own(s, who, app_id).await?;
    let session = conversation(s, who, &app, topic).await?;
    apps.share_file(app_id, file_id, &session)
        .await
        .map_err(internal)?
        .map(upload_entry)
        .ok_or_else(|| ServiceError::NotFound("file not found".into()))
}

/// Send a message from the app's page to its own chat, as the person's, marked as from the app
/// (FR-021a): only right after their press or key, and only so often.
pub async fn send_chat(
    s: &Services,
    who: &Principal,
    app_id: &str,
    request: AppChatRequest,
) -> Result<AppChatSent, ServiceError> {
    let (apps, app) = own(s, who, app_id).await?;
    let text = request.text.trim().to_string();
    if text.is_empty() || text.chars().count() > MAX_SEND_CHARS {
        return Err(ServiceError::invalid(format!(
            "a message holds 1 to {MAX_SEND_CHARS} characters"
        )));
    }
    if request.files.len() > MAX_SEND_FILES {
        return Err(ServiceError::invalid(format!(
            "a message carries at most {MAX_SEND_FILES} files"
        )));
    }
    let session = conversation(s, who, &app, request.topic).await?;
    let age = crate::time::now().timestamp_millis() - request.gesture_at_ms;
    // A little ahead is a clock read a moment apart.
    if !(-2_000..=GESTURE_WINDOW.as_millis() as i64).contains(&age) {
        return Err(ServiceError::Unprocessable {
            code: "no_gesture".into(),
            message: "a page may send only right after your press or key".into(),
            data: Value::Null,
        });
    }
    let uploads = crate::apps::files::uploads(&s.deps().storage, &session)
        .await
        .map_err(internal)?;
    let mut chosen = vec![];
    for id in &request.files {
        match uploads.iter().find(|record| record.file_id == *id) {
            Some(record) => chosen.push(record.clone()),
            None => {
                let shared = apps
                    .share_file(app_id, id, &session)
                    .await
                    .map_err(internal)?
                    .ok_or_else(|| ServiceError::NotFound("file not found".into()))?;
                chosen.push(shared);
            }
        }
    }
    if !apps.page_sends.check(app_id) {
        return Err(ServiceError::RateLimited(format!(
            "the page may send {PAGE_SENDS_PER_MINUTE} messages a minute"
        )));
    }
    // The page's tools, as a typed message has them (FR-033), answered by the tab that has the
    // conversation open (the latest, if there are several).
    let client = match apps.latest_tab(&session) {
        Some(connection) => {
            let manifest = apps.manifest(&app, app.current_version).await.map_err(internal)?;
            let held = manifest.map(|manifest| manifest.tools).unwrap_or_default();
            let (tools, categories) = page_tool_declarations(&held);
            (!tools.is_empty())
                .then(|| s.deps().client_connections.bind(&connection, tools, categories))
        }
        None => None,
    };
    let message = VizierRequest {
        client,
        timestamp: crate::time::now(),
        user: who.username.clone(),
        content: VizierRequestContent::Chat(text),
        metadata: serde_json::json!({}),
        attachments: chosen
            .into_iter()
            .map(|record| VizierAttachment {
                content: VizierAttachmentContent::Local(format!("/api/v1/files/{}", record.file_id)),
                filename: record.filename,
            })
            .collect(),
        app_origin: Some(AppOrigin {
            app_id: app.id.clone(),
            version: app.current_version,
        }),
        ..Default::default()
    };
    let transport = s.deps().transport.clone();
    let (reply, frames) = transport.reply_channel().await.map_err(internal)?;
    transport
        .send_request(session.clone(), message, Some(reply))
        .await
        .map_err(internal)?;
    let topic = session.2.clone().unwrap_or_default();
    // The turn's frames go to every socket on the conversation, as a typed message's do.
    tokio::spawn(async move {
        while let Ok(response) = frames.recv_async().await {
            if matches!(response.content, VizierResponseContent::Steered) {
                continue;
            }
            transport.publish_session_event(SessionEvent {
                session: session.clone(),
                frame: SessionFrame::Response(response),
            });
        }
    });
    Ok(AppChatSent { topic })
}

/// The app database's tables and their row counts (FR-018b).
pub async fn tables(
    s: &Services,
    who: &Principal,
    app_id: &str,
) -> Result<Vec<TableInfo>, ServiceError> {
    let (apps, _) = own(s, who, app_id).await?;
    apps.tables(app_id).await.map_err(internal)
}

/// The whole app database, with the name to save it under.
pub async fn database_file(
    s: &Services,
    who: &Principal,
    app_id: &str,
) -> Result<(String, Vec<u8>), ServiceError> {
    let (apps, app) = own(s, who, app_id).await?;
    let bytes = apps.snapshot(app_id).await.map_err(internal)?;
    let name: String = app
        .name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .collect();
    let name = name.trim();
    let name = if name.is_empty() { "app" } else { name };
    Ok((format!("{name}.sqlite"), bytes))
}

/// The app's schedules, with their last runs and any open failure.
pub async fn schedules(
    s: &Services,
    who: &Principal,
    app_id: &str,
) -> Result<Vec<ScheduleSummary>, ServiceError> {
    own(s, who, app_id).await?;
    crate::apps::schedules::summaries(&s.deps().storage, app_id, 10)
        .await
        .map_err(internal)
}

/// A new draft app, with its first conversation (FR-003a).
pub async fn create(
    s: &Services,
    who: &Principal,
    request: CreateAppRequest,
) -> Result<AppDetail, ServiceError> {
    let apps = apps(s)?;
    let (name, icon) = new_details(request.name, request.icon)?;
    let driver = match request.driver {
        Some(driver) => {
            super::topics::authorize_view(s, who, &driver).await?;
            Some(driver)
        }
        None => default_driver(s, who).await?,
    };
    let app = apps
        .create_draft(&who.user_id, driver.as_deref(), &name, icon.as_deref())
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
    let (name, icon) = new_details(request.name, request.icon)?;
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
        .create_draft(&who.user_id, Some(&page.agent_id), &name, icon.as_deref())
        .await
        .map_err(internal)?;
    let mut manifest = Manifest::draft();
    manifest.name = name.clone();
    let saved = apps
        .save(
            &app.id,
            Change {
                expected_latest: 0,
                page: html,
                manifest,
                details: AppDetails {
                    name: Some(name),
                    icon,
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

/// The name and icon a person gives a new app: a name is required, an icon is not.
fn new_details(name: String, icon: Option<String>) -> Result<(String, Option<String>), ServiceError> {
    let name = checked(Some(name), "the name", MAX_NAME_CHARS, true)?.unwrap_or_default();
    let icon = checked(icon, "the icon", MAX_ICON_BYTES, false)?.filter(|icon| !icon.is_empty());
    Ok((name, icon))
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

/// Remove the app.
pub async fn delete(s: &Services, who: &Principal, app_id: &str) -> Result<(), ServiceError> {
    let (apps, _) = own(s, who, app_id).await?;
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
