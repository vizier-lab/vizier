//! The app manifest: what a version of an app
//! is besides its page. The driver changes it only through keyed operations
//! ([`ManifestPatch`]), never as one blob, so a stale driver cannot drop a migration.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::str::FromStr;

use croner::Cron;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    assets::{AssetRef, PAGE_PATH, clean_path},
    limits::*,
};
use crate::{
    agents::client::declare::{self, ClientCategoryDeclaration, ClientToolDeclaration},
    custom_tools::{Problem, naming, validate::validate_definition},
    storage::custom_tool::CustomToolDefinition,
};

/// The shape this build writes.
pub const MANIFEST_VERSION: u32 = 1;

/// The name of an app with no version yet; a first version must replace it.
/// The tools an app's conversation offers beside the app's own functions.
pub const APP_TOOLS: &[&str] = &[
    "app_read",
    "app_write",
    "app_patch",
    "app_promote",
    "app_remove",
    "app_manifest",
    "app_migrate",
    "app_details",
    "app_save",
    "app_discard",
    "app_query",
    "app_functions",
    "app_files",
    "app_schedules",
    "app_set_badge",
];

/// The app tools that change the app. Only the driver in the app's chat has them: never a
/// function, a schedule or the page.
pub const APP_CHANGE_TOOLS: &[&str] = &[
    "app_write",
    "app_patch",
    "app_promote",
    "app_remove",
    "app_manifest",
    "app_migrate",
    "app_details",
    "app_save",
    "app_discard",
];

/// The longest function, schedule or page tool name.
const MAX_NAME_BYTES: usize = 48;

/// One change to the app database's tables, run once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Migration {
    pub seq: u32,
    pub sql: String,
}

/// A saved script of the app, run with the driver's tools.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppFunction {
    pub name: String,
    pub description: String,
    /// A JSON Schema object for the arguments, which the script reads as `input`.
    #[serde(default = "empty_object_schema")]
    pub input_schema: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_schema: Option<Value>,
    /// Python, as `execute_python` runs it.
    pub script: String,
    /// The tools the script calls. Read from the script on every save.
    #[serde(default)]
    pub calls: Vec<String>,
}

fn empty_object_schema() -> Value {
    json!({ "type": "object", "properties": {} })
}

/// Work the app does on a clock: a function, or an instruction for the driver.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Schedule {
    pub name: String,
    /// A cron expression in local time.
    pub cron: String,
    /// The function to call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// What to ask the driver, in the schedule's own conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<String>,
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

/// The category a page's tools are declared under, whoever declares them.
pub const PAGE_TOOL_CATEGORY: &str = "app";

/// `tools` as the client tools of a request, with their one category: what a message typed in the
/// app's chat and one its page sends both carry. Nothing at all for no tools.
pub fn page_tool_declarations<'a>(
    tools: impl IntoIterator<Item = &'a PageTool>,
) -> (Vec<ClientToolDeclaration>, Vec<ClientCategoryDeclaration>) {
    let tools: Vec<ClientToolDeclaration> = tools
        .into_iter()
        .map(|tool| tool.declaration(PAGE_TOOL_CATEGORY))
        .collect();
    let categories = (!tools.is_empty()).then(|| ClientCategoryDeclaration {
        name: PAGE_TOOL_CATEGORY.into(),
        description: Some("Act on the app the person has open".into()),
    });
    (tools, categories.into_iter().collect())
}

/// A connected server and the tools of it the app needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct McpNeed {
    pub server: String,
    #[serde(default)]
    pub tools: Vec<String>,
}

/// Features the driver's model must have.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelNeed {
    #[serde(default)]
    pub vision: bool,
}

/// What a driver needs that cannot be read from the functions' calls.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Requires {
    /// Secrets by name, never by value.
    #[serde(default)]
    pub secrets: Vec<String>,
    #[serde(default)]
    pub mcp: Vec<McpNeed>,
    #[serde(default)]
    pub addons: Vec<String>,
    #[serde(default)]
    pub model: ModelNeed,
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
    pub functions: Vec<AppFunction>,
    /// The functions the page may ask to run.
    #[serde(default)]
    pub page_callable: Vec<String>,
    #[serde(default)]
    pub schedules: Vec<Schedule>,
    #[serde(default)]
    pub tools: Vec<PageTool>,
    #[serde(default)]
    pub requires: Requires,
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

/// Add and remove names of a list.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Names {
    #[serde(default)]
    pub add: Vec<String>,
    #[serde(default)]
    pub remove: Vec<String>,
}

/// Replace the declared requirements.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetRequires {
    pub set: Requires,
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
    pub functions: Keyed<AppFunction>,
    #[serde(default)]
    pub page_callable: Names,
    #[serde(default)]
    pub schedules: Keyed<Schedule>,
    #[serde(default)]
    pub tools: Keyed<PageTool>,
    #[serde(default)]
    pub requires: Option<SetRequires>,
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
            functions: vec![],
            page_callable: vec![],
            schedules: vec![],
            tools: vec![],
            requires: Requires::default(),
            assets: BTreeMap::new(),
        }
    }

    pub fn function(&self, name: &str) -> Option<&AppFunction> {
        self.functions.iter().find(|function| function.name == name)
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
        keyed(&mut next.functions, &patch.functions, |f| &f.name);
        // A removed function is no longer page-callable; a schedule that still runs it is
        // reported instead, so the driver decides what replaces it.
        next.page_callable
            .retain(|name| !patch.functions.remove.contains(name));
        for name in &patch.page_callable.add {
            if !next.page_callable.contains(name) {
                next.page_callable.push(name.clone());
            }
        }
        next.page_callable
            .retain(|name| !patch.page_callable.remove.contains(name));
        keyed(&mut next.schedules, &patch.schedules, |s| &s.name);
        keyed(&mut next.tools, &patch.tools, |t| &t.name);
        if let Some(requires) = &patch.requires {
            next.requires = requires.set.clone();
        }
        next
    }
}

/// What a manifest is checked against.
pub struct Checks<'a> {
    /// Every tool name the driver can call besides the app's own, or `None` when they cannot
    /// be read here.
    pub known: Option<&'a HashSet<String>>,
    /// The migrations already applied.
    pub applied: &'a [Migration],
}

/// A function, schedule or page tool name.
fn valid_name(name: &str) -> bool {
    name.len() <= MAX_NAME_BYTES && naming::valid_name(name)
}

/// Why `name` cannot be a function's or a page tool's.
fn name_problem(name: &str, known: Option<&HashSet<String>>) -> Option<Problem> {
    let why = if !valid_name(name) {
        "is not a valid name: lower-case letters, digits and _, starting with a letter, at most 48"
            .to_string()
    } else if APP_TOOLS.contains(&name) {
        "is the name of an app tool".to_string()
    } else if let Some(why) = naming::reserved(name) {
        format!("is {why}")
    } else if known.is_some_and(|known| known.contains(name)) {
        "is already the name of one of your tools".to_string()
    } else {
        return None;
    };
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

fn check_functions(manifest: &mut Manifest, known: Option<&HashSet<String>>, problems: &mut Vec<Problem>) {
    if manifest.functions.len() > MAX_FUNCTIONS {
        problems.push(Problem::new(
            "too_many_functions",
            format!("an app holds at most {MAX_FUNCTIONS} functions"),
        ));
    }
    let own: Vec<String> = manifest.functions.iter().map(|f| f.name.clone()).collect();
    let mut seen = HashSet::new();
    for function in &mut manifest.functions {
        let name = function.name.clone();
        let mut found = vec![];
        if !seen.insert(name.clone()) {
            found.push(Problem::new("duplicate_name", format!("two functions are named {name}")));
        }
        found.extend(name_problem(&name, known));
        if function.script.len() > MAX_SCRIPT_BYTES {
            found.push(Problem::new(
                "script_too_large",
                format!("the script is larger than {} KiB", MAX_SCRIPT_BYTES / 1024),
            ));
        }
        if function.output_schema.as_ref().is_some_and(|s| !s.is_object()) {
            found.push(Problem::new("schema_not_object", "output_schema must be a JSON Schema object"));
        }
        // What the script may call: the driver's tools, the app's other functions and the app
        // tools, except those that change the app itself.
        let callable: Option<HashSet<String>> = known.map(|known| {
            known
                .iter()
                .cloned()
                .chain(own.iter().filter(|other| **other != name).cloned())
                .chain(
                    APP_TOOLS
                        .iter()
                        .filter(|t| !APP_CHANGE_TOOLS.contains(t))
                        .map(|t| t.to_string()),
                )
                .collect()
        });
        let mut definition = CustomToolDefinition {
            name: name.clone(),
            category: "app".into(),
            description: function.description.clone(),
            input_schema: function.input_schema.clone(),
            output_description: None,
            script: function.script.clone(),
            calls: vec![],
            sample_input: None,
        };
        let checked = validate_definition(&mut definition, callable.as_ref(), &[], None);
        // Names and cycles are judged here, across the whole app.
        found.extend(checked.problems.into_iter().filter(|p| {
            !["name_invalid", "name_taken", "category_invalid", "cycle"].contains(&p.code.as_str())
        }));
        if let Some(call) = definition.calls.iter().find(|call| APP_CHANGE_TOOLS.contains(&call.as_str())) {
            found.push(Problem::new(
                "app_change_in_function",
                format!("a function may not change the app: {call} is only for you, in the chat"),
            ));
        }
        function.calls = definition.calls;
        problems.extend(found.into_iter().map(|p| p.with("function", name.as_str())));
    }
    if let Some(path) = cycle(&manifest.functions) {
        problems.push(
            Problem::new("cycle", format!("functions call each other in a circle: {}", path.join(" → ")))
                .with("path", path),
        );
    }
}

/// The first circle of functions calling each other, as names (`a → b → a`).
fn cycle(functions: &[AppFunction]) -> Option<Vec<String>> {
    fn walk<'a>(
        graph: &BTreeMap<&'a str, &'a [String]>,
        at: &'a str,
        path: &mut Vec<&'a str>,
        done: &mut BTreeSet<&'a str>,
    ) -> Option<Vec<String>> {
        if let Some(start) = path.iter().position(|name| *name == at) {
            let mut circle: Vec<String> = path[start..].iter().map(|s| s.to_string()).collect();
            circle.push(at.to_string());
            return Some(circle);
        }
        if done.contains(at) {
            return None;
        }
        path.push(at);
        for next in graph.get(at).copied().unwrap_or_default() {
            if graph.contains_key(next.as_str())
                && let Some(found) = walk(graph, next, path, done)
            {
                return Some(found);
            }
        }
        path.pop();
        done.insert(at);
        None
    }
    let graph: BTreeMap<&str, &[String]> = functions
        .iter()
        .map(|f| (f.name.as_str(), f.calls.as_slice()))
        .collect();
    let mut done = BTreeSet::new();
    graph
        .keys()
        .find_map(|name| walk(&graph, name, &mut vec![], &mut done))
}

fn check_schedules(manifest: &Manifest, problems: &mut Vec<Problem>) {
    if manifest.schedules.len() > MAX_SCHEDULES {
        problems.push(Problem::new(
            "too_many_schedules",
            format!("an app holds at most {MAX_SCHEDULES} schedules"),
        ));
    }
    let mut seen = HashSet::new();
    for schedule in &manifest.schedules {
        let name = schedule.name.as_str();
        let mut found = vec![];
        if !valid_name(name) {
            found.push(Problem::new(
                "name_invalid",
                format!("`{name}` is not a valid schedule name: lower-case letters, digits and _, starting with a letter, at most 48"),
            ));
        }
        if !seen.insert(name) {
            found.push(Problem::new("duplicate_name", format!("two schedules are named {name}")));
        }
        if let Err(e) = Cron::from_str(&schedule.cron) {
            found.push(Problem::new("cron_invalid", format!("`{}` is not a cron expression: {e}", schedule.cron)));
        }
        match (&schedule.run, &schedule.ask) {
            (Some(function), None) => {
                if manifest.function(function).is_none() {
                    found.push(Problem::new(
                        "unknown_function",
                        format!("the schedule runs {function}, which is not a function of the app"),
                    ));
                }
            }
            (None, Some(ask)) => {
                if ask.trim().is_empty() || ask.chars().count() > MAX_ASK_CHARS {
                    found.push(Problem::new(
                        "ask_invalid",
                        format!("`ask` holds 1 to {MAX_ASK_CHARS} characters"),
                    ));
                }
            }
            _ => found.push(Problem::new(
                "schedule_action",
                "a schedule has exactly one of `run` (a function) or `ask` (an instruction)",
            )),
        }
        problems.extend(found.into_iter().map(|p| p.with("schedule", name)));
    }
}

fn check_tools(manifest: &Manifest, known: Option<&HashSet<String>>, problems: &mut Vec<Problem>) {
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
        if !seen.insert(name) || manifest.function(name).is_some() {
            found.push(Problem::new(
                "duplicate_name",
                format!("{name} is used by two functions or page tools"),
            ));
        }
        found.extend(name_problem(name, known));
        // The client-tool rules for the rest of the declaration.
        if let Err(error) = declare::validate(&[tool.declaration("app")], &[])
            && error.rule != "name_pattern"
        {
            found.push(Problem::new(error.rule, error.message));
        }
        problems.extend(found.into_iter().map(|p| p.with("tool", name)));
    }
}

/// Every problem with `manifest` at once. Fills each function's `calls` from its script.
pub fn validate(manifest: &mut Manifest, checks: &Checks<'_>) -> Vec<Problem> {
    let mut problems = vec![];
    check_details(manifest, &mut problems);
    check_migrations(manifest, checks.applied, &mut problems);
    check_functions(manifest, checks.known, &mut problems);
    let mut callable = HashSet::new();
    for name in &manifest.page_callable {
        if manifest.function(name).is_none() {
            problems.push(Problem::new(
                "unknown_function",
                format!("page_callable names {name}, which is not a function of the app"),
            ));
        }
        if !callable.insert(name) {
            problems.push(Problem::new("duplicate_name", format!("page_callable names {name} twice")));
        }
    }
    check_schedules(manifest, &mut problems);
    check_tools(manifest, checks.known, &mut problems);
    for secret in &manifest.requires.secrets {
        if secret.trim().is_empty() {
            problems.push(Problem::new("requires_invalid", "a required secret needs a name"));
        }
    }
    if manifest.requires.mcp.iter().any(|m| m.server.trim().is_empty()) {
        problems.push(Problem::new("requires_invalid", "a required server needs a name"));
    }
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
