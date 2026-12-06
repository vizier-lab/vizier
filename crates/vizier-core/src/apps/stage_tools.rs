//! The driver's staging tools. Each stages one change into the app's one staged change and
//! checks only what that change could break; `app_save` checks the whole and makes one version.
//! Nothing here touches the app database or the running version until `app_save`.

use std::collections::HashSet;

use bytes::Bytes;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    Apps, Saved,
    assets::{PAGE_PATH, PathRefusal, clean_path, is_text_type, media_type},
    limits::MAX_NAME_CHARS,
    manifest::{AppFunction, Checks, Keyed, ManifestPatch, Migration, Names, PageTool, Schedule, SetRequires, validate},
    staged::{Staged, effective_manifest, files_changed, is_empty},
    tools::{app_of, current, internal, problem, refusal},
};
use crate::{
    agents::tools::{ToolCategory, ToolContext, VizierTool},
    custom_tools::Problem,
    error::VizierError,
    storage::app::{AppRecord, AppStorage},
    ui_pages::{
        edits::{Edit, EditError, apply_edits},
        limits::{MAX_EDITS, MAX_VERSION_BYTES},
        verify,
    },
};

/// The guide `describe_tool_function("app_save")` returns.
pub const GUIDE: &str = include_str!("../../assets/app-kit/GUIDE.md");

/// Problems a staged step may leave for `app_save`: they span items the driver may be staging
/// in either order (a page_callable entry before its function).
const DEFERRED: &[&str] = &["unknown_function"];

fn staged_result(staged: &Staged, summary: Value) -> Value {
    json!({ "status": "staged", "base_version": staged.base_version, "staged": summary })
}

fn locked() -> Value {
    json!({ "status": "locked" })
}

fn path_problem(refusal: PathRefusal, path: &str) -> Value {
    json!(Problem::new(refusal.code(), refusal.message(path)).with("path", path))
}

fn edit_problem(error: EditError, edits: &[Edit], path: &str) -> Value {
    let found = match error {
        EditError::EmptyFind { index } => {
            Problem::new("edit_empty", format!("edit {index} has an empty find")).with("edit", index)
        }
        EditError::NotFound { index } => Problem::new(
            "edit_not_found",
            format!("edit {index} matches nothing; app_read(path=\"{path}\") and copy the text exactly"),
        )
        .with("edit", index)
        .with("find_preview", edits[index].find.chars().take(80).collect::<String>()),
        EditError::Ambiguous { index, count } => {
            Problem::new("edit_ambiguous", format!("edit {index} matches {count} places; make its find longer"))
                .with("edit", index)
                .with("count", count)
        }
    };
    json!(found.with("path", path))
}

/// The app's problems that `after` has and `before` did not, except the deferred ones.
fn new_problems(app: &AppRecord, before: &Staged, after: &Staged, known: &HashSet<String>, applied: &[Migration]) -> Vec<Value> {
    let checks = Checks {
        known: Some(known),
        applied,
    };
    let old: Vec<Value> = validate(&mut effective_manifest(app, before), &checks)
        .into_iter()
        .map(|p| json!(p))
        .collect();
    validate(&mut effective_manifest(app, after), &checks)
        .into_iter()
        .filter(|p| !DEFERRED.contains(&p.code.as_str()))
        .map(|p| json!(p))
        .filter(|p| !old.contains(p))
        .collect()
}

/// What a staging step does to the staged change.
type Step<'a> = Box<dyn FnOnce(Staged) -> futures::future::BoxFuture<'a, Result<Result<Staged, Vec<Value>>, VizierError>> + Send + 'a>;

/// Run one staging step under the staging lock: load (or start) the staged change, apply the
/// step, check the manifest when `check` names the driver's tools, and keep it.
async fn stage<'a>(ctx: &'a ToolContext, check: Option<&HashSet<String>>, step: Step<'a>) -> Result<Value, VizierError> {
    let (turn, apps) = app_of(ctx)?;
    let _held = apps.staging().lock().await;
    let app = current(apps, &turn.app.id).await?;
    if app.locked {
        return Ok(locked());
    }
    let before = apps.stage_base(&app).await.map_err(internal)?;
    let after = match step(before.clone()).await? {
        Ok(after) => after,
        Err(problems) => return Ok(refusal("invalid", problems)),
    };
    if let Some(known) = check {
        let applied = apps.applied_migrations(&app).await.map_err(internal)?;
        let problems = new_problems(&app, &before, &after, known, &applied);
        if !problems.is_empty() {
            return Ok(refusal("invalid", problems));
        }
    }
    apps.put_staged(&app.id, &after).await.map_err(internal)?;
    let summary = apps.staged_summary(&app, &after).await.map_err(internal)?;
    Ok(staged_result(&after, summary))
}

/// Store `text` as the file at `path` of `staged`.
async fn put_text(apps: &Apps, app_id: &str, mut staged: Staged, path: &str, text: String) -> Result<Result<Staged, Vec<Value>>, VizierError> {
    if path == PAGE_PATH {
        if text.trim().is_empty() {
            return Ok(Err(vec![problem("page_empty", "the page is empty").with_path(path)]));
        }
        if text.len() > MAX_VERSION_BYTES {
            return Ok(Err(vec![problem(
                "page_too_large",
                format!("the page is {} bytes; the limit is {MAX_VERSION_BYTES}", text.len()),
            )
            .with_path(path)]));
        }
        staged.snapshot.page_sha256 = Some(apps.put_page(app_id, &text).await.map_err(internal)?);
    } else {
        let file = apps
            .put_asset(app_id, path, Bytes::from(text.into_bytes()))
            .await
            .map_err(internal)?;
        staged.snapshot.manifest.assets.insert(path.to_string(), file);
    }
    Ok(Ok(staged))
}

trait WithPath {
    fn with_path(self, path: &str) -> Value;
}

impl WithPath for Value {
    fn with_path(mut self, path: &str) -> Value {
        self["path"] = json!(path);
        self
    }
}

/// `path` when the driver may write text to it.
fn text_path(path: &str) -> Result<&str, Vec<Value>> {
    let path = clean_path(path).map_err(|refusal| vec![path_problem(refusal, path)])?;
    if path != PAGE_PATH && !is_text_type(&media_type(path)) {
        return Err(vec![problem(
            "file_not_text",
            format!("`{path}` is not a text file; put binary files in with app_promote"),
        )
        .with_path(path)]);
    }
    Ok(path)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppWriteInput {
    /// The file's path in the app, relative, e.g. `src/main.js`; `index.html` is the page. The
    /// page loads other files by this path.
    pub path: String,
    /// The whole text of the file.
    pub content: String,
}

pub struct AppWrite;

#[async_trait::async_trait]
impl VizierTool for AppWrite {
    type Input = AppWriteInput;
    type Output = Value;

    fn name() -> String {
        "app_write".into()
    }

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Apps)
    }

    fn description(&self) -> String {
        "Stage a whole text file of this app: the page (`index.html`) or a script, style or data \
         file it loads. Nothing is saved until app_save."
            .into()
    }

    async fn call(&self, input: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let (turn, apps) = app_of(ctx)?;
        let path = match text_path(&input.path) {
            Ok(path) => path.to_string(),
            Err(problems) => return Ok(refusal("invalid", problems)),
        };
        let app_id = turn.app.id.clone();
        stage(
            ctx,
            None,
            Box::new(move |staged| Box::pin(async move { put_text(apps, &app_id, staged, &path, input.content).await })),
        )
        .await
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppPatchInput {
    /// The file's path in the app; `index.html` is the page.
    pub path: String,
    /// Exact find/replace pairs applied in order; each `find` must occur exactly once where it is
    /// applied. Read the file with app_read(path=…) first.
    pub edits: Vec<Edit>,
}

pub struct AppPatch;

#[async_trait::async_trait]
impl VizierTool for AppPatch {
    type Input = AppPatchInput;
    type Output = Value;

    fn name() -> String {
        "app_patch".into()
    }

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Apps)
    }

    fn description(&self) -> String {
        "Stage exact find/replace edits to one text file of this app, the page (`index.html`) \
         included. Prefer this to rewriting a file. Nothing is saved until app_save."
            .into()
    }

    async fn call(&self, input: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let (turn, apps) = app_of(ctx)?;
        let path = match text_path(&input.path) {
            Ok(path) => path.to_string(),
            Err(problems) => return Ok(refusal("invalid", problems)),
        };
        if input.edits.is_empty() || input.edits.len() > MAX_EDITS {
            return Ok(refusal(
                "invalid",
                vec![problem("edit_count", format!("edits holds 1 to {MAX_EDITS} pairs")).with_path(&path)],
            ));
        }
        let app_id = turn.app.id.clone();
        stage(
            ctx,
            None,
            Box::new(move |staged| {
                Box::pin(async move {
                    let Some(file) = apps.read_file(&app_id, &staged.snapshot, &path).await.map_err(internal)? else {
                        return Ok(Err(vec![problem(
                            "file_not_found",
                            format!("the app has no file `{path}`; create it with app_write"),
                        )
                        .with_path(&path)]));
                    };
                    let Ok(text) = String::from_utf8(file.bytes.to_vec()) else {
                        return Ok(Err(vec![problem("file_not_text", format!("`{path}` is not UTF-8 text")).with_path(&path)]));
                    };
                    match apply_edits(&text, &input.edits) {
                        Ok(text) => put_text(apps, &app_id, staged, &path, text).await,
                        Err(error) => Ok(Err(vec![edit_problem(error, &input.edits, &path)])),
                    }
                })
            }),
        )
        .await
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppPromoteInput {
    /// The file's path in the app, e.g. `lib/three.module.js` or `models/ship.glb`;
    /// `index.html` takes an HTML file as the page.
    pub path: String,
    /// A session file of this conversation, by id or name (list_session_files lists them). Its
    /// bytes are copied now; the session file is unchanged.
    pub file: String,
}

pub struct AppPromote;

#[async_trait::async_trait]
impl VizierTool for AppPromote {
    type Input = AppPromoteInput;
    type Output = Value;

    fn name() -> String {
        "app_promote".into()
    }

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Apps)
    }

    fn description(&self) -> String {
        "Stage a session file of this conversation as a file of this app, at a path the page \
         loads it from: a library you saved, a file you built, an image, a sound, a model, a \
         font or WebAssembly, of any size. Nothing is saved until app_save."
            .into()
    }

    async fn call(&self, input: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let (turn, apps) = app_of(ctx)?;
        let path = match clean_path(&input.path) {
            Ok(path) => path.to_string(),
            Err(refusal) => return Ok(refusal_of(refusal, &input.path)),
        };
        // The newest of the conversation's files with that id or name.
        let uploads = super::files::uploads(apps.storage(), &ctx.session)
            .await
            .map_err(internal)?;
        let found = uploads
            .iter()
            .rev()
            .find(|u| u.file_id == input.file || u.filename == input.file)
            .map(|u| u.file_id.clone());
        let source = match &found {
            Some(id) => apps.file_manager().locate(id).await.map_err(internal)?,
            None => None,
        };
        let (Some(file_id), Some(source)) = (found, source) else {
            return Ok(refusal(
                "invalid",
                vec![problem(
                    "session_file_not_found",
                    format!("this conversation has no file `{}`; list_session_files lists them", input.file),
                )
                .with_path(&path)],
            ));
        };
        let app_id = turn.app.id.clone();
        stage(
            ctx,
            None,
            Box::new(move |mut staged| {
                Box::pin(async move {
                    if path == PAGE_PATH {
                        let (_, bytes) = apps.file_manager().get(&file_id).await.map_err(internal)?;
                        let Ok(text) = String::from_utf8(bytes) else {
                            return Ok(Err(vec![problem("file_not_text", "the page must be UTF-8 HTML").with_path(&path)]));
                        };
                        return put_text(apps, &app_id, staged, &path, text).await;
                    }
                    let file = apps.copy_asset(&app_id, &path, &source).await.map_err(internal)?;
                    staged.snapshot.manifest.assets.insert(path, file);
                    Ok(Ok(staged))
                })
            }),
        )
        .await
    }
}

fn refusal_of(refusal_why: PathRefusal, path: &str) -> Value {
    refusal("invalid", vec![path_problem(refusal_why, path)])
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppRemoveInput {
    /// The file's path in the app. The page (`index.html`) cannot be removed.
    pub path: String,
}

pub struct AppRemove;

#[async_trait::async_trait]
impl VizierTool for AppRemove {
    type Input = AppRemoveInput;
    type Output = Value;

    fn name() -> String {
        "app_remove".into()
    }

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Apps)
    }

    fn description(&self) -> String {
        "Stage removing one file of this app. Earlier versions keep it. Nothing is saved until \
         app_save."
            .into()
    }

    async fn call(&self, input: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let path = input.path;
        if path == PAGE_PATH {
            return Ok(refusal(
                "invalid",
                vec![problem("page_required", "the page cannot be removed; change it with app_patch or app_write").with_path(&path)],
            ));
        }
        stage(
            ctx,
            None,
            Box::new(move |mut staged| {
                Box::pin(async move {
                    if staged.snapshot.manifest.assets.remove(&path).is_none() {
                        return Ok(Err(vec![problem("file_not_found", format!("the app has no file `{path}`")).with_path(&path)]));
                    }
                    Ok(Ok(staged))
                })
            }),
        )
        .await
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppManifestInput {
    /// Functions to add or replace (by name) and to remove.
    #[serde(default)]
    pub functions: Keyed<AppFunction>,
    /// Functions the page may call.
    #[serde(default)]
    pub page_callable: Names,
    /// Schedules to add or replace (by name) and to remove.
    #[serde(default)]
    pub schedules: Keyed<Schedule>,
    /// Page tools to add or replace (by name) and to remove.
    #[serde(default)]
    pub tools: Keyed<PageTool>,
    /// Replace the declared requirements.
    #[serde(default)]
    pub requires: Option<SetRequires>,
    /// Not here: add a migration with app_migrate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub migrations: Option<Value>,
}

pub struct AppManifest {
    /// Every tool name the driver can call besides the app's own.
    pub known: HashSet<String>,
}

#[async_trait::async_trait]
impl VizierTool for AppManifest {
    type Input = AppManifestInput;
    type Output = Value;

    fn name() -> String {
        "app_manifest".into()
    }

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Apps)
    }

    fn description(&self) -> String {
        "Stage keyed changes to this app's functions, page_callable, schedules, page tools and \
         requirements. Problems across items (a schedule running a function you have not staged \
         yet) wait for app_save. Nothing is saved until app_save."
            .into()
    }

    async fn call(&self, input: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        if input.migrations.is_some() {
            return Ok(refusal(
                "invalid",
                vec![problem("migrations_here", "add a migration with app_migrate")],
            ));
        }
        let patch = ManifestPatch {
            functions: input.functions,
            page_callable: input.page_callable,
            schedules: input.schedules,
            tools: input.tools,
            requires: input.requires,
            ..Default::default()
        };
        stage(
            ctx,
            Some(&self.known),
            Box::new(move |mut staged| {
                Box::pin(async move {
                    // The staged migrations stay: nothing of them is applied until the save.
                    let migrations = staged.snapshot.manifest.migrations.clone();
                    staged.snapshot.manifest = staged.snapshot.manifest.patched(&patch, &migrations);
                    Ok(Ok(staged))
                })
            }),
        )
        .await
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppMigrateInput {
    /// One migration, appended after the app's existing ones and run once when you save. Applied
    /// migrations never change.
    pub sql: String,
}

pub struct AppMigrate {
    pub known: HashSet<String>,
}

#[async_trait::async_trait]
impl VizierTool for AppMigrate {
    type Input = AppMigrateInput;
    type Output = Value;

    fn name() -> String {
        "app_migrate".into()
    }

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Apps)
    }

    fn description(&self) -> String {
        "Stage one migration of this app's database tables (SQL), run once when you save. The \
         person's data is kept. Nothing is saved until app_save."
            .into()
    }

    async fn call(&self, input: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        stage(
            ctx,
            Some(&self.known),
            Box::new(move |mut staged| {
                Box::pin(async move {
                    let migrations = &mut staged.snapshot.manifest.migrations;
                    let seq = migrations.len() as u32 + 1;
                    migrations.push(Migration { seq, sql: input.sql });
                    Ok(Ok(staged))
                })
            }),
        )
        .await
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppDetailsInput {
    /// A new name for the app, which the person gave it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// A new icon name for the app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

pub struct AppDetailsTool {
    pub known: HashSet<String>,
}

#[async_trait::async_trait]
impl VizierTool for AppDetailsTool {
    type Input = AppDetailsInput;
    type Output = Value;

    fn name() -> String {
        "app_details".into()
    }

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Apps)
    }

    fn description(&self) -> String {
        "Stage a new name, icon or description for this app. Nothing is saved until app_save.".into()
    }

    async fn call(&self, input: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let trimmed = |text: Option<String>| text.map(|t| t.trim().to_string());
        let (name, icon, description) = (trimmed(input.name), trimmed(input.icon), trimmed(input.description));
        if name.is_none() && icon.is_none() && description.is_none() {
            return Ok(refusal("invalid", vec![problem("no_change", "pass a name, an icon or a description")]));
        }
        stage(
            ctx,
            Some(&self.known),
            Box::new(move |mut staged| {
                Box::pin(async move {
                    if name.is_some() {
                        staged.details.name = name;
                    }
                    if icon.is_some() {
                        staged.details.icon = icon;
                    }
                    if description.is_some() {
                        staged.details.description = description;
                    }
                    Ok(Ok(staged))
                })
            }),
        )
        .await
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppSaveInput {}

pub struct AppSave {
    pub known: HashSet<String>,
}

#[async_trait::async_trait]
impl VizierTool for AppSave {
    type Input = AppSaveInput;
    type Output = Value;

    fn name() -> String {
        "app_save".into()
    }

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Apps)
    }

    fn description(&self) -> String {
        "Save everything staged as one new version of the app, run staged migrations, and check it \
         in the open app. Read app_read(part=\"staged\") first if unsure what will be saved. Before \
         your first change, call describe_tool_function(\"app_save\") and read its guide."
            .into()
    }

    async fn call(&self, _input: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let (turn, apps) = app_of(ctx)?;
        let held = apps.staging().lock().await;
        let app = current(apps, &turn.app.id).await?;
        let Some(staged) = apps.staged(&app).await.map_err(internal)? else {
            return Ok(json!({ "status": "nothing_staged" }));
        };
        if app.locked {
            return Ok(locked());
        }
        let base = apps
            .version_files(&app, staged.base_version)
            .await
            .map_err(internal)?
            .ok_or_else(|| VizierError("the staged change's base version is missing".into()))?;
        if is_empty(&base, &staged) {
            apps.discard_staged(&app.id).await.map_err(internal)?;
            return Ok(json!({ "status": "nothing_staged" }));
        }
        let origin = format!("driver:{}", ctx.session.0);
        let Some(mut change) = apps.staged_change(&app, &staged, origin).await.map_err(internal)? else {
            return Ok(refusal(
                "invalid",
                vec![problem("page_required", "the first version needs a page: stage index.html with app_write").with_path(PAGE_PATH)],
            ));
        };
        change.details.name = change.details.name.map(|n| n.chars().take(MAX_NAME_CHARS).collect());
        let applied = apps.applied_migrations(&app).await.map_err(internal)?;
        let problems: Vec<Value> = validate(
            &mut change.manifest,
            &Checks {
                known: Some(&self.known),
                applied: &applied,
            },
        )
        .into_iter()
        .map(|p| json!(p))
        .collect();
        if !problems.is_empty() {
            return Ok(refusal("invalid", problems));
        }
        let saved = apps.save(&app.id, change).await.map_err(internal)?;
        drop(held);
        let (version, migrations) = match saved {
            Saved::Added { version, migrations } => (version, migrations),
            Saved::Stale { latest, .. } => {
                return Ok(json!({
                    "status": "stale_base",
                    "problems": [problem("stale_base", format!(
                        "the app moved to version {latest} after you began staging on {}; app_discard and stage again",
                        staged.base_version
                    ))],
                    "base_version": staged.base_version,
                    "latest": latest,
                }));
            }
            Saved::Locked => return Ok(locked()),
            Saved::NotFound => return Err(VizierError("app_unavailable: the app was removed".into())),
            Saved::MigrationFailed(why) => {
                return Ok(refusal("migration_failed", vec![problem("migration_failed", why)]));
            }
            Saved::TooLarge { size, limit } => {
                return Ok(refusal(
                    "invalid",
                    vec![problem("page_too_large", format!("the page is {size} bytes; the limit is {limit}")).with_path(PAGE_PATH)],
                ));
            }
        };
        let verification = verify::verify(apps.transport(), &ctx.session, &app.id, version).await;
        if let Err(e) = apps.storage().set_app_verification(&app.id, version, &verification).await {
            tracing::warn!(app_id = %app.id, version, "could not save a version's check: {e}");
        }
        let mut result = json!({
            "status": "saved",
            "version": version,
            "verification": verification,
            "migrations_applied": migrations,
            "files": files_changed(&base, &staged.snapshot),
        });
        if result["verification"]["state"] == "problems" {
            result["hint"] = json!("The version is saved. Fix the problems by staging changes on it.");
        }
        Ok(result)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppDiscardInput {}

pub struct AppDiscard;

#[async_trait::async_trait]
impl VizierTool for AppDiscard {
    type Input = AppDiscardInput;
    type Output = Value;

    fn name() -> String {
        "app_discard".into()
    }

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Apps)
    }

    fn description(&self) -> String {
        "Drop everything staged for this app; the saved versions are unchanged.".into()
    }

    async fn call(&self, _input: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let (turn, apps) = app_of(ctx)?;
        let _held = apps.staging().lock().await;
        let app = current(apps, &turn.app.id).await?;
        let Some(staged) = apps.staged(&app).await.map_err(internal)? else {
            return Ok(json!({ "status": "nothing_staged" }));
        };
        let summary = apps.staged_summary(&app, &staged).await.map_err(internal)?;
        apps.discard_staged(&app.id).await.map_err(internal)?;
        Ok(json!({ "status": "discarded", "staged": summary }))
    }
}
