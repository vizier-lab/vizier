//! The staging tools: each stages one change into the app's one staged change and checks only
//! what that change could break; `save` checks the whole and makes one version. Nothing here
//! touches the database or the running version until `save`.

use anyhow::{Result, anyhow};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use vizier_core::{
    custom_tools::Problem,
    ui_pages::{
        edits::{Edit, EditError, apply_edits},
        limits::{MAX_EDITS, MAX_VERSION_BYTES},
    },
};

use super::{AppTool, Ctx, Reply, problem, refusal};
use crate::apps::{
    assets::{AssetRef, PAGE_PATH, PathRefusal, clean_path, digest, is_text_type, media_type},
    limits::{MAX_ICON_BYTES, MAX_NAME_CHARS},
    manifest::{self, Keyed, Manifest, ManifestPatch, Migration, PageTool},
    staged::{Staged, StagedSave, effective_manifest},
    store::Saved,
};

/// A file of a version or of the staged change.
pub(super) struct Snapshot {
    /// `None` only for a draft with no page yet.
    pub page_sha256: Option<String>,
    pub manifest: Manifest,
}

/// The version `version` of the app; a draft's version 0 is empty.
pub(super) fn snapshot(ctx: &Ctx<'_>, version: u32) -> Result<Option<Snapshot>> {
    if version == 0 {
        return Ok(Some(Snapshot {
            page_sha256: None,
            manifest: Manifest::draft(),
        }));
    }
    Ok(ctx.store.version(ctx.app_id, version)?.map(|v| Snapshot {
        page_sha256: Some(v.page_sha256),
        manifest: v.manifest,
    }))
}

pub(super) fn staged_snapshot(staged: &Staged) -> Snapshot {
    Snapshot {
        page_sha256: staged.page_sha256.clone(),
        manifest: staged.manifest.clone(),
    }
}

fn file_map(snapshot: &Snapshot) -> std::collections::BTreeMap<String, String> {
    let mut map: std::collections::BTreeMap<String, String> = snapshot
        .manifest
        .assets
        .iter()
        .map(|(path, file)| (path.clone(), file.sha256.clone()))
        .collect();
    if let Some(sha) = &snapshot.page_sha256 {
        map.insert(PAGE_PATH.to_string(), sha.clone());
    }
    map
}

pub(super) fn files_changed(base: &Snapshot, next: &Snapshot) -> Value {
    let (before, after) = (file_map(base), file_map(next));
    let added: Vec<&String> = after.keys().filter(|p| !before.contains_key(*p)).collect();
    let removed: Vec<&String> = before.keys().filter(|p| !after.contains_key(*p)).collect();
    let changed: Vec<&String> = after
        .iter()
        .filter(|(p, sha)| before.get(*p).is_some_and(|old| old != *sha))
        .map(|(p, _)| p)
        .collect();
    json!({ "added": added, "changed": changed, "removed": removed })
}

/// What the staged change would do to its base.
pub(super) fn summary(ctx: &Ctx<'_>, staged: &Staged) -> Result<Value> {
    let base = snapshot(ctx, staged.base_version)?.ok_or_else(|| anyhow!("the staged change's base version is missing"))?;
    let tools = json!(base.manifest.tools) != json!(staged.manifest.tools);
    let details = [
        ("name", staged.details.name.is_some()),
        ("icon", staged.details.icon.is_some()),
        ("description", staged.details.description.is_some()),
    ];
    Ok(json!({
        "files": files_changed(&base, &staged_snapshot(staged)),
        "manifest": if tools { vec!["tools"] } else { vec![] },
        "migrations": staged.manifest.migrations.len().saturating_sub(base.manifest.migrations.len()),
        "details": details.iter().filter(|(_, set)| *set).map(|(name, _)| *name).collect::<Vec<_>>(),
    }))
}

/// Whether saving would change nothing.
fn is_empty(ctx: &Ctx<'_>, staged: &Staged) -> Result<bool> {
    let summary = summary(ctx, staged)?;
    Ok(["added", "changed", "removed"]
        .iter()
        .all(|k| summary["files"][k].as_array().is_none_or(Vec::is_empty))
        && summary["manifest"].as_array().is_none_or(Vec::is_empty)
        && summary["migrations"] == 0
        && summary["details"].as_array().is_none_or(Vec::is_empty))
}

/// Run one staging step under the staging lock: load (or start) the staged change, apply the
/// step, refuse what it newly broke, and keep it.
pub(super) fn stage(ctx: &Ctx<'_>, step: impl FnOnce(Staged) -> Result<Result<Staged, Vec<Value>>>) -> Result<Reply> {
    let _held = ctx.store.staging_guard();
    let app = ctx.app()?;
    if app.locked {
        return Ok(json!({ "status": "locked" }).into());
    }
    let before = ctx.store.stage_base(&app)?;
    let after = match step(before.clone())? {
        Ok(after) => after,
        Err(problems) => return Ok(refusal("invalid", problems).into()),
    };
    let applied = ctx.store.applied_migrations(&app)?;
    let old = manifest::validate(&effective_manifest(&app, &before), &applied);
    let new: Vec<Value> = manifest::validate(&effective_manifest(&app, &after), &applied)
        .into_iter()
        .filter(|p| !old.contains(p))
        .map(|p| json!(p))
        .collect();
    if !new.is_empty() {
        return Ok(refusal("invalid", new).into());
    }
    ctx.store.put_staged(&app.id, &after)?;
    let staged = summary(ctx, &after)?;
    Ok(Reply {
        value: json!({ "status": "staged", "base_version": after.base_version, "staged": staged }),
        changed: Some("staged"),
        ..Default::default()
    })
}

fn at(path: &str, mut problem: Value) -> Value {
    problem["path"] = json!(path);
    problem
}

fn path_problem(refusal: PathRefusal, path: &str) -> Value {
    at(path, problem(refusal.code(), refusal.message(path)))
}

/// Put `bytes` at `path` of `staged`: the page, or a file it loads.
pub(super) fn put_file(ctx: &Ctx<'_>, mut staged: Staged, path: &str, bytes: &[u8]) -> Result<Result<Staged, Vec<Value>>> {
    if path == PAGE_PATH {
        let Ok(text) = std::str::from_utf8(bytes) else {
            return Ok(Err(vec![at(path, problem("file_not_text", "the page must be UTF-8 HTML"))]));
        };
        if text.trim().is_empty() {
            return Ok(Err(vec![at(path, problem("page_empty", "the page is empty"))]));
        }
        if bytes.len() > MAX_VERSION_BYTES {
            let why = format!("the page is {} bytes; the limit is {MAX_VERSION_BYTES}", bytes.len());
            return Ok(Err(vec![at(path, problem("page_too_large", why))]));
        }
        staged.page_sha256 = Some(ctx.store.put_blob(ctx.app_id, bytes)?);
    } else {
        ctx.store.put_blob(ctx.app_id, bytes)?;
        let file = AssetRef {
            sha256: digest(bytes),
            media_type: media_type(path),
            size: bytes.len() as u64,
        };
        staged.manifest.assets.insert(path.to_string(), file);
    }
    Ok(Ok(staged))
}

/// The bytes at `path` of a snapshot, with their type.
pub(super) fn read_file(ctx: &Ctx<'_>, snapshot: &Snapshot, path: &str) -> Result<Option<(String, Vec<u8>)>> {
    let (sha, kind) = if path == PAGE_PATH {
        (snapshot.page_sha256.clone(), "text/html; charset=utf-8".to_string())
    } else {
        match snapshot.manifest.assets.get(path) {
            Some(file) => (Some(file.sha256.clone()), file.media_type.clone()),
            None => (None, String::new()),
        }
    };
    let Some(sha) = sha else {
        return Ok(None);
    };
    Ok(ctx.store.blob(ctx.app_id, &sha)?.map(|bytes| (kind, bytes)))
}

/// `path` when the driver may write text to it.
fn text_path(path: &str) -> Result<&str, Vec<Value>> {
    let path = clean_path(path).map_err(|refusal| vec![path_problem(refusal, path)])?;
    if path != PAGE_PATH && !is_text_type(&media_type(path)) {
        let why = format!("`{path}` is not a text file; put binary files in with app_promote");
        return Err(vec![at(path, problem("file_not_text", why))]);
    }
    Ok(path)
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
    at(path, json!(found))
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WriteInput {
    /// The file's path in the app, relative, e.g. `src/main.js`; `index.html` is the page. The
    /// page loads other files by this path.
    pub path: String,
    /// The whole text of the file.
    pub content: String,
}

pub struct Write;

impl AppTool for Write {
    type Input = WriteInput;
    const NAME: &'static str = "write";
    const DESCRIPTION: &'static str = "Stage a whole text file of this app: the page (`index.html`) or a script, \
style or data file it loads. Nothing is saved until app_save.";

    fn run(input: WriteInput, ctx: Ctx<'_>) -> Result<Reply> {
        let path = match text_path(&input.path) {
            Ok(path) => path,
            Err(problems) => return Ok(refusal("invalid", problems).into()),
        };
        stage(&ctx, |staged| put_file(&ctx, staged, path, input.content.as_bytes()))
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PatchInput {
    /// The file's path in the app; `index.html` is the page.
    pub path: String,
    /// Exact find/replace pairs applied in order; each `find` must occur exactly once where it is
    /// applied. Read the file with app_read(path=…) first.
    pub edits: Vec<Edit>,
}

pub struct Patch;

impl AppTool for Patch {
    type Input = PatchInput;
    const NAME: &'static str = "patch";
    const DESCRIPTION: &'static str = "Stage exact find/replace edits to one text file of this app, the page \
(`index.html`) included. Prefer this to rewriting a file. Nothing is saved until app_save.";

    fn run(input: PatchInput, ctx: Ctx<'_>) -> Result<Reply> {
        let path = match text_path(&input.path) {
            Ok(path) => path,
            Err(problems) => return Ok(refusal("invalid", problems).into()),
        };
        if input.edits.is_empty() || input.edits.len() > MAX_EDITS {
            let why = format!("edits holds 1 to {MAX_EDITS} pairs");
            return Ok(refusal("invalid", vec![at(path, problem("edit_count", why))]).into());
        }
        stage(&ctx, |staged| {
            let Some((_, bytes)) = read_file(&ctx, &staged_snapshot(&staged), path)? else {
                let why = format!("the app has no file `{path}`; create it with app_write");
                return Ok(Err(vec![at(path, problem("file_not_found", why))]));
            };
            let Ok(text) = String::from_utf8(bytes) else {
                return Ok(Err(vec![at(path, problem("file_not_text", format!("`{path}` is not UTF-8 text")))]));
            };
            match apply_edits(&text, &input.edits) {
                Ok(text) => put_file(&ctx, staged, path, text.as_bytes()),
                Err(error) => Ok(Err(vec![edit_problem(error, &input.edits, path)])),
            }
        })
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveInput {
    /// The file's path in the app. The page (`index.html`) cannot be removed.
    pub path: String,
}

pub struct Remove;

impl AppTool for Remove {
    type Input = RemoveInput;
    const NAME: &'static str = "remove";
    const DESCRIPTION: &'static str = "Stage removing one file of this app. Earlier versions keep it. \
Nothing is saved until app_save.";

    fn run(input: RemoveInput, ctx: Ctx<'_>) -> Result<Reply> {
        let path = input.path;
        if path == PAGE_PATH {
            let why = "the page cannot be removed; change it with app_patch or app_write";
            return Ok(refusal("invalid", vec![at(&path, problem("page_required", why))]).into());
        }
        stage(&ctx, |mut staged| {
            if staged.manifest.assets.remove(&path).is_none() {
                return Ok(Err(vec![at(&path, problem("file_not_found", format!("the app has no file `{path}`")))]));
            }
            Ok(Ok(staged))
        })
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ManifestInput {
    /// Page tools to add or replace (by name) and to remove.
    #[serde(default)]
    pub tools: Keyed<PageTool>,
}

pub struct ManifestTool;

impl AppTool for ManifestTool {
    type Input = ManifestInput;
    const NAME: &'static str = "manifest";
    const DESCRIPTION: &'static str = "Stage keyed changes to the tools this app's page answers. \
Nothing is saved until app_save.";

    fn run(input: ManifestInput, ctx: Ctx<'_>) -> Result<Reply> {
        let patch = ManifestPatch {
            tools: input.tools,
            ..Default::default()
        };
        stage(&ctx, |mut staged| {
            // The staged migrations stay: nothing of them is applied until the save.
            let migrations = staged.manifest.migrations.clone();
            staged.manifest = staged.manifest.patched(&patch, &migrations);
            Ok(Ok(staged))
        })
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MigrateInput {
    /// One migration, appended after the app's existing ones and run once when you save. Applied
    /// migrations never change.
    pub sql: String,
}

pub struct Migrate;

impl AppTool for Migrate {
    type Input = MigrateInput;
    const NAME: &'static str = "migrate";
    const DESCRIPTION: &'static str = "Stage one migration of this app's database tables (SQL), run once when \
you save. The person's data is kept. Nothing is saved until app_save.";

    fn run(input: MigrateInput, ctx: Ctx<'_>) -> Result<Reply> {
        stage(&ctx, |mut staged| {
            let seq = staged.manifest.migrations.len() as u32 + 1;
            staged.manifest.migrations.push(Migration { seq, sql: input.sql });
            Ok(Ok(staged))
        })
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DetailsInput {
    /// A new name for the app: a short one that says what it is for.
    #[serde(default)]
    pub name: Option<String>,
    /// A new icon for the app: one of the names app_guide lists under Icons.
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    /// True only when the person asked in the chat for this name or icon. Without it, a name or
    /// icon the person set themselves is kept.
    #[serde(default)]
    pub asked_by_person: bool,
}

pub struct Details;

impl AppTool for Details {
    type Input = DetailsInput;
    const NAME: &'static str = "details";
    const DESCRIPTION: &'static str = "Give this app a name, icon or description. An app with no saved \
version yet takes its name and icon at once; otherwise nothing is saved until app_save.";

    fn run(input: DetailsInput, ctx: Ctx<'_>) -> Result<Reply> {
        let trimmed = |text: Option<String>| text.map(|t| t.trim().to_string());
        let mut name = trimmed(input.name)
            .map(|n| n.chars().take(MAX_NAME_CHARS).collect::<String>())
            .filter(|n| !n.is_empty());
        let (mut icon, description) = (trimmed(input.icon), trimmed(input.description));
        if name.is_none() && icon.is_none() && description.is_none() {
            return Ok(refusal("invalid", vec![problem("no_change", "pass a name, an icon or a description")]).into());
        }
        if icon.as_ref().is_some_and(|i| i.len() > MAX_ICON_BYTES) {
            return Ok(refusal("invalid", vec![problem("icon_too_long", "the icon is a short name")]).into());
        }

        let app = ctx.app()?;
        if app.locked {
            return Ok(json!({ "status": "locked" }).into());
        }
        let mut kept = vec![];
        if !input.asked_by_person {
            if app.name_by_person && name.take().is_some() {
                kept.push("name");
            }
            if app.icon_by_person && icon.take().is_some() {
                kept.push("icon");
            }
        }

        // A draft shows its name and icon while the first version is still being built.
        let mut applied = vec![];
        if app.latest_version == 0 && (name.is_some() || icon.is_some()) {
            let _held = ctx.store.staging_guard();
            let (new_name, new_icon) = (name.take(), icon.take());
            applied.extend(new_name.is_some().then_some("name"));
            applied.extend(new_icon.is_some().then_some("icon"));
            ctx.store.update(ctx.app_id, |app| {
                if let Some(name) = new_name {
                    app.name = name;
                }
                if let Some(icon) = new_icon {
                    app.icon = Some(icon).filter(|i| !i.is_empty());
                    app.picture = None;
                }
            })?;
        }

        let mut reply = if name.is_some() || icon.is_some() || description.is_some() {
            stage(&ctx, |mut staged| {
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
            })?
        } else if applied.is_empty() {
            json!({ "status": "kept" }).into()
        } else {
            json!({ "status": "applied" }).into()
        };
        if !applied.is_empty() {
            reply.value["applied"] = json!(applied);
            reply.changed = Some("details");
        }
        if !kept.is_empty() {
            reply.value["kept"] = json!(kept);
            reply.value["why_kept"] = json!("the person set these; pass asked_by_person only if they asked for the change");
        }
        Ok(reply)
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoInput {}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveInput {
    /// One short line saying what changed for the person, such as "Add a monthly total". It is
    /// shown in the app's version history.
    #[serde(default)]
    pub summary: Option<String>,
}

/// The longest line kept about a version.
const MAX_SUMMARY_CHARS: usize = 120;

/// A summary as one line, or none when it says nothing.
fn one_line(summary: Option<String>) -> Option<String> {
    let words = summary?.split_whitespace().collect::<Vec<_>>().join(" ");
    let line: String = words.chars().take(MAX_SUMMARY_CHARS).collect();
    Some(line).filter(|line| !line.is_empty())
}

pub struct Save;

impl AppTool for Save {
    type Input = SaveInput;
    const NAME: &'static str = "save";
    const DESCRIPTION: &'static str = "Save everything staged as one new version of the app and run staged \
migrations. Pass `summary`, one short line on what changed. Read app_read(part=\"staged\") first if unsure \
what will be saved. Before your first change, call app_guide. Then try it with app_test_open.";

    fn run(input: SaveInput, ctx: Ctx<'_>) -> Result<Reply> {
        let _held = ctx.store.staging_guard();
        let app = ctx.app()?;
        let Some(staged) = ctx.store.staged(&app.id)? else {
            return Ok(json!({ "status": "nothing_staged" }).into());
        };
        if is_empty(&ctx, &staged)? {
            ctx.store.discard_staged(&app.id)?;
            return Ok(json!({ "status": "nothing_staged" }).into());
        }
        let base = snapshot(&ctx, staged.base_version)?.ok_or_else(|| anyhow!("the staged change's base version is missing"))?;
        let files = files_changed(&base, &staged_snapshot(&staged));
        let saved = match ctx.store.save_staged(&app.id, one_line(input.summary))? {
            StagedSave::Done(saved) => saved,
            StagedSave::NothingStaged => return Ok(json!({ "status": "nothing_staged" }).into()),
            StagedSave::NoPage => {
                let why = "the first version needs a page: stage index.html with app_write";
                return Ok(refusal("invalid", vec![at(PAGE_PATH, problem("page_required", why))]).into());
            }
            StagedSave::Invalid(problems) => {
                return Ok(refusal("invalid", problems.into_iter().map(|p| json!(p)).collect()).into());
            }
        };
        let value = match saved {
            Saved::Added { version, migrations } => {
                return Ok(Reply {
                    value: json!({ "status": "saved", "version": version, "migrations_applied": migrations, "files": files }),
                    changed: Some("version"),
                    ..Default::default()
                });
            }
            Saved::Stale { .. } => {
                let why = format!(
                    "the app moved on after you began staging on {}; app_discard and stage again",
                    staged.base_version
                );
                refusal("stale_base", vec![problem("stale_base", why)])
            }
            Saved::Locked => json!({ "status": "locked" }),
            Saved::NotFound => return Err(anyhow!("app_unavailable: the app was removed")),
            Saved::MigrationFailed(why) => refusal("migration_failed", vec![problem("migration_failed", why)]),
            Saved::TooLarge { .. } => {
                refusal("invalid", vec![at(PAGE_PATH, problem("page_too_large", "the page is too large"))])
            }
        };
        Ok(value.into())
    }
}

pub struct Discard;

impl AppTool for Discard {
    type Input = NoInput;
    const NAME: &'static str = "discard";
    const DESCRIPTION: &'static str = "Drop everything staged for this app; the saved versions are unchanged.";
    const LOCKED: bool = true;

    fn run(_: NoInput, ctx: Ctx<'_>) -> Result<Reply> {
        let _held = ctx.store.staging_guard();
        let Some(staged) = ctx.store.staged(ctx.app_id)? else {
            return Ok(json!({ "status": "nothing_staged" }).into());
        };
        let summary = summary(&ctx, &staged)?;
        ctx.store.discard_staged(ctx.app_id)?;
        Ok(Reply {
            value: json!({ "status": "discarded", "staged": summary }),
            changed: Some("staged"),
            ..Default::default()
        })
    }
}
