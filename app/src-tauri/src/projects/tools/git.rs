//! Looking at the project's git state. Changing it is a command like any other.

use anyhow::Result;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{At, ProjectTool};
use crate::projects::{
    git::Git,
    path::Place,
    policy::action::{Access, Action},
    refuse,
};

fn no_git() -> anyhow::Error {
    refuse("no_git", "The project is not a git repository.")
}

fn reads(path: &str, place: &Place) -> Result<Vec<Action>> {
    Ok(vec![Action::path(&place.find(path), Access::Read)])
}

#[derive(Deserialize, JsonSchema)]
pub struct GitStatusInput {}

pub struct GitStatus;

impl ProjectTool for GitStatus {
    type Input = GitStatusInput;
    const NAME: &'static str = "git_status";
    const DESCRIPTION: &'static str = "The branch, the commit, and every file that differs from it with its added and removed lines.";

    fn needs(_input: &Self::Input, place: &Place) -> Result<Vec<Action>> {
        reads("", place)
    }

    fn run(_input: Self::Input, at: &At<'_>) -> Result<Value> {
        let git = Git::new(&at.place.cwd);
        let status = git.status().ok_or_else(no_git)?;
        Ok(json!({ "branch": status.branch, "commit": status.head, "changed": git.changed(&status) }))
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct GitDiffInput {
    /// One file or folder. Default: everything.
    #[serde(default)]
    path: String,
}

pub struct GitDiff;

impl ProjectTool for GitDiff {
    type Input = GitDiffInput;
    const NAME: &'static str = "git_diff";
    const DESCRIPTION: &'static str = "What differs from the last commit, new files included, as a unified diff. `left_out` names files that may hold credentials.";

    fn needs(input: &Self::Input, place: &Place) -> Result<Vec<Action>> {
        reads(&input.path, place)
    }

    fn run(input: Self::Input, at: &At<'_>) -> Result<Value> {
        let found = at.place.inside(&input.path)?;
        let (diff, left_out) = Git::new(&at.place.cwd).diff(Some(&found.rel))?;
        Ok(json!({ "diff": diff, "left_out": left_out }))
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct GitLogInput {
    /// 1 to 50. Default 10.
    #[serde(default)]
    count: Option<usize>,
    /// Only commits that changed this file or folder.
    #[serde(default)]
    path: String,
}

pub struct GitLog;

impl ProjectTool for GitLog {
    type Input = GitLogInput;
    const NAME: &'static str = "git_log";
    const DESCRIPTION: &'static str = "The latest commits: hash, author, date and subject.";

    fn needs(input: &Self::Input, place: &Place) -> Result<Vec<Action>> {
        reads(&input.path, place)
    }

    fn run(input: Self::Input, at: &At<'_>) -> Result<Value> {
        let found = at.place.inside(&input.path)?;
        let git = Git::new(&at.place.cwd);
        if git.prefix().is_none() {
            return Err(no_git());
        }
        Ok(json!({ "commits": git.log(input.count.unwrap_or(10), Some(&found.rel))? }))
    }
}
