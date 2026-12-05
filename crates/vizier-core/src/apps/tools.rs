//! The driver's app tools. Every refusal is a
//! `status` result, never an error, so a script can read it and fix what it is told.

use std::collections::HashSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    AppTurnContext, Apps, Change, Saved,
    assets::{PAGE_PATH, is_text},
    database::QueryMode,
    manifest::Manifest,
    staged::{Snapshot, files_changed},
    limits::{DRIVER_QUERY, MAX_NAME_CHARS},
    manifest::{Checks, ManifestPatch, validate},
};
use crate::{
    agents::tools::{ToolCategory, ToolContext, VizierTool},
    custom_tools::Problem,
    error::VizierError,
    storage::{
        app::{AppDetails, AppRecord, AppStorage},
        diff::diff_lines,
    },
    ui_pages::{
        edits::{Edit, EditError, apply_edits},
        limits::{MAX_EDITS, MAX_VERSION_BYTES},
        verify,
    },
};

pub(super) fn internal(error: impl std::fmt::Display) -> VizierError {
    VizierError(error.to_string())
}

/// The turn's app and its service.
pub(super) fn app_of(ctx: &ToolContext) -> Result<(&AppTurnContext, &Apps), VizierError> {
    let app = ctx
        .app
        .as_deref()
        .ok_or_else(|| VizierError("app_unavailable: this conversation is not an app's".into()))?;
    let apps = app
        .service
        .as_ref()
        .ok_or_else(|| VizierError("app_unavailable: apps are off".into()))?;
    Ok((app, apps))
}

/// The app as stored now: it may have changed since the turn began.
pub(super) async fn current(apps: &Apps, id: &str) -> Result<AppRecord, VizierError> {
    apps.get(id)
        .await
        .map_err(internal)?
        .ok_or_else(|| VizierError("app_unavailable: the app was removed".into()))
}

pub(super) fn refusal(status: &str, problems: Vec<Value>) -> Value {
    json!({ "status": status, "problems": problems })
}

pub(super) fn problem(code: &str, message: impl Into<String>) -> Value {
    json!(Problem::new(code, message))
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReadPart {
    Page,
    Manifest,
    Functions,
    Migrations,
    /// Every file of the app: `index.html` (the page) and the files it loads.
    Files,
    /// What app_save would save: the staged change against its base version.
    Staged,
    #[default]
    All,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppReadInput {
    /// A saved version to read; by default the staged change, or the latest version when
    /// nothing is staged.
    #[serde(default)]
    pub version: Option<u32>,
    /// What to return; everything by default.
    #[serde(default)]
    pub part: ReadPart,
    /// One function's definition, by name.
    #[serde(default)]
    pub function: Option<String>,
    /// One file of the app, by path (`index.html` is the page): its text, or its type and size
    /// when it is not text. With `diff_from`, that file's diff.
    #[serde(default)]
    pub path: Option<String>,
    /// Also which files changed from this saved version to what is read, and a unified diff of
    /// the page and manifest (or of `path`).
    #[serde(default)]
    pub diff_from: Option<u32>,
}

/// The differences from `from` to `to` as unified diff text, empty when they are the same.
fn unified(label: &str, from: &str, to: &str) -> String {
    let (hunks, _, _) = diff_lines(from, to);
    if hunks.is_empty() {
        return String::new();
    }
    let mut out = format!("--- {label}\n+++ {label}\n");
    for hunk in hunks {
        out.push_str(&format!(
            "@@ -{},{} +{},{} @@\n",
            hunk.old_start, hunk.old_lines, hunk.new_start, hunk.new_lines
        ));
        for line in hunk.lines {
            let mark = match line.op.as_str() {
                "insert" => '+',
                "delete" => '-',
                _ => ' ',
            };
            out.push(mark);
            out.push_str(&line.text);
            out.push('\n');
        }
    }
    out
}

pub struct AppRead;

#[async_trait::async_trait]
impl VizierTool for AppRead {
    type Input = AppReadInput;
    type Output = Value;

    fn name() -> String {
        "app_read".into()
    }

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Apps)
    }

    fn description(&self) -> String {
        "Read this app: the page source, one file by path, the list of files, the manifest, \
         function scripts and migrations of the staged change (by default) or a saved version, \
         what app_save would save (part=\"staged\"), and the diff from a saved version. Read \
         before patching a file you did not just write, so your edits quote it exactly."
            .into()
    }

    async fn call(&self, input: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let (turn, apps) = app_of(ctx)?;
        let app = current(apps, &turn.app.id).await?;
        let staged = match input.version {
            Some(_) => None,
            None => apps.staged(&app).await.map_err(internal)?,
        };
        if input.part == ReadPart::Staged {
            let Some(staged) = staged else {
                return Ok(json!({ "status": "nothing_staged", "latest": app.latest_version }));
            };
            let summary = apps.staged_summary(&app, &staged).await.map_err(internal)?;
            return Ok(json!({ "status": "ok", "base_version": staged.base_version, "staged": summary }));
        }
        let version = staged
            .as_ref()
            .map_or(input.version.unwrap_or(app.latest_version), |s| s.base_version);
        let missing = |version: u32| {
            json!({
                "status": "not_found",
                "version": version,
                "latest": app.latest_version,
            })
        };
        // What is read: the staged change, or a saved version (a draft has none).
        let files_of = async |version: u32| -> Result<Option<Snapshot>, VizierError> {
            if version == 0 {
                return Ok(None);
            }
            apps.version_files(&app, version).await.map_err(internal)
        };
        let (snapshot, manifest) = match &staged {
            Some(staged) => (staged.snapshot.clone(), super::staged::effective_manifest(&app, staged)),
            None => {
                let Some(snapshot) = files_of(version).await? else {
                    return Ok(missing(version));
                };
                let manifest = snapshot.manifest.clone();
                (snapshot, manifest)
            }
        };
        let text_of = async |snapshot: &Snapshot, path: &str| -> Result<Option<String>, VizierError> {
            Ok(apps
                .read_file(&app.id, snapshot, path)
                .await
                .map_err(internal)?
                .filter(|file| is_text(&file.media_type, &file.bytes))
                .and_then(|file| String::from_utf8(file.bytes.to_vec()).ok()))
        };
        let mut out = json!({
            "status": "ok",
            "version": version,
            "staged": staged.is_some(),
            "running": app.current_version,
        });
        // The file map is read with `part="files"`; the manifest is shown without it.
        let shown = Manifest {
            assets: Default::default(),
            ..manifest.clone()
        };
        if let Some(path) = &input.path {
            let Some(file) = apps.read_file(&app.id, &snapshot, path).await.map_err(internal)? else {
                return Ok(json!({ "status": "not_found", "version": version, "staged": staged.is_some(), "path": path }));
            };
            out["path"] = json!(path);
            out["media_type"] = json!(file.media_type);
            out["size"] = json!(file.bytes.len());
            if is_text(&file.media_type, &file.bytes) {
                out["content"] = json!(String::from_utf8_lossy(&file.bytes));
            }
        } else if let Some(name) = &input.function {
            let Some(function) = manifest.function(name) else {
                return Ok(json!({ "status": "not_found", "version": version, "function": name }));
            };
            out["functions"] = json!([function]);
        } else {
            let part = input.part;
            if matches!(part, ReadPart::Page | ReadPart::All) {
                out["page"] = json!(text_of(&snapshot, PAGE_PATH).await?.unwrap_or_default());
            }
            match part {
                ReadPart::Manifest => out["manifest"] = json!(shown),
                ReadPart::All => {
                    out["manifest"] = json!(shown);
                    out["files_count"] = json!(manifest.assets.len() + usize::from(snapshot.page_sha256.is_some()));
                }
                ReadPart::Functions => out["functions"] = json!(manifest.functions),
                ReadPart::Migrations => out["migrations"] = json!(manifest.migrations),
                ReadPart::Files => {
                    out["files"] = json!(apps.list_files(&app.id, &snapshot).await.map_err(internal)?);
                }
                ReadPart::Page | ReadPart::Staged => {}
            }
        }
        if let Some(from) = input.diff_from {
            let Some(old) = files_of(from).await? else {
                return Ok(missing(from));
            };
            out["files_changed"] = files_changed(&old, &snapshot);
            let diff = match &input.path {
                Some(path) => unified(
                    path,
                    &text_of(&old, path).await?.unwrap_or_default(),
                    &text_of(&snapshot, path).await?.unwrap_or_default(),
                ),
                None => {
                    let pretty = |m: &Manifest| {
                        serde_json::to_string_pretty(&Manifest {
                            assets: Default::default(),
                            ..m.clone()
                        })
                        .unwrap_or_default()
                    };
                    format!(
                        "{}{}",
                        unified(
                            PAGE_PATH,
                            &text_of(&old, PAGE_PATH).await?.unwrap_or_default(),
                            &text_of(&snapshot, PAGE_PATH).await?.unwrap_or_default(),
                        ),
                        unified("manifest", &pretty(&old.manifest), &pretty(&shown)),
                    )
                }
            };
            out["diff"] = json!(diff);
        }
        Ok(out)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppQueryInput {
    /// One SQL statement. Use `?` placeholders for values.
    pub sql: String,
    #[serde(default)]
    pub params: Vec<Value>,
    /// `read` (the default) or `write`.
    #[serde(default)]
    pub mode: QueryMode,
}

pub struct AppQuery;

#[async_trait::async_trait]
impl VizierTool for AppQuery {
    type Input = AppQueryInput;
    type Output = Value;

    fn name() -> String {
        "app_query".into()
    }

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Apps)
    }

    fn description(&self) -> String {
        "Run one SQL statement on this app's own database: rows come back as arrays in the order \
         of `columns`. Pass mode=\"write\" to change data. Changing tables needs a migration \
         (app_migrate)."
            .into()
    }

    async fn call(&self, input: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let (turn, apps) = app_of(ctx)?;
        let outcome = apps
            .query(&turn.app.id, input.sql, input.params, input.mode, DRIVER_QUERY)
            .await
            .map_err(internal)?;
        Ok(match outcome {
            Ok(done) => {
                let mut out = json!({ "status": "ok", "columns": done.columns, "rows": done.rows });
                if let Some(changes) = done.changes {
                    out["changes"] = json!(changes);
                }
                out
            }
            Err(e) => json!({ "status": e.status(), "reason": e.reason() }),
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppFunctionsInput {
    /// One function, with its schemas.
    #[serde(default)]
    pub name: Option<String>,
}

pub struct AppFunctions;

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppSchedulesInput {
    /// One schedule.
    #[serde(default)]
    pub name: Option<String>,
    /// How many past runs to show, 5 by default and at most 50.
    #[serde(default)]
    pub runs: Option<usize>,
}

pub struct AppSchedules;

#[async_trait::async_trait]
impl VizierTool for AppSchedules {
    type Input = AppSchedulesInput;
    type Output = Value;

    fn name() -> String {
        "app_schedules".into()
    }

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Apps)
    }

    fn description(&self) -> String {
        "This app's schedules: when each is next due, its recent runs and any open failure. \
         Change them with app_manifest."
            .into()
    }

    async fn call(&self, input: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let (turn, apps) = app_of(ctx)?;
        let runs = input.runs.unwrap_or(5).min(50);
        let mut schedules = super::schedules::summaries(apps.storage(), &turn.app.id, runs)
            .await
            .map_err(internal)?;
        if let Some(name) = &input.name {
            schedules.retain(|schedule| schedule.name == *name);
            if schedules.is_empty() {
                return Ok(json!({ "status": "not_found", "schedule": name }));
            }
        }
        let shown = |at: i64| {
            chrono::DateTime::from_timestamp_millis(at)
                .map(|t| crate::time::display(t.with_timezone(&chrono::Local)))
        };
        let schedules: Vec<Value> = schedules
            .into_iter()
            .map(|schedule| {
                json!({
                    "name": schedule.name,
                    "cron": schedule.cron,
                    "kind": schedule.kind,
                    "next_due_at": schedule.next_due_at.and_then(shown),
                    "episode": schedule.episode.map(|e| json!({
                        "since": shown(e.since), "failures": e.failures, "last_reason": e.last_reason
                    })),
                    "runs": schedule.runs.into_iter().map(|run| json!({
                        "started_at": shown(run.started_at), "state": run.state, "reason": run.reason
                    })).collect::<Vec<_>>(),
                })
            })
            .collect();
        Ok(json!({ "schedules": schedules }))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FileAction {
    List,
    /// Copy an upload of this conversation into the app.
    Keep,
    /// Copy an app file into this conversation.
    Share,
    Delete,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppFilesInput {
    pub action: FileAction,
    /// For keep: the upload's name or id. For share and delete: the app file's id or name.
    #[serde(default)]
    pub id: Option<String>,
}

pub struct AppFiles;

#[async_trait::async_trait]
impl VizierTool for AppFiles {
    type Input = AppFilesInput;
    type Output = Value;

    fn name() -> String {
        "app_files".into()
    }

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Apps)
    }

    fn description(&self) -> String {
        "The app's own files, which outlive every conversation: list them (with this \
         conversation's uploads), keep an upload in the app, share an app file into this \
         conversation so you can read it with the file tools, or delete one."
            .into()
    }

    async fn call(&self, input: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let (turn, apps) = app_of(ctx)?;
        let app_id = turn.app.id.clone();
        let files = apps.files(&app_id).await.map_err(internal)?;
        let uploads = super::files::uploads(apps.storage(), &ctx.session)
            .await
            .map_err(internal)?;
        if input.action == FileAction::List {
            return Ok(json!({
                "app_files": files,
                "uploads": uploads.iter().map(|u| json!({
                    "id": u.file_id, "name": u.filename, "size": u.size, "media_type": u.mime_type
                })).collect::<Vec<_>>(),
            }));
        }
        let Some(wanted) = input.id else {
            return Ok(json!({ "status": "invalid", "reason": "name the file in `id`" }));
        };
        let not_found = || json!({ "status": "not_found", "id": wanted });
        match input.action {
            FileAction::Keep => {
                let Some(upload) = uploads
                    .iter()
                    .find(|u| u.file_id == wanted || u.filename == wanted)
                else {
                    return Ok(not_found());
                };
                let (_, bytes) = apps
                    .file_manager()
                    .get(&upload.file_id)
                    .await
                    .map_err(internal)?;
                match apps
                    .add_file(&app_id, &upload.filename, bytes, "conversation")
                    .await
                    .map_err(internal)?
                {
                    Ok(file) => Ok(json!({ "status": "ok", "file": file })),
                    Err(refusal) => Ok(json!({ "status": refusal.status(), "reason": refusal.reason() })),
                }
            }
            FileAction::Share | FileAction::Delete => {
                let Some(file) = files.iter().find(|f| f.id == wanted || f.name == wanted) else {
                    return Ok(not_found());
                };
                if input.action == FileAction::Delete {
                    apps.delete_file(&app_id, &file.id).await.map_err(internal)?;
                    return Ok(json!({ "status": "ok" }));
                }
                match apps
                    .share_file(&app_id, &file.id, &ctx.session)
                    .await
                    .map_err(internal)?
                {
                    Some(shared) => Ok(json!({
                        "status": "ok", "name": shared.filename, "id": shared.file_id
                    })),
                    None => Ok(not_found()),
                }
            }
            FileAction::List => Ok(not_found()),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppSetBadgeInput {
    /// The number on the app's tile; null or 0 takes it away.
    #[serde(default)]
    pub count: Option<i64>,
}

pub struct AppSetBadge;

#[async_trait::async_trait]
impl VizierTool for AppSetBadge {
    type Input = AppSetBadgeInput;
    type Output = Value;

    fn name() -> String {
        "app_set_badge".into()
    }

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Apps)
    }

    fn description(&self) -> String {
        "Set the count shown on this app's tile on the person's rail, such as items waiting \
         for them; null takes it away."
            .into()
    }

    async fn call(&self, input: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let (turn, apps) = app_of(ctx)?;
        let badge = match input.count {
            Some(count) if count < 0 => {
                return Ok(json!({ "status": "invalid", "reason": "count cannot be negative" }));
            }
            Some(0) => None,
            count => count,
        };
        if !apps.set_badge(&turn.app.id, badge).await.map_err(internal)? {
            return Err(VizierError("app_unavailable: the app was removed".into()));
        }
        Ok(json!({ "status": "ok" }))
    }
}

#[async_trait::async_trait]
impl VizierTool for AppFunctions {
    type Input = AppFunctionsInput;
    type Output = Value;

    fn name() -> String {
        "app_functions".into()
    }

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Apps)
    }

    fn description(&self) -> String {
        "List this app's functions, or describe one, with whether each can run with what you \
         have and whether the page may call it."
            .into()
    }

    async fn call(&self, input: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let (turn, apps) = app_of(ctx)?;
        let app = current(apps, &turn.app.id).await?;
        let manifest = apps
            .manifest(&app, app.current_version)
            .await
            .map_err(internal)?
            .ok_or_else(|| VizierError("the running version is missing".into()))?;
        let functions: Vec<Value> = manifest
            .functions
            .iter()
            .filter(|f| input.name.as_ref().is_none_or(|name| *name == f.name))
            .map(|f| {
                let page_callable = manifest.page_callable.contains(&f.name);
                let mut out = json!({
                    "name": f.name,
                    "description": f.description,
                    "calls": f.calls,
                    "page_callable": page_callable,
                });
                let off = turn.report.unavailable(&f.name);
                out["available"] = json!(off.is_none());
                if let Some(reason) = off {
                    out["reason"] = json!(reason);
                }
                if input.name.is_some() {
                    out["input_schema"] = f.input_schema.clone();
                    if let Some(schema) = &f.output_schema {
                        out["output_schema"] = schema.clone();
                    }
                }
                out
            })
            .collect();
        if let Some(name) = input.name
            && functions.is_empty()
        {
            return Ok(json!({ "status": "not_found", "function": name }));
        }
        Ok(json!({ "functions": functions }))
    }
}
