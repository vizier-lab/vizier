//! The `/apps` requests of the window, answered from this machine whatever account is active.
//! Replies keep the API's envelope, so the WebUI reads them like any other.

use anyhow::Result;
use base64::Engine as _;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    bundle::{self, BundleError},
    database::{AppDatabase, QueryMode, StateSaved},
    frame::ABILITIES,
    limits::{MAX_DESCRIPTION_CHARS, MAX_ICON_BYTES, MAX_NAME_CHARS, MAX_PICTURE_BYTES, PAGE_QUERY},
    manifest::Manifest,
    store::{AppRecord, AppStore, AppTopic, Change, Saved},
    testrun::{Opened, TEST_VERSION},
};
use crate::ipc::ApiReply;

/// The most versions one page of the history returns.
const MAX_VERSIONS: usize = 100;
/// The most values of page state one app keeps, in bytes.
const MAX_STATE_BYTES: usize = 256 * 1024;

/// An agent of the active account the person may chat with: `(id, name)`.
pub type Agents = Vec<(String, String)>;

/// What a route changed, for the window to read again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changed {
    pub app_id: String,
    pub what: &'static str,
}

/// A reply and what it changed.
#[derive(Debug)]
pub struct Answer {
    pub reply: ApiReply,
    pub changed: Option<Changed>,
}

/// Whether `path` (with its query) is the apps' to answer.
pub fn is_apps_path(path: &str) -> bool {
    let path = path.split('?').next().unwrap_or_default();
    path == "/apps" || path.starts_with("/apps/")
}

enum Fail {
    NotFound(&'static str),
    Invalid(String),
    Refused { status: u16, code: String, message: String },
    Internal(anyhow::Error),
}

impl<E: Into<anyhow::Error>> From<E> for Fail {
    fn from(error: E) -> Self {
        Self::Internal(error.into())
    }
}

type Reply = Result<(Value, Option<Changed>), Fail>;

fn refused(status: u16, code: &str, message: impl Into<String>) -> Fail {
    Fail::Refused {
        status,
        code: code.into(),
        message: message.into(),
    }
}

fn envelope(status: u16, message: Option<String>, data: Value) -> ApiReply {
    ApiReply {
        status,
        body: json!({ "status": status, "message": message, "data": data }),
    }
}

fn query_value(path: &str, key: &str) -> Option<String> {
    let query = path.split_once('?')?.1;
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
}

fn input<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<T, Fail> {
    serde_json::from_slice(body).map_err(|e| Fail::Invalid(format!("the request is not readable: {e}")))
}

/// A picture the window sent, once it is a PNG of a size an app keeps.
fn png(base64: &str) -> Result<Vec<u8>, Fail> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(base64.as_bytes())
        .map_err(|e| Fail::Invalid(format!("the picture is not base64: {e}")))?;
    if bytes.len() as u64 > MAX_PICTURE_BYTES {
        return Err(refused(422, "too_large", "the picture is larger than 1 MiB"));
    }
    if !bundle::is_png(&bytes) {
        return Err(Fail::Invalid("the picture is not a PNG".into()));
    }
    Ok(bytes)
}

fn checked(value: &str, what: &str, max: usize, required: bool) -> Result<String, Fail> {
    let value = value.trim();
    if value.chars().count() > max || (required && value.is_empty()) {
        let least = if required { "1 to " } else { "" };
        return Err(Fail::Invalid(format!("{what} must be {least}at most {max} characters")));
    }
    Ok(value.to_string())
}

#[derive(Deserialize)]
struct NewApp {
    #[serde(default)]
    driver: Option<String>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    icon: Option<String>,
}

/// A page drawn in a conversation, which the window read from the active account.
#[derive(Deserialize)]
struct FromPage {
    agent_id: String,
    html: String,
    #[serde(default)]
    state: Option<Value>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    icon: Option<String>,
    /// A PNG in base64, shown instead of the icon.
    #[serde(default)]
    picture: Option<String>,
}

#[derive(Deserialize)]
struct Update {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    icon: Option<String>,
    /// A PNG in base64; empty drops the picture.
    #[serde(default)]
    picture: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    locked: Option<bool>,
    /// The conversation the app reopens on, and its agent.
    #[serde(default)]
    last_topic: Option<String>,
    #[serde(default)]
    agent_id: Option<String>,
}

#[derive(Deserialize)]
struct Duplicate {
    name: String,
    /// Whether the rows and kept files go along.
    data: bool,
}

#[derive(Deserialize)]
struct Driver {
    agent_id: Option<String>,
}

#[derive(Deserialize)]
struct Query {
    sql: String,
    #[serde(default)]
    params: Vec<Value>,
    #[serde(default)]
    mode: Option<String>,
}

#[derive(Deserialize)]
struct Upload {
    name: String,
    /// The bytes, in base64.
    content: String,
    /// `upload` (added from the page) or `conversation` (kept from a chat).
    #[serde(default)]
    origin: Option<String>,
}

#[derive(Deserialize)]
struct SaveState {
    value: Value,
}

#[derive(Deserialize)]
struct Current {
    version: u32,
}

/// The window's request to the apps of one account.
pub struct Routes<'a> {
    pub store: &'a AppStore,
    pub frames: &'a super::frame::AppFrames,
    /// `None` when the account can't be asked: apps still open and work, drivers keep their ids.
    pub agents: Option<&'a Agents>,
}

impl Routes<'_> {
    pub fn handle(&self, method: &str, path: &str, body: &[u8]) -> Answer {
        match self.route(method, path, body) {
            Ok((data, changed)) => Answer {
                reply: envelope(200, None, data),
                changed,
            },
            Err(fail) => {
                let reply = match fail {
                    Fail::NotFound(what) => envelope(404, Some(format!("{what} not found")), Value::Null),
                    Fail::Invalid(message) => envelope(400, Some(message), Value::Null),
                    Fail::Refused { status, code, message } => {
                        let mut reply = envelope(status, Some(message), Value::Null);
                        reply.body["code"] = json!(code);
                        reply
                    }
                    Fail::Internal(e) => {
                        tracing::error!("an apps request failed: {e:#}");
                        envelope(500, Some(e.to_string()), Value::Null)
                    }
                };
                Answer { reply, changed: None }
            }
        }
    }

    fn route(&self, method: &str, path: &str, body: &[u8]) -> Reply {
        let bare = path.split('?').next().unwrap_or_default();
        let parts: Vec<&str> = bare.split('/').filter(|p| !p.is_empty()).collect();
        let method = method.to_ascii_uppercase();
        match (method.as_str(), parts.as_slice()) {
            ("GET", ["apps"]) => {
                let apps = self.store.list()?;
                Ok((Value::Array(apps.iter().map(|app| self.summary(app)).collect()), None))
            }
            ("POST", ["apps"]) => self.create(input(body)?),
            ("POST", ["apps", "from-page"]) => self.add_to_rail(input(body)?),
            // How this computer's rail arranges the apps.
            ("GET", ["apps", "rail"]) => Ok((self.store.rail()?.unwrap_or(Value::Null), None)),
            ("PUT", ["apps", "rail"]) => {
                let entries: Value = input(body)?;
                if !entries.is_array() {
                    return Err(Fail::Invalid("the arrangement is a list".into()));
                }
                self.store.save_rail(&entries)?;
                Ok((entries, None))
            }
            ("GET", ["apps", id]) => Ok((self.detail(&self.own(id)?)?, None)),
            ("GET", ["apps", id, "export", "summary"]) => {
                self.own(id)?;
                match self.store.export_summary(id) {
                    Ok(summary) => Ok((serde_json::to_value(summary)?, None)),
                    Err(BundleError::Refused(why)) => Err(refused(422, "not_saved", why)),
                    Err(BundleError::Other(e)) => Err(Fail::Internal(e)),
                }
            }
            ("PATCH", ["apps", id]) => self.update(id, input(body)?),
            ("POST", ["apps", id, "duplicate"]) => self.duplicate(id, input(body)?),
            ("DELETE", ["apps", id]) => {
                if !self.store.remove(id)? {
                    return Err(Fail::NotFound("app"));
                }
                Ok((json!("removed"), changed(id, "removed")))
            }
            ("GET", ["apps", id, "removed"]) => match self.store.removed_name(id)? {
                Some(name) => Ok((json!({ "name": name }), None)),
                None => Err(Fail::NotFound("app")),
            },
            ("GET", ["apps", id, "drivers"]) => {
                let app = self.own(id)?;
                let options = self.agents.map(Vec::as_slice).unwrap_or_default();
                Ok((
                    options
                        .iter()
                        .map(|(agent, name)| {
                            json!({ "agent_id": agent, "name": name, "current": app.driver.as_ref() == Some(agent) })
                        })
                        .collect(),
                    None,
                ))
            }
            ("PUT", ["apps", id, "driver"]) => {
                let Driver { agent_id } = input(body)?;
                if let Some(agent) = &agent_id {
                    self.may_drive(agent)?;
                }
                let app = self
                    .store
                    .update(id, |app| app.driver = agent_id.clone())?
                    .ok_or(Fail::NotFound("app"))?;
                Ok((self.detail(&app)?, changed(id, "driver")))
            }
            ("GET", ["apps", id, "db", "tables"]) => {
                self.own(id)?;
                Ok((serde_json::to_value(self.store.database(id)?.tables()?)?, None))
            }
            ("POST", ["apps", id, "db", "query"]) => self.query(id, input(body)?),
            ("PUT", ["apps", id, "state"]) => {
                self.own(id)?;
                let SaveState { value } = input(body)?;
                if value.to_string().len() > MAX_STATE_BYTES {
                    return Err(refused(422, "too_large", "the state is too large"));
                }
                match self.store.database(id)?.save_state(&value, None)? {
                    StateSaved::Saved(seq) => Ok((json!({ "seq": seq }), changed(id, "state"))),
                    StateSaved::Stale(seq) => Err(refused(409, "stale", format!("saved meanwhile, at {seq}"))),
                }
            }
            ("GET", ["apps", id, "files"]) => {
                self.own(id)?;
                Ok((self.store.database(id)?.files()?.into_iter().map(entry).collect(), None))
            }
            ("POST", ["apps", id, "files"]) => self.add_file(id, input(body)?),
            ("GET", ["apps", id, "files", file]) => {
                self.own(id)?;
                let record = self.store.database(id)?.files()?.into_iter().find(|f| f.id == *file);
                let record = record.ok_or(Fail::NotFound("file"))?;
                let bytes = self.store.file_bytes(id, file)?.ok_or(Fail::NotFound("file"))?;
                let content = base64::engine::general_purpose::STANDARD.encode(bytes);
                Ok((json!({ "name": record.name, "media_type": record.media_type, "content": content }), None))
            }
            ("GET", ["apps", id, "versions"]) => {
                let app = self.own(id)?;
                let below = query_value(path, "before").and_then(|b| b.parse().ok()).unwrap_or(u32::MAX);
                let mut versions = vec![];
                for n in (1..=app.latest_version.min(below.saturating_sub(1))).rev().take(MAX_VERSIONS) {
                    if let Some(v) = self.store.version(id, n)? {
                        versions.push(json!({
                            "version": v.version,
                            "summary": v.summary,
                            "base_version": v.base_version,
                            "size": v.page_size,
                            "created_at": v.saved_at,
                            "current": v.version == app.current_version,
                        }));
                    }
                }
                Ok((Value::Array(versions), None))
            }
            ("POST", ["apps", id, "current"]) => {
                self.own(id)?;
                let Current { version } = input(body)?;
                if !self.store.run_version(id, version)? {
                    return Err(Fail::NotFound("version"));
                }
                Ok((self.detail(&self.own(id)?)?, changed(id, "version")))
            }
            ("GET", ["apps", id, "frame-ticket"]) => {
                let app = self.own(id)?;
                let version = query_value(path, "version").and_then(|v| v.parse().ok()).unwrap_or(app.current_version);
                if version == 0 || version > app.latest_version {
                    return Err(Fail::NotFound("version"));
                }
                let (ticket, expires_at) = self.frames.mint(id, version);
                // The trailing slash makes the page's relative imports resolve beside it.
                Ok((json!({ "path": format!("/ui-frames/{ticket}/"), "expires_at": expires_at }), None))
            }
            ("POST", ["apps", id, "test"]) => {
                self.own(id)?;
                Ok((self.open_test(id)?, None))
            }
            ("DELETE", ["apps", id, "test"]) => {
                self.own(id)?;
                self.store.test_close(id)?;
                Ok((Value::Null, None))
            }
            ("POST", ["apps", id, "test", "db", "query"]) => self.test_query(id, input(body)?),
            _ => Err(Fail::NotFound("route")),
        }
    }

    fn open_test(&self, id: &str) -> Result<Value, Fail> {
        Ok(match self.store.test_open(id)? {
            Opened::Run(run) => {
                let (ticket, _) = self.frames.mint(id, TEST_VERSION);
                json!({ "path": format!("/ui-frames/{ticket}/"), "version": run.version, "staged": run.staged })
            }
            Opened::NoPage => return Err(refused(422, "page_required", "the app has no page to test yet")),
            Opened::MigrationFailed(why) => return Err(refused(422, "migration_failed", why)),
        })
    }

    /// The account's app, or the `404` every other id gets.
    fn own(&self, id: &str) -> Result<AppRecord, Fail> {
        self.store.get(id)?.ok_or(Fail::NotFound("app"))
    }

    fn may_drive(&self, agent_id: &str) -> Result<(), Fail> {
        match self.agents {
            Some(agents) if !agents.iter().any(|(id, _)| id == agent_id) => Err(Fail::NotFound("agent")),
            _ => Ok(()),
        }
    }

    /// The driver, unless the account can be asked and says it may no longer be used.
    fn driver(&self, app: &AppRecord) -> Option<Value> {
        let id = app.driver.as_ref()?;
        let name = match self.agents {
            Some(agents) => &agents.iter().find(|(agent, _)| agent == id)?.1,
            None => id,
        };
        Some(json!({ "agent_id": id, "name": name }))
    }

    /// The app's picture as the window shows it; a picture that can't be read is none.
    fn picture(&self, app: &AppRecord) -> Option<String> {
        let sha256 = app.picture.as_ref()?;
        let bytes = self.store.blob(&app.id, sha256).ok().flatten()?;
        Some(bundle::picture_url(&bytes))
    }

    fn summary(&self, app: &AppRecord) -> Value {
        let driver = self.driver(app);
        json!({
            "id": app.id,
            "name": app.name,
            "icon": app.icon,
            "picture": self.picture(app),
            "draft": app.current_version == 0,
            "status": if driver.is_some() { "ready" } else { "no_driver" },
            "driver": driver,
            "badge": app.badge,
            "locked": app.locked,
            "created_at": app.created_at,
            "updated_at": app.updated_at,
        })
    }

    fn detail(&self, app: &AppRecord) -> Result<Value, Fail> {
        let manifest = match self.store.version(&app.id, app.current_version)? {
            Some(version) => version.manifest,
            None => Manifest {
                name: app.name.clone(),
                ..Manifest::draft()
            },
        };
        let mut detail = self.summary(app);
        let extra = json!({
            "description": app.description,
            "current_version": app.current_version,
            "latest_version": app.latest_version,
            "locked_at": app.locked_at,
            "conversations": {
                "topics": app.topics,
                // The driver's own; another driver's conversations stay with that agent.
                "last_topic": app.topics.iter()
                    .find(|t| app.driver.as_ref() == Some(&t.agent_id))
                    .map(|t| t.topic_id.clone())
                    .unwrap_or_default(),
            },
            "abilities": ABILITIES,
            "manifest": manifest,
            "database_bytes": self.store.database(&app.id)?.size(),
        });
        if let (Some(detail), Value::Object(extra)) = (detail.as_object_mut(), extra) {
            detail.extend(extra);
        }
        Ok(detail)
    }

    fn details(name: &str, icon: Option<String>) -> Result<(String, Option<String>), Fail> {
        let name = checked(name, "the name", MAX_NAME_CHARS, true)?;
        let icon = match icon {
            Some(icon) => Some(checked(&icon, "the icon", MAX_ICON_BYTES, false)?).filter(|i| !i.is_empty()),
            None => None,
        };
        Ok((name, icon))
    }

    fn create(&self, request: NewApp) -> Reply {
        // Left unnamed, the driver suggests a name.
        let name = checked(&request.name, "the name", MAX_NAME_CHARS, false)?;
        let icon = match request.icon {
            Some(icon) => Some(checked(&icon, "the icon", MAX_ICON_BYTES, false)?).filter(|i| !i.is_empty()),
            None => None,
        };
        if let Some(driver) = &request.driver {
            self.may_drive(driver)?;
        }
        let driver = request.driver.or_else(|| Some(self.agents?.first()?.0.clone()));
        let app = self.store.create(&name, icon.as_deref(), driver.as_deref())?;
        Ok((self.detail(&app)?, changed(&app.id, "created")))
    }

    /// Add to rail: a page becomes an app's first version, with its saved state.
    fn add_to_rail(&self, request: FromPage) -> Reply {
        let (name, icon) = Self::details(&request.name, request.icon)?;
        let picture = request.picture.as_deref().filter(|p| !p.is_empty()).map(png).transpose()?;
        let icon = icon.filter(|_| picture.is_none());
        let app = self.store.create(&name, icon.as_deref(), Some(&request.agent_id))?;
        let saved = (|| -> Result<Saved> {
            let page_sha256 = self.store.put_blob(&app.id, request.html.as_bytes())?;
            let mut manifest = Manifest::draft();
            manifest.name = name.clone();
            manifest.icon = icon.clone();
            let saved = self.store.save(
                &app.id,
                Change {
                    expected_latest: 0,
                    page_sha256,
                    manifest,
                    refuse_if_locked: false,
                    summary: None,
                },
            )?;
            if let Some(bytes) = &picture {
                let sha256 = self.store.put_blob(&app.id, bytes)?;
                self.store.update(&app.id, |app| {
                    app.picture = Some(sha256);
                    app.icon_by_person = true;
                })?;
            }
            if let Some(state) = &request.state {
                self.store.database(&app.id)?.save_state(state, None)?;
            }
            Ok(saved)
        })();
        // Never leave half an app behind.
        match saved {
            Ok(Saved::Added { .. }) => {
                let app = self.own(&app.id)?;
                Ok((self.detail(&app)?, changed(&app.id, "created")))
            }
            other => {
                self.store.remove(&app.id)?;
                match other {
                    Ok(Saved::TooLarge { limit, .. }) => {
                        Err(refused(422, "too_large", format!("the page is larger than {limit} bytes")))
                    }
                    Ok(other) => Err(Fail::Internal(anyhow::anyhow!("the page could not be saved: {other:?}"))),
                    Err(e) => Err(e.into()),
                }
            }
        }
    }

    fn duplicate(&self, id: &str, request: Duplicate) -> Reply {
        self.own(id)?;
        let name = checked(&request.name, "the name", MAX_NAME_CHARS, true)?;
        match self.store.duplicate(id, &name, request.data) {
            Ok(app) => Ok((self.detail(&app)?, changed(&app.id, "created"))),
            Err(BundleError::Refused(why)) => Err(refused(422, "not_saved", why)),
            Err(BundleError::Other(e)) => Err(Fail::Internal(e)),
        }
    }

    /// The person's changes ignore the lock.
    fn update(&self, id: &str, request: Update) -> Reply {
        let app = self.own(id)?;
        let name = request.name.map(|n| checked(&n, "the name", MAX_NAME_CHARS, true)).transpose()?;
        let icon = request.icon.map(|i| checked(&i, "the icon", MAX_ICON_BYTES, false)).transpose()?;
        let description = request
            .description
            .map(|d| checked(&d, "the description", MAX_DESCRIPTION_CHARS, false))
            .transpose()?;
        // `Some(None)` drops the picture.
        let picture = request
            .picture
            .as_deref()
            .map(|p| (!p.is_empty()).then(|| png(p)).transpose())
            .transpose()?;
        if request.locked.is_some() && app.current_version == 0 {
            return Err(refused(422, "draft_cannot_lock", "a draft cannot be locked: it has no version yet"));
        }
        let topic = match (request.last_topic, request.agent_id.or(app.driver.clone())) {
            (None, _) => None,
            (Some(topic_id), Some(agent_id)) if !topic_id.is_empty() && topic_id.len() <= 128 && !topic_id.contains("__") => {
                Some(AppTopic { agent_id, topic_id })
            }
            _ => return Err(Fail::Invalid("last_topic is not a conversation of the app".into())),
        };
        // What the person chose also beats what the driver had staged before.
        let _staging = self.store.staging_guard();
        if (name.is_some() || icon.is_some() || picture.is_some())
            && let Some(mut staged) = self.store.staged(id)?
        {
            if name.is_some() {
                staged.details.name = None;
            }
            if icon.is_some() || picture.is_some() {
                staged.details.icon = None;
            }
            self.store.put_staged(id, &staged)?;
        }
        let picture = match picture {
            Some(Some(bytes)) => Some(Some(self.store.put_blob(id, &bytes)?)),
            Some(None) => Some(None),
            None => None,
        };
        let app = self
            .store
            .update(id, |app| {
                if let Some(name) = name {
                    app.name = name;
                    app.name_by_person = true;
                }
                if let Some(icon) = icon {
                    app.icon = Some(icon).filter(|i| !i.is_empty());
                    app.icon_by_person = true;
                    app.picture = None;
                }
                if let Some(picture) = picture {
                    if picture.is_some() {
                        app.icon = None;
                    }
                    app.picture = picture;
                    app.icon_by_person = true;
                }
                if let Some(description) = description {
                    app.description = description;
                }
                if let Some(locked) = request.locked {
                    app.locked = locked;
                    app.locked_at = locked.then(super::epoch_millis);
                }
                if let Some(topic) = topic {
                    app.topics.retain(|t| *t != topic);
                    app.topics.insert(0, topic);
                }
            })?
            .ok_or(Fail::NotFound("app"))?;
        Ok((self.detail(&app)?, changed(id, "details")))
    }

    fn query(&self, id: &str, request: Query) -> Reply {
        self.own(id)?;
        let (data, wrote) = run_query(&self.store.database(id)?, request)?;
        Ok((data, wrote.then(|| changed(id, "data")).flatten()))
    }

    /// A query of a test run's copy, which changes nothing anyone else reads.
    fn test_query(&self, id: &str, request: Query) -> Reply {
        self.own(id)?;
        let database = self.store.test_database(id)?.ok_or(Fail::NotFound("test run"))?;
        Ok((run_query(&database, request)?.0, None))
    }

    fn add_file(&self, id: &str, upload: Upload) -> Reply {
        self.own(id)?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(upload.content.as_bytes())
            .map_err(|e| Fail::Invalid(format!("the content is not base64: {e}")))?;
        if bytes.is_empty() {
            return Err(refused(422, "empty", "the file is empty"));
        }
        let name = upload.name.trim();
        let name = if name.is_empty() { "file" } else { name };
        let media_type = super::assets::media_type(name);
        let origin = match upload.origin.as_deref() {
            Some("conversation") => "conversation",
            _ => "upload",
        };
        let file = self
            .store
            .keep_file(id, name, &media_type, &bytes, origin)?
            .ok_or_else(|| refused(422, "too_large", "the file does not fit in the app"))?;
        Ok((entry(file), changed(id, "files")))
    }
}

fn changed(app_id: &str, what: &'static str) -> Option<Changed> {
    Some(Changed {
        app_id: app_id.to_string(),
        what,
    })
}

fn entry(file: super::database::AppFile) -> Value {
    json!({ "id": file.id, "name": file.name, "media_type": file.media_type, "size": file.size, "scope": "app" })
}

/// The rows, and whether anything was written.
fn run_query(database: &AppDatabase, request: Query) -> Result<(Value, bool), Fail> {
    let mode = match request.mode.as_deref() {
        None | Some("read") => QueryMode::Read,
        Some("write") => QueryMode::Write,
        Some(other) => return Err(Fail::Invalid(format!("mode is read or write, not {other}"))),
    };
    match database.query(&request.sql, &request.params, mode, PAGE_QUERY) {
        Ok(outcome) => {
            let wrote = !outcome.changed_tables.is_empty();
            let mut data = json!({ "columns": outcome.columns, "rows": outcome.rows });
            if let Some(changes) = outcome.changes {
                data["changes"] = json!(changes);
            }
            Ok((data, wrote))
        }
        Err(e) => Err(refused(422, e.status(), e.reason())),
    }
}

#[cfg(test)]
#[path = "routes_tests.rs"]
mod tests;
