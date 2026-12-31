//! Finding files, and text in them. Ignored files and files that may hold credentials stay out.

use anyhow::Result;
use ignore::{WalkBuilder, overrides::OverrideBuilder};
use regex::RegexBuilder;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{At, ProjectTool};
use crate::projects::{
    path::{Found, Place, is_secret},
    policy::action::{Access, Action},
    refuse,
    walk::{self, is_binary},
};

const MAX_LISTED: usize = 1000;
const DEFAULT_MATCHES: usize = 200;
const MAX_MATCHES: usize = 1000;
const MAX_LINE_CHARS: usize = 500;
const MAX_SEARCHED_BYTES: u64 = 4 * 1024 * 1024;

fn reads(path: &Option<String>, place: &Place) -> Result<Vec<Action>> {
    Ok(vec![Action::path(&place.find(path.as_deref().unwrap_or_default()), Access::Read)])
}

fn from(path: &Option<String>, place: &Place) -> Result<Found> {
    let found = place.find(path.as_deref().unwrap_or_default());
    if !found.path.exists() {
        return Err(refuse("not_found", format!("{} is not there.", found.rel)));
    }
    Ok(found)
}

fn matching(walk: &mut WalkBuilder, from: &Found, glob: &str) -> Result<()> {
    let wrong = |e: ignore::Error| refuse("invalid", format!("“{glob}” is not a pattern: {e}"));
    let mut overrides = OverrideBuilder::new(&from.path);
    overrides.add(glob).map_err(wrong)?;
    walk.overrides(overrides.build().map_err(wrong)?);
    Ok(())
}

/// What paths in an answer are named from: the working folder, or the folder itself outside it.
fn named_from<'a>(found: &'a Found, place: &'a Place) -> &'a std::path::Path {
    if found.path.starts_with(&place.cwd) { &place.cwd } else { &found.path }
}

#[derive(Deserialize, JsonSchema)]
pub struct ListFilesInput {
    /// The folder. Default: the project's.
    #[serde(default)]
    path: Option<String>,
    /// How many folders deep, 1 to 10. Default 2.
    #[serde(default)]
    depth: Option<usize>,
}

pub struct ListFiles;

impl ProjectTool for ListFiles {
    type Input = ListFilesInput;
    const NAME: &'static str = "list_files";
    const DESCRIPTION: &'static str = "List a folder. A folder's path ends in `/`. What git ignores is left out.";

    fn needs(input: &Self::Input, place: &Place) -> Result<Vec<Action>> {
        reads(&input.path, place)
    }

    fn run(input: Self::Input, at: &At<'_>) -> Result<Value> {
        let found = from(&input.path, at.place)?;
        let mut walk = walk::builder(&found.path, false);
        walk.max_depth(Some(input.depth.unwrap_or(2).clamp(1, 10)));
        let mut paths: Vec<String> = walk::entries(&walk, named_from(&found, at.place)).take(MAX_LISTED + 1).map(|e| if e.folder { format!("{}/", e.rel) } else { e.rel }).collect();
        let truncated = paths.len() > MAX_LISTED;
        paths.truncate(MAX_LISTED);
        Ok(json!({ "paths": paths, "truncated": truncated }))
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct GlobInput {
    /// Such as `**/*.rs` or `src/**/test_*.py`.
    pattern: String,
    /// The folder to look in. Default: the project's.
    #[serde(default)]
    path: Option<String>,
}

pub struct Glob;

impl ProjectTool for Glob {
    type Input = GlobInput;
    const NAME: &'static str = "glob";
    const DESCRIPTION: &'static str = "Find files by a pattern of their path. What git ignores is left out.";

    fn needs(input: &Self::Input, place: &Place) -> Result<Vec<Action>> {
        reads(&input.path, place)
    }

    fn run(input: Self::Input, at: &At<'_>) -> Result<Value> {
        let found = from(&input.path, at.place)?;
        let mut walk = walk::builder(&found.path, false);
        matching(&mut walk, &found, &input.pattern)?;
        let mut paths: Vec<String> = walk::entries(&walk, named_from(&found, at.place)).filter(|e| !e.folder).take(MAX_LISTED + 1).map(|e| e.rel).collect();
        let truncated = paths.len() > MAX_LISTED;
        paths.truncate(MAX_LISTED);
        Ok(json!({ "paths": paths, "truncated": truncated }))
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct GrepInput {
    /// A regular expression.
    pattern: String,
    /// The file or folder to look in. Default: the project's folder.
    #[serde(default)]
    path: Option<String>,
    /// Look only in files whose path matches, such as `*.rs`.
    #[serde(default)]
    glob: Option<String>,
    #[serde(default)]
    ignore_case: bool,
    /// How many lines to show around each match, up to 5.
    #[serde(default)]
    context: usize,
    /// Default 200, at most 1000.
    #[serde(default)]
    max_matches: Option<usize>,
}

pub struct Grep;

impl ProjectTool for Grep {
    type Input = GrepInput;
    const NAME: &'static str = "grep";
    const DESCRIPTION: &'static str = "Search the text of files with a regular expression. What git ignores, binary files and files that may hold credentials are left out.";

    fn needs(input: &Self::Input, place: &Place) -> Result<Vec<Action>> {
        reads(&input.path, place)
    }

    fn run(input: Self::Input, at: &At<'_>) -> Result<Value> {
        let pattern = RegexBuilder::new(&input.pattern).case_insensitive(input.ignore_case).build().map_err(|e| refuse("invalid", format!("“{}” is not a regular expression: {e}", input.pattern)))?;
        let found = from(&input.path, at.place)?;
        let most = input.max_matches.unwrap_or(DEFAULT_MATCHES).clamp(1, MAX_MATCHES);
        let around = input.context.min(5);
        let files: Vec<(std::path::PathBuf, String)> = if found.path.is_file() {
            // Asked for by name, and allowed by name.
            vec![(found.path.clone(), found.rel.clone())]
        } else {
            let mut walk = walk::builder(&found.path, false);
            if let Some(glob) = &input.glob {
                matching(&mut walk, &found, glob)?;
            }
            walk::entries(&walk, named_from(&found, at.place)).filter(|e| !e.folder && !is_secret(e.rel.rsplit('/').next().unwrap_or_default())).map(|e| (e.path, e.rel)).collect()
        };
        let cut = |line: &str| line.chars().take(MAX_LINE_CHARS).collect::<String>();
        let mut matches = vec![];
        let mut truncated = false;
        'files: for (path, rel) in files {
            if *at.cancelled.borrow() {
                break;
            }
            if std::fs::metadata(&path).map_or(true, |m| m.len() > MAX_SEARCHED_BYTES) {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else { continue };
            if is_binary(&bytes) {
                continue;
            }
            let text = String::from_utf8_lossy(&bytes);
            let lines: Vec<&str> = text.lines().collect();
            for (i, line) in lines.iter().enumerate().filter(|(_, line)| pattern.is_match(line)) {
                if matches.len() == most {
                    truncated = true;
                    break 'files;
                }
                let mut found = json!({ "path": rel, "line": i + 1, "text": cut(line) });
                if around > 0 {
                    found["before"] = lines[i.saturating_sub(around)..i].iter().map(|l| cut(l)).collect();
                    found["after"] = lines[i + 1..(i + 1 + around).min(lines.len())].iter().map(|l| cut(l)).collect();
                }
                matches.push(found);
            }
        }
        Ok(json!({ "matches": matches, "truncated": truncated }))
    }
}
