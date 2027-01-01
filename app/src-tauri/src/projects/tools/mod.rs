//! The tools an agent works on a project with, as the window offers them on its conversations.
//! Each says what it is about to do, and the policy decides on that before it runs. A refusal is
//! a result with `status`, so a script can go on from it.

mod files;
mod git;
mod search;
mod specs;
mod terminal;

use std::{cell::RefCell, path::Path, sync::Arc};

use anyhow::{Context, Result};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::watch;

use super::{
    host::ProjectsHost,
    new_id,
    path::Place,
    policy::action::Action,
    refuse,
    store::{Project, Store},
};

pub const CATEGORY: &str = "project";
/// What the model reads about the category, once: the rules that hold for every tool in it.
pub const CATEGORY_DESCRIPTION: &str = "The person's project folder on their computer: its files, git, commands and specs. Paths are relative to the folder. A call may stop while the person is asked. \
A result with `status` was not done and says why; after `denied`, don't try it another way. Read a file before you change it.";

/// How long the engine waits for one call: long enough for a question and a command after it.
const TIMEOUT_SECS: u64 = 600;

/// Where a tool works, for one call.
pub struct At<'a> {
    pub host: &'a Arc<ProjectsHost>,
    pub store: &'a Arc<Store>,
    pub project: &'a Project,
    pub topic: &'a str,
    pub place: &'a Place,
    pub cancelled: watch::Receiver<bool>,
    /// The files it changed.
    pub changed: RefCell<Vec<String>>,
    /// Whose reads count when a file is changed.
    pub conversation: String,
}

impl<'a> At<'a> {
    pub fn new(host: &'a Arc<ProjectsHost>, store: &'a Arc<Store>, project: &'a Project, topic: &'a str, place: &'a Place, cancelled: watch::Receiver<bool>) -> Self {
        Self { host, store, project, topic, place, cancelled, changed: RefCell::default(), conversation: format!("{}/{topic}", project.id) }
    }
}

pub trait ProjectTool {
    type Input: DeserializeOwned + JsonSchema;
    const NAME: &'static str;
    const DESCRIPTION: &'static str;
    /// No longer offered once the conversation has used it.
    const ONCE: bool = false;

    /// Everything this call will do that a rule can be about.
    fn needs(input: &Self::Input, place: &Place) -> Result<Vec<Action>>;

    /// What to show the person when it asks, where one action does not say it all.
    fn target(_input: &Self::Input) -> Option<String> {
        None
    }

    /// What the agent says the call is for. Its own words, which nothing checks.
    fn intent(_input: &Self::Input) -> Option<String> {
        None
    }

    fn run(input: Self::Input, at: &At<'_>) -> Result<Value>;
}

type Needs = fn(&Value, &Place) -> Result<Vec<Action>>;
type Work = fn(Value, &At<'_>) -> Result<Value>;

pub struct Entry {
    name: &'static str,
    description: &'static str,
    once: bool,
    schema: fn() -> Value,
    pub needs: Needs,
    pub target: fn(&Value) -> Option<String>,
    pub intent: fn(&Value) -> Option<String>,
    pub run: Work,
}

fn input<T: DeserializeOwned>(args: Value) -> Result<T> {
    serde_json::from_value(args).map_err(|e| refuse("invalid", format!("The arguments can’t be read: {e}")))
}

fn of<T: ProjectTool>() -> Entry {
    Entry {
        name: T::NAME,
        description: T::DESCRIPTION,
        once: T::ONCE,
        schema: || serde_json::to_value(schemars::schema_for!(T::Input)).unwrap_or_default(),
        needs: |args, place| T::needs(&input(args.clone())?, place),
        target: |args| T::target(&input(args.clone()).ok()?),
        intent: |args| T::intent(&input(args.clone()).ok()?),
        run: |args, at| T::run(input(args)?, at),
    }
}

fn registry() -> Vec<Entry> {
    vec![
        of::<files::ReadFile>(),
        of::<search::ListFiles>(),
        of::<search::Glob>(),
        of::<search::Grep>(),
        of::<files::WriteFile>(),
        of::<files::EditFile>(),
        of::<git::GitStatus>(),
        of::<git::GitDiff>(),
        of::<git::GitLog>(),
        of::<terminal::RunCommand>(),
        of::<terminal::ReadRun>(),
        of::<specs::ReadSkill>(),
        of::<specs::AttachEvidence>(),
        of::<specs::RaiseQuestion>(),
        of::<specs::ProposeSpec>(),
    ]
}

pub fn entry(name: &str) -> Result<Entry> {
    registry().into_iter().find(|tool| tool.name == name).ok_or_else(|| refuse("invalid", format!("There is no project_{name}.")))
}

pub fn declarations(used: bool) -> Vec<Value> {
    registry()
        .into_iter()
        .filter(|tool| !(tool.once && used))
        .map(|tool| json!({ "name": tool.name, "category": CATEGORY, "description": tool.description, "input_schema": (tool.schema)(), "timeout_secs": TIMEOUT_SECS }))
        .collect()
}

/// Replaces a file whole: a failure half way leaves the old one.
pub fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    let folder = path.parent().context("a file is in a folder")?;
    std::fs::create_dir_all(folder)?;
    let new = folder.join(format!(".{}", new_id("vizier-")));
    let done = (|| {
        std::fs::write(&new, bytes)?;
        if let Ok(meta) = std::fs::metadata(path) {
            std::fs::set_permissions(&new, meta.permissions())?;
        }
        std::fs::rename(&new, path)
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    Ok(done?)
}

#[cfg(all(test, not(windows)))]
#[path = "tests.rs"]
mod tests;
