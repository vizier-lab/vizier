//! Commands in the project's folder, and what earlier ones printed.

use std::time::Duration;

use anyhow::Result;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{At, ProjectTool};
use crate::projects::{
    path::Place,
    policy::{action::Action, command},
    refuse, runs,
    store::{By, Run},
};

const DEFAULT_SECS: u64 = 120;
const MAX_SECS: u64 = 300;
/// A sentence, and not enough to push the command out of sight.
const MAX_INTENT: usize = 200;

#[derive(Deserialize, JsonSchema)]
pub struct RunCommandInput {
    /// One line for a POSIX shell, run in the project's folder.
    command: String,
    /// What it does and why, in one short plain sentence for the person: "Check that the page's
    /// scripts have no errors". They read it when they are asked to allow the command.
    #[serde(default)]
    #[schemars(required)]
    intent: Option<String>,
    /// 1 to 300 seconds. Default 120.
    #[serde(default)]
    timeout_secs: Option<u64>,
}

pub struct RunCommand;

fn shown(run: &Run) -> Value {
    json!({ "run_id": run.id, "command": run.command, "state": run.state, "exit_code": run.exit_code, "output": run.output, "truncated": run.truncated })
}

impl ProjectTool for RunCommand {
    type Input = RunCommandInput;
    const NAME: &'static str = "run_command";
    const DESCRIPTION: &'static str = "Run a command in the project's folder and wait for it. Nothing can be typed into it. Plain commands are the least likely to ask: one with variables, substitution, `sh -c`, loops or here-documents asks far more often. \
`exit_code` is null when it was stopped. Keep the `run_id` of a check that passed for project_attach_evidence. To read, search or change files, use the other project_ tools.";

    fn needs(input: &Self::Input, place: &Place) -> Result<Vec<Action>> {
        Ok(command::read(&input.command, place))
    }

    fn target(input: &Self::Input) -> Option<String> {
        Some(input.command.clone())
    }

    fn intent(input: &Self::Input) -> Option<String> {
        let words = input.intent.as_deref()?.split_whitespace().collect::<Vec<_>>().join(" ");
        (!words.is_empty()).then(|| words.chars().take(MAX_INTENT).collect())
    }

    fn run(input: Self::Input, at: &At<'_>) -> Result<Value> {
        let limit = Duration::from_secs(input.timeout_secs.unwrap_or(DEFAULT_SECS).clamp(1, MAX_SECS));
        let order = runs::Order { project_id: at.project.id.clone(), topic: at.topic.into(), by: By::Agent, command: input.command, limit: Some(limit) };
        let (started, mut ended) = runs::start(at.host, at.store, at.place, order)?;
        let mut cancelled = at.cancelled.clone();
        let run = tokio::runtime::Handle::current().block_on(async {
            tokio::select! {
                run = &mut ended => run,
                _ = cancelled.wait_for(|end| *end) => {
                    at.host.running.stop(&started.id);
                    ended.await
                }
            }
        })?;
        Ok(shown(&run))
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct ReadRunInput {
    run_id: String,
}

pub struct ReadRun;

impl ProjectTool for ReadRun {
    type Input = ReadRunInput;
    const NAME: &'static str = "read_run";
    const DESCRIPTION: &'static str = "What an earlier command printed and how it ended, yours or the person's. A message that mentions a run carries its id.";

    fn needs(_input: &Self::Input, _place: &Place) -> Result<Vec<Action>> {
        Ok(vec![])
    }

    fn run(input: Self::Input, at: &At<'_>) -> Result<Value> {
        let run = at.store.run(&at.project.id, &input.run_id)?.filter(|r| r.topic == at.topic).ok_or_else(|| refuse("not_found", "That run is not one of this conversation, or it is gone."))?;
        let mut run = [run];
        at.host.running.fill(&mut run);
        Ok(shown(&run[0]))
    }
}
