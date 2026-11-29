//! The driver's app tools (`specs/072-agent-apps/contracts/app-tools.md`). Every refusal is a
//! `status` result, never an error, so a script can read it and fix what it is told.

use std::collections::HashSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    AppTurnContext, Apps, Change, Saved,
    database::QueryMode,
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

/// The guide `describe_tool_function("app_edit")` returns (research D7).
pub const GUIDE: &str = include_str!("../../assets/app-kit/GUIDE.md");

fn internal(error: impl std::fmt::Display) -> VizierError {
    VizierError(error.to_string())
}

/// The turn's app and its service.
fn app_of(ctx: &ToolContext) -> Result<(&AppTurnContext, &Apps), VizierError> {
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
async fn current(apps: &Apps, id: &str) -> Result<AppRecord, VizierError> {
    apps.get(id)
        .await
        .map_err(internal)?
        .ok_or_else(|| VizierError("app_unavailable: the app was removed".into()))
}

fn refusal(status: &str, problems: Vec<Value>) -> Value {
    json!({ "status": status, "problems": problems })
}

fn problem(code: &str, message: impl Into<String>) -> Value {
    json!(Problem::new(code, message))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppEditInput {
    /// The version your change is based on: the latest one (`## App state`), or 0 for a draft.
    pub base_version: u32,
    /// Exact find/replace pairs applied in order to the latest page; each `find` must occur
    /// exactly once where it is applied. Prefer this to a rewrite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edits: Option<Vec<Edit>>,
    /// The whole page. Required for the first version; later only with `rewrite: true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    #[serde(default)]
    pub rewrite: bool,
    /// Keyed changes to functions, page_callable, schedules, tools, requires and migrations.
    #[serde(default)]
    pub manifest: Option<ManifestPatch>,
    /// A new name for the app, which the person gave it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// A new icon name for the app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

pub struct AppEdit {
    /// Every tool name the driver can call besides the app's own.
    pub known: HashSet<String>,
}

fn edit_problem(error: EditError, edits: &[Edit]) -> Value {
    match error {
        EditError::EmptyFind { index } => {
            json!(Problem::new("edit_empty", format!("edit {index} has an empty find")).with("edit", index))
        }
        EditError::NotFound { index } => json!(
            Problem::new("edit_not_found", format!("edit {index} matches nothing; app_read the page and copy the text exactly"))
                .with("edit", index)
                .with("find_preview", edits[index].find.chars().take(80).collect::<String>())
        ),
        EditError::Ambiguous { index, count } => json!(
            Problem::new("edit_ambiguous", format!("edit {index} matches {count} places; make its find longer"))
                .with("edit", index)
                .with("count", count)
        ),
    }
}

impl AppEdit {
    /// The page of the new version, or why the page part of the change is refused.
    fn page(&self, input: &AppEditInput, base: Option<String>) -> Result<String, Vec<Value>> {
        match (base, &input.page, &input.edits) {
            (_, Some(_), Some(_)) => Err(vec![problem(
                "page_and_edits",
                "send edits or a whole page, not both",
            )]),
            (None, Some(page), None) => Ok(page.clone()),
            (None, None, _) => Err(vec![problem(
                "page_required",
                "the first version needs the whole page: pass `page`",
            )]),
            (Some(_), Some(page), None) if input.rewrite => Ok(page.clone()),
            (Some(_), Some(_), None) => Err(vec![problem(
                "rewrite_required",
                "change the page with `edits`; to replace it whole, also pass rewrite=True",
            )]),
            (Some(base), None, Some(edits)) => {
                if edits.is_empty() || edits.len() > MAX_EDITS {
                    return Err(vec![problem(
                        "edit_count",
                        format!("edits holds 1 to {MAX_EDITS} pairs"),
                    )]);
                }
                apply_edits(&base, edits).map_err(|e| vec![edit_problem(e, edits)])
            }
            (Some(base), None, None) => Ok(base),
        }
    }
}

#[async_trait::async_trait]
impl VizierTool for AppEdit {
    type Input = AppEditInput;
    type Output = Value;

    fn name() -> String {
        "app_edit".into()
    }

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Apps)
    }

    fn description(&self) -> String {
        "Change this app and save it as a new version: its page (exact edits, or a whole page for \
         the first version), its manifest (functions, schedules, page tools, requirements and \
         table migrations) and its name, icon and description. Before your first change, call \
         describe_tool_function(\"app_edit\") and read its guide. The result says whether the open \
         app ran the new version cleanly; the person's data is kept."
            .into()
    }

    async fn call(&self, input: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let (turn, apps) = app_of(ctx)?;
        let app = current(apps, &turn.app.id).await?;
        if app.locked {
            return Ok(json!({ "status": "locked" }));
        }
        if input.base_version != app.latest_version {
            return Ok(json!({
                "status": "stale_base",
                "problems": [problem("stale_base", format!(
                    "the latest version is {}; base your change on it", app.latest_version
                ))],
                "current": app.current_version,
                "latest": app.latest_version,
            }));
        }
        let base_page = if app.is_draft() {
            None
        } else {
            Some(
                apps.page(&app.id, app.latest_version)
                    .await
                    .map_err(internal)?
                    .ok_or_else(|| VizierError("the latest version's page is missing".into()))?,
            )
        };
        let unchanged_page = input.page.is_none() && input.edits.is_none();
        if !app.is_draft()
            && unchanged_page
            && input.manifest.is_none()
            && input.name.is_none()
            && input.icon.is_none()
            && input.description.is_none()
        {
            return Ok(refusal(
                "invalid",
                vec![problem("no_change", "nothing to change")],
            ));
        }
        // Collect the page's and the manifest's problems together, so one fix is enough.
        let page = self.page(&input, base_page);
        let base = apps
            .manifest(&app, app.latest_version)
            .await
            .map_err(internal)?
            .ok_or_else(|| VizierError("the latest version is missing".into()))?;
        let applied = apps.applied_migrations(&app).await.map_err(internal)?;
        let patch = input.manifest.clone().unwrap_or_default();
        let mut manifest = base.patched(&patch, &applied);
        let trimmed = |text: &Option<String>| text.as_ref().map(|t| t.trim().to_string());
        let name = trimmed(&input.name);
        let icon = trimmed(&input.icon);
        let description = trimmed(&input.description);
        // The app's row holds its name, icon and description, so a rename by the person is
        // not undone by a version made from an older manifest.
        manifest.name = name.clone().unwrap_or_else(|| app.name.clone());
        manifest.icon = icon.clone().or_else(|| app.icon.clone());
        manifest.description = description.clone().unwrap_or_else(|| app.description.clone());
        let mut problems: Vec<Value> = validate(
            &mut manifest,
            &Checks {
                known: Some(&self.known),
                applied: &applied,
            },
        )
        .into_iter()
        .map(|p| json!(p))
        .collect();
        let page = match page {
            Ok(page) => {
                if page.trim().is_empty() {
                    problems.push(problem("page_empty", "the page is empty"));
                }
                page
            }
            Err(page_problems) => {
                problems.splice(0..0, page_problems);
                String::new()
            }
        };
        if page.len() > MAX_VERSION_BYTES {
            return Ok(refusal(
                "too_large",
                vec![problem(
                    "page_too_large",
                    format!("the page is {} bytes; the limit is {MAX_VERSION_BYTES}", page.len()),
                )],
            ));
        }
        if !problems.is_empty() {
            return Ok(refusal("invalid", problems));
        }
        let change = Change {
            expected_latest: app.latest_version,
            page,
            manifest,
            details: AppDetails {
                name: name.map(|n| n.chars().take(MAX_NAME_CHARS).collect()),
                icon,
                description,
            },
            origin: format!("driver:{}", ctx.session.0),
            refuse_if_locked: true,
        };
        let saved = apps.save(&app.id, change).await.map_err(internal)?;
        let (version, migrations) = match saved {
            Saved::Added { version, migrations } => (version, migrations),
            Saved::Stale { current, latest } => {
                return Ok(json!({
                    "status": "stale_base",
                    "problems": [problem("stale_base", "the app changed while you were saving")],
                    "current": current,
                    "latest": latest,
                }));
            }
            Saved::Locked => return Ok(json!({ "status": "locked" })),
            Saved::NotFound => {
                return Err(VizierError("app_unavailable: the app was removed".into()));
            }
            Saved::MigrationFailed(why) => {
                return Ok(refusal("migration_failed", vec![problem("migration_failed", why)]));
            }
            Saved::TooLarge { size, limit } => {
                return Ok(refusal(
                    "too_large",
                    vec![problem("page_too_large", format!("the page is {size} bytes; the limit is {limit}"))],
                ));
            }
        };
        let verification = verify::verify(apps.transport(), &ctx.session, &app.id, version).await;
        if let Err(e) = apps
            .storage()
            .set_app_verification(&app.id, version, &verification)
            .await
        {
            tracing::warn!(app_id = %app.id, version, "could not save a version's check: {e}");
        }
        let mut result = json!({
            "status": "saved",
            "version": version,
            "verification": verification,
            "migrations_applied": migrations,
        });
        if result["verification"]["state"] == "problems" {
            result["hint"] = json!("The version is saved. Fix the problems with edits based on it.");
        }
        Ok(result)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReadPart {
    Page,
    Manifest,
    Functions,
    Migrations,
    #[default]
    All,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppReadInput {
    /// The version to read; the latest by default, which is what `app_edit` builds on.
    #[serde(default)]
    pub version: Option<u32>,
    /// What to return; everything by default.
    #[serde(default)]
    pub part: ReadPart,
    /// One function's definition, by name.
    #[serde(default)]
    pub function: Option<String>,
    /// Also a unified diff of the page and manifest from this version to `version`.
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
        "Read this app as it is: the page source, manifest, function scripts and migrations of a \
         version, and the diff between two versions. Read before editing a page you did not just \
         write, so your edits quote it exactly."
            .into()
    }

    async fn call(&self, input: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let (turn, apps) = app_of(ctx)?;
        let app = current(apps, &turn.app.id).await?;
        let version = input.version.unwrap_or(app.latest_version);
        let missing = |version: u32| {
            json!({
                "status": "not_found",
                "version": version,
                "latest": app.latest_version,
            })
        };
        let read = async |version: u32| -> Result<Option<(String, super::manifest::Manifest)>, VizierError> {
            if version == 0 {
                return Ok(None);
            }
            let Some(page) = apps.page(&app.id, version).await.map_err(internal)? else {
                return Ok(None);
            };
            Ok(apps
                .manifest(&app, version)
                .await
                .map_err(internal)?
                .map(|manifest| (page, manifest)))
        };
        let Some((page, manifest)) = read(version).await? else {
            return Ok(missing(version));
        };
        let mut out = json!({ "status": "ok", "version": version, "running": app.current_version });
        if let Some(name) = &input.function {
            let Some(function) = manifest.function(name) else {
                return Ok(json!({ "status": "not_found", "version": version, "function": name }));
            };
            out["functions"] = json!([function]);
        } else {
            let part = input.part;
            if matches!(part, ReadPart::Page | ReadPart::All) {
                out["page"] = json!(page);
            }
            match part {
                ReadPart::Manifest | ReadPart::All => out["manifest"] = json!(manifest),
                ReadPart::Functions => out["functions"] = json!(manifest.functions),
                ReadPart::Migrations => out["migrations"] = json!(manifest.migrations),
                ReadPart::Page => {}
            }
        }
        if let Some(from) = input.diff_from {
            let Some((old_page, old_manifest)) = read(from).await? else {
                return Ok(missing(from));
            };
            let pretty = |m: &super::manifest::Manifest| {
                serde_json::to_string_pretty(m).unwrap_or_default()
            };
            out["diff"] = json!(format!(
                "{}{}",
                unified("page", &old_page, &page),
                unified("manifest", &pretty(&old_manifest), &pretty(&manifest)),
            ));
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
         (app_edit)."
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
         Change them with app_edit."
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
