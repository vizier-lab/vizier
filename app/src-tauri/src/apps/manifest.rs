//! The app manifest: what a version of an app
//! is besides its page. The driver changes it only through keyed operations
//! ([`ManifestPatch`]), never as one blob, so a stale driver cannot drop a migration.

use std::collections::{BTreeMap, HashSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    assets::{AssetRef, PAGE_PATH, clean_path},
    limits::*,
};
use vizier_core::{
    agents::client::declare::{self, ClientToolDeclaration},
    custom_tools::{Problem, naming},
};

/// The shape this build writes.
pub const MANIFEST_VERSION: u32 = 1;

/// The longest page tool name.
const MAX_NAME_BYTES: usize = 48;

/// One change to the app database's tables, run once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Migration {
    pub seq: u32,
    pub sql: String,
}

fn empty_object_schema() -> Value {
    json!({ "type": "object", "properties": {} })
}

/// A tool the driver calls and the open page answers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PageTool {
    pub name: String,
    pub description: String,
    #[serde(default = "empty_object_schema")]
    pub input_schema: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_schema: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u64>,
    #[serde(default)]
    pub ends_turn: bool,
}

impl PageTool {
    /// The client tool declaration the page registers under `category`. It is never
    /// deferrable: a call needs the open app.
    pub fn declaration(&self, category: &str) -> ClientToolDeclaration {
        ClientToolDeclaration {
            name: self.name.clone(),
            category: Some(category.to_string()),
            description: self.description.clone(),
            input_schema: self.input_schema.clone(),
            output_schema: self.output_schema.clone(),
            timeout_secs: self.timeout_secs,
            deferrable: false,
            ends_turn: self.ends_turn,
        }
    }
}

fn manifest_version() -> u32 {
    MANIFEST_VERSION
}

fn entry() -> String {
    "page".into()
}

/// One version of an app besides its page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    #[serde(default = "manifest_version")]
    pub manifest_version: u32,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub description: String,
    /// The version's page blob; reserved for more pages later.
    #[serde(default = "entry")]
    pub entry: String,
    /// Append-only across versions.
    #[serde(default)]
    pub migrations: Vec<Migration>,
    #[serde(default)]
    pub tools: Vec<PageTool>,
    /// The version's files besides the page, by path.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub assets: BTreeMap<String, AssetRef>,
}

/// Add or replace by name, and remove by name.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(
    deny_unknown_fields,
    bound(serialize = "T: Serialize", deserialize = "T: Deserialize<'de>")
)]
pub struct Keyed<T> {
    #[serde(default)]
    pub upsert: Vec<T>,
    #[serde(default)]
    pub remove: Vec<String>,
}

impl<T> Default for Keyed<T> {
    fn default() -> Self {
        Self {
            upsert: vec![],
            remove: vec![],
        }
    }
}

/// New migrations, as SQL; their numbers follow on.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppendMigrations {
    #[serde(default)]
    pub append: Vec<String>,
}

/// A change to a manifest.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ManifestPatch {
    #[serde(default)]
    pub tools: Keyed<PageTool>,
    #[serde(default)]
    pub migrations: AppendMigrations,
}

/// Replace the item with the same name, or add it at the end; then remove the named ones.
fn keyed<T: Clone>(items: &mut Vec<T>, change: &Keyed<T>, name: impl Fn(&T) -> &str) {
    for new in &change.upsert {
        match items.iter_mut().find(|item| name(item) == name(new)) {
            Some(item) => *item = new.clone(),
            None => items.push(new.clone()),
        }
    }
    items.retain(|item| !change.remove.iter().any(|gone| gone == name(item)));
}

impl Manifest {
    /// The manifest before the first version.
    pub fn draft() -> Self {
        Self {
            manifest_version: MANIFEST_VERSION,
            name: String::new(),
            icon: None,
            description: String::new(),
            entry: entry(),
            migrations: vec![],
            tools: vec![],
            assets: BTreeMap::new(),
        }
    }

    /// This manifest with `patch` applied. `applied` are the migrations the app database has
    /// run (the latest version's), which the new version keeps and appends to, so a change made
    /// after a rollback still follows the data.
    pub fn patched(&self, patch: &ManifestPatch, applied: &[Migration]) -> Manifest {
        let mut next = self.clone();
        next.manifest_version = MANIFEST_VERSION;
        next.migrations = applied.to_vec();
        for sql in &patch.migrations.append {
            let seq = next.migrations.len() as u32 + 1;
            next.migrations.push(Migration {
                seq,
                sql: sql.clone(),
            });
        }
        keyed(&mut next.tools, &patch.tools, |t| &t.name);
        next
    }
}

/// A page tool name.
fn valid_name(name: &str) -> bool {
    name.len() <= MAX_NAME_BYTES && naming::valid_name(name)
}

/// Why `name` cannot be a page tool's. Page tools have a category of their own, so they cannot
/// collide with the app tools.
fn name_problem(name: &str) -> Option<Problem> {
    if valid_name(name) {
        return None;
    }
    let why = "is not a valid name: lower-case letters, digits and _, starting with a letter, at most 48";
    Some(Problem::new("name_invalid", format!("`{name}` {why}")).with("name", name))
}

fn check_details(manifest: &Manifest, problems: &mut Vec<Problem>) {
    let name = manifest.name.trim();
    if name.is_empty() {
        problems.push(Problem::new("name_required", "the app needs a name"));
    } else if name.chars().count() > MAX_NAME_CHARS {
        problems.push(Problem::new(
            "name_too_long",
            format!("the name is longer than {MAX_NAME_CHARS} characters"),
        ));
    }
    if manifest.icon.as_deref().is_some_and(|icon| icon.trim().len() > MAX_ICON_BYTES) {
        problems.push(Problem::new("icon_invalid", "the icon name is too long"));
    }
    if manifest.description.chars().count() > MAX_DESCRIPTION_CHARS {
        problems.push(Problem::new(
            "description_too_long",
            format!("the description is longer than {MAX_DESCRIPTION_CHARS} characters"),
        ));
    }
}

fn check_migrations(manifest: &Manifest, applied: &[Migration], problems: &mut Vec<Problem>) {
    if !manifest.migrations.starts_with(applied) {
        problems.push(Problem::new(
            "migrations_not_append_only",
            "an applied migration may not be changed or removed; add a new one instead",
        ));
    }
    if manifest.migrations.len() > MAX_MIGRATIONS {
        problems.push(Problem::new(
            "too_many_migrations",
            format!("an app holds at most {MAX_MIGRATIONS} migrations"),
        ));
    }
    for (index, migration) in manifest.migrations.iter().enumerate() {
        if migration.seq as usize != index + 1 {
            problems.push(Problem::new(
                "migration_number",
                format!("migration {} should be numbered {}", migration.seq, index + 1),
            ));
        }
        if migration.sql.trim().is_empty() {
            problems.push(Problem::new(
                "migration_empty",
                format!("migration {} is empty", migration.seq),
            ));
        }
    }
}

fn check_tools(manifest: &Manifest, problems: &mut Vec<Problem>) {
    if manifest.tools.len() > MAX_PAGE_TOOLS {
        problems.push(Problem::new(
            "too_many_tools",
            format!("an app offers at most {MAX_PAGE_TOOLS} page tools"),
        ));
    }
    let mut seen = HashSet::new();
    for tool in manifest.tools.iter().take(MAX_PAGE_TOOLS) {
        let name = tool.name.as_str();
        let mut found = vec![];
        if !seen.insert(name) {
            found.push(Problem::new(
                "duplicate_name",
                format!("two page tools are named {name}"),
            ));
        }
        found.extend(name_problem(name));
        // The client-tool rules for the rest of the declaration.
        if let Err(error) = declare::validate(&[tool.declaration("app")], &[])
            && error.rule != "name_pattern"
        {
            found.push(Problem::new(error.rule, error.message));
        }
        problems.extend(found.into_iter().map(|p| p.with("tool", name)));
    }
}

/// Every problem with `manifest` at once. `applied` are the migrations the database has run.
pub fn validate(manifest: &Manifest, applied: &[Migration]) -> Vec<Problem> {
    let mut problems = vec![];
    check_details(manifest, &mut problems);
    check_migrations(manifest, applied, &mut problems);
    check_tools(manifest, &mut problems);
    for path in manifest.assets.keys() {
        if path == PAGE_PATH {
            problems.push(Problem::new("file_path_invalid", "the page is not kept among the files").with("path", path.as_str()));
        } else if let Err(refusal) = clean_path(path) {
            problems.push(Problem::new(refusal.code(), refusal.message(path)).with("path", path.as_str()));
        }
    }
    // Files have no limit, so their map does not count toward the manifest's size.
    let size = serde_json::to_string(&Manifest {
        assets: BTreeMap::new(),
        ..manifest.clone()
    })
    .map_or(usize::MAX, |json| json.len());
    if size > MAX_MANIFEST_BYTES {
        problems.push(Problem::new(
            "manifest_too_large",
            format!("the manifest is larger than {} KiB", MAX_MANIFEST_BYTES / 1024),
        ));
    }
    problems
}

#[cfg(test)]
#[path = "manifest_tests.rs"]
mod tests;
