//! What reads the app or changes what is not a version: its data, files and badge.

use anyhow::Result;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use vizier_core::{storage::diff::diff_lines, ui_pages};

use super::{
    AppTool, Ctx, OutFile, Reply,
    stage::{Snapshot, files_changed, read_file, snapshot, staged_snapshot, summary},
};
use crate::apps::{
    assets::{PAGE_PATH, is_text},
    database::QueryMode,
    limits::DRIVER_QUERY,
    manifest::Manifest,
    staged::effective_manifest,
};

const GUIDE: &str = include_str!("../../../assets/app-guide.md");
/// Every icon an app can take; `scripts/app-icons.test.mjs` keeps it like the picker's.
const ICONS: &str = include_str!("../../../assets/app-icons.txt");

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GuidePart {
    /// How apps work and how to change them.
    #[default]
    Guide,
    /// The elements a page is drawn with.
    Elements,
    /// Worked examples of those elements.
    Examples,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GuideInput {
    #[serde(default)]
    pub part: GuidePart,
}

pub struct Guide;

impl AppTool for Guide {
    type Input = GuideInput;
    const NAME: &'static str = "guide";
    const DESCRIPTION: &'static str = "How to build and change this app. Read it before your first change; \
part=\"elements\" or \"examples\" describe what the page is drawn with.";
    const LOCKED: bool = true;

    fn run(input: GuideInput, _: Ctx<'_>) -> Result<Reply> {
        let text = match input.part {
            GuidePart::Guide => format!("{GUIDE}\n## Icons\n\nThe names `icon` takes, by group:\n\n{ICONS}"),
            GuidePart::Elements => ui_pages::ELEMENTS.to_string(),
            GuidePart::Examples => ui_pages::EXAMPLES.to_string(),
        };
        Ok(json!({ "guide": text }).into())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReadPart {
    Page,
    Manifest,
    Migrations,
    /// Every file of the app: `index.html` (the page) and the files it loads.
    Files,
    /// What app_save would save: the staged change against its base version.
    Staged,
    #[default]
    All,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadInput {
    /// A saved version to read; by default the staged change, or the latest version when
    /// nothing is staged.
    #[serde(default)]
    pub version: Option<u32>,
    /// What to return; everything by default.
    #[serde(default)]
    pub part: ReadPart,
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
            out.push(match line.op.as_str() {
                "insert" => '+',
                "delete" => '-',
                _ => ' ',
            });
            out.push_str(&line.text);
            out.push('\n');
        }
    }
    out
}

fn text_of(ctx: &Ctx<'_>, snapshot: &Snapshot, path: &str) -> Result<Option<String>> {
    Ok(read_file(ctx, snapshot, path)?
        .filter(|(kind, bytes)| is_text(kind, bytes))
        .and_then(|(_, bytes)| String::from_utf8(bytes).ok()))
}

/// The manifest without the file map, which `part="files"` lists.
fn shown(manifest: &Manifest) -> Manifest {
    Manifest {
        assets: Default::default(),
        ..manifest.clone()
    }
}

pub struct Read;

impl AppTool for Read {
    type Input = ReadInput;
    const NAME: &'static str = "read";
    const DESCRIPTION: &'static str = "Read this app: the page source, one file by path, the list of files, the \
manifest and migrations of the staged change (by default) or a saved version, what app_save would save \
(part=\"staged\"), and the diff from a saved version. Read before patching a file you did not just write.";
    const LOCKED: bool = true;

    fn run(input: ReadInput, ctx: Ctx<'_>) -> Result<Reply> {
        let app = ctx.app()?;
        let staged = match input.version {
            Some(_) => None,
            None => ctx.store.staged(&app.id)?,
        };
        if input.part == ReadPart::Staged {
            let Some(staged) = staged else {
                return Ok(json!({ "status": "nothing_staged", "latest": app.latest_version }).into());
            };
            let summary = summary(&ctx, &staged)?;
            return Ok(json!({ "status": "ok", "base_version": staged.base_version, "staged": summary }).into());
        }
        let version = staged
            .as_ref()
            .map_or(input.version.unwrap_or(app.latest_version), |s| s.base_version);
        let missing = |version: u32| json!({ "status": "not_found", "version": version, "latest": app.latest_version });
        let (read, manifest) = match &staged {
            Some(staged) => (staged_snapshot(staged), effective_manifest(&app, staged)),
            None => {
                let Some(read) = snapshot(&ctx, version)? else {
                    return Ok(missing(version).into());
                };
                let manifest = read.manifest.clone();
                (read, manifest)
            }
        };
        let mut out = json!({
            "status": "ok",
            "version": version,
            "staged": staged.is_some(),
            "running": app.current_version,
        });
        if let Some(path) = &input.path {
            let Some((kind, bytes)) = read_file(&ctx, &read, path)? else {
                return Ok(json!({ "status": "not_found", "version": version, "path": path }).into());
            };
            out["path"] = json!(path);
            out["media_type"] = json!(kind);
            out["size"] = json!(bytes.len());
            if is_text(&kind, &bytes) {
                out["content"] = json!(String::from_utf8_lossy(&bytes));
            }
        } else {
            match input.part {
                ReadPart::Page => out["page"] = json!(text_of(&ctx, &read, PAGE_PATH)?.unwrap_or_default()),
                ReadPart::Manifest => out["manifest"] = json!(shown(&manifest)),
                ReadPart::All => {
                    out["page"] = json!(text_of(&ctx, &read, PAGE_PATH)?.unwrap_or_default());
                    out["manifest"] = json!(shown(&manifest));
                    out["files_count"] = json!(manifest.assets.len() + usize::from(read.page_sha256.is_some()));
                }
                ReadPart::Migrations => out["migrations"] = json!(manifest.migrations),
                ReadPart::Files => {
                    let mut files: Vec<Value> = manifest
                        .assets
                        .iter()
                        .map(|(path, file)| json!({ "path": path, "media_type": file.media_type, "size": file.size }))
                        .collect();
                    if let Some((kind, bytes)) = read_file(&ctx, &read, PAGE_PATH)? {
                        files.insert(0, json!({ "path": PAGE_PATH, "media_type": kind, "size": bytes.len() }));
                    }
                    out["files"] = json!(files);
                }
                ReadPart::Staged => {}
            }
        }
        if let Some(from) = input.diff_from {
            let Some(old) = snapshot(&ctx, from)? else {
                return Ok(missing(from).into());
            };
            out["files_changed"] = files_changed(&old, &read);
            let diff = match &input.path {
                Some(path) => unified(
                    path,
                    &text_of(&ctx, &old, path)?.unwrap_or_default(),
                    &text_of(&ctx, &read, path)?.unwrap_or_default(),
                ),
                None => {
                    let pretty = |m: &Manifest| serde_json::to_string_pretty(&shown(m)).unwrap_or_default();
                    format!(
                        "{}{}",
                        unified(
                            PAGE_PATH,
                            &text_of(&ctx, &old, PAGE_PATH)?.unwrap_or_default(),
                            &text_of(&ctx, &read, PAGE_PATH)?.unwrap_or_default(),
                        ),
                        unified("manifest", &pretty(&old.manifest), &pretty(&manifest)),
                    )
                }
            };
            out["diff"] = json!(diff);
        }
        Ok(out.into())
    }
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Read,
    Write,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QueryInput {
    /// One SQL statement. Use `?` placeholders for values.
    pub sql: String,
    #[serde(default)]
    pub params: Vec<Value>,
    /// `read` (the default) or `write`.
    #[serde(default)]
    pub mode: Mode,
}

pub struct Query;

impl AppTool for Query {
    type Input = QueryInput;
    const NAME: &'static str = "query";
    const DESCRIPTION: &'static str = "Run one SQL statement on this app's own database: rows come back as \
arrays in the order of `columns`. Pass mode=\"write\" to change data. Changing tables needs a migration \
(app_migrate).";
    const LOCKED: bool = true;

    fn run(input: QueryInput, ctx: Ctx<'_>) -> Result<Reply> {
        let mode = match input.mode {
            Mode::Read => QueryMode::Read,
            Mode::Write => QueryMode::Write,
        };
        Ok(match ctx.store.database(ctx.app_id)?.query(&input.sql, &input.params, mode, DRIVER_QUERY) {
            Ok(done) => {
                let mut out = json!({ "status": "ok", "columns": done.columns, "rows": done.rows });
                if let Some(changes) = done.changes {
                    out["changes"] = json!(changes);
                }
                Reply {
                    value: out,
                    changed: (!done.changed_tables.is_empty()).then_some("data"),
                    ..Default::default()
                }
            }
            Err(e) => json!({ "status": e.status(), "reason": e.reason() }).into(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FileAction {
    List,
    /// Copy an upload of this conversation into the app.
    Keep,
    /// Copy an app file into this conversation.
    Share,
    Delete,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FilesInput {
    pub action: FileAction,
    /// For keep: the upload's name or id. For share and delete: the app file's id or name.
    #[serde(default)]
    pub id: Option<String>,
}

pub struct Files;

impl AppTool for Files {
    type Input = FilesInput;
    const NAME: &'static str = "files";
    const DESCRIPTION: &'static str = "The app's own files, which outlive every conversation: list them (with \
this conversation's uploads), keep an upload in the app, share an app file into this conversation so you \
can read it with the file tools, or delete one.";
    const LOCKED: bool = true;

    fn wants(input: &FilesInput) -> Option<String> {
        (input.action == FileAction::Keep).then(|| input.id.clone()).flatten()
    }

    fn run(input: FilesInput, ctx: Ctx<'_>) -> Result<Reply> {
        let files = ctx.store.database(ctx.app_id)?.files()?;
        if input.action == FileAction::List {
            return Ok(json!({ "app_files": files, "uploads": ctx.uploads }).into());
        }
        let Some(wanted) = input.id else {
            return Ok(json!({ "status": "invalid", "reason": "name the file in `id`" }).into());
        };
        let not_found = || Reply::from(json!({ "status": "not_found", "id": wanted }));
        let changed = |value: Value| Reply {
            value,
            changed: Some("files"),
            ..Default::default()
        };
        if input.action == FileAction::Keep {
            let Some((upload, bytes)) = ctx.fetched else {
                return Ok(not_found());
            };
            return Ok(
                match ctx.store.keep_file(ctx.app_id, &upload.name, &upload.media_type, &bytes, "conversation")? {
                    Some(file) => changed(json!({ "status": "ok", "file": file })),
                    None => json!({ "status": "too_large", "reason": "the file does not fit in the app" }).into(),
                },
            );
        }
        let Some(file) = files.iter().find(|f| f.id == wanted || f.name == wanted) else {
            return Ok(not_found());
        };
        if input.action == FileAction::Delete {
            ctx.store.delete_file(ctx.app_id, &file.id)?;
            return Ok(changed(json!({ "status": "ok" })));
        }
        Ok(match ctx.store.file_bytes(ctx.app_id, &file.id)? {
            Some(bytes) => Reply {
                value: json!({ "status": "ok", "name": file.name }),
                files: vec![OutFile {
                    name: file.name.clone(),
                    bytes,
                }],
                changed: None,
            },
            None => not_found(),
        })
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BadgeInput {
    /// The number on the app's tile; null or 0 takes it away.
    #[serde(default)]
    pub count: Option<i64>,
}

pub struct SetBadge;

impl AppTool for SetBadge {
    type Input = BadgeInput;
    const NAME: &'static str = "set_badge";
    const DESCRIPTION: &'static str = "Set the count shown on this app's tile on the person's rail, such as \
items waiting for them; null takes it away.";

    fn run(input: BadgeInput, ctx: Ctx<'_>) -> Result<Reply> {
        let badge = match input.count {
            Some(count) if count < 0 => {
                return Ok(json!({ "status": "invalid", "reason": "count cannot be negative" }).into());
            }
            Some(0) => None,
            count => count,
        };
        if ctx.store.update(ctx.app_id, |app| app.badge = badge)?.is_none() {
            anyhow::bail!("app_unavailable: the app was removed");
        }
        Ok(Reply {
            value: json!({ "status": "ok" }),
            changed: Some("badge"),
            ..Default::default()
        })
    }
}
