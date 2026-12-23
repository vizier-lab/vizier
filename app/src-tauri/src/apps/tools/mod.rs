//! The tools an app's driver calls, as the window offers them on the app's conversations. Every
//! refusal is a result with `status`, never an error, so a script can read it and fix what it is
//! told. They work on this computer's copy of the app, whichever account the driver is on.

mod promote;
mod read;
mod stage;
mod test;

use anyhow::Result;
use schemars::JsonSchema;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use vizier_core::custom_tools::Problem;

use super::store::{AppRecord, AppStore};

/// The category every app tool is declared in.
pub const CATEGORY: &str = "app";
/// What the model reads about the category, once: the rules that hold for every tool in it.
pub const CATEGORY_DESCRIPTION: &str = "The person's app beside this chat: its page, database, \
files and versions, kept on their computer. Changes are staged and become one version with \
app_save. Read app_guide before your first change. The client notes say what the app is now.";

/// A file of the conversation the agent is in.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Upload {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub media_type: String,
}

/// A file a result hands to the conversation.
#[derive(Debug, Clone, PartialEq)]
pub struct OutFile {
    pub name: String,
    pub bytes: Vec<u8>,
}

pub struct Ctx<'a> {
    pub store: &'a AppStore,
    pub app_id: &'a str,
    pub uploads: &'a [Upload],
    /// The bytes of the conversation file the call asked for.
    pub fetched: Option<(Upload, Vec<u8>)>,
}

impl Ctx<'_> {
    /// The app as stored now: it may have changed since the turn began.
    fn app(&self) -> Result<AppRecord> {
        self.store
            .get(self.app_id)?
            .ok_or_else(|| anyhow::anyhow!("app_unavailable: the app was removed"))
    }
}

#[derive(Debug, Default)]
pub struct Reply {
    pub value: Value,
    pub files: Vec<OutFile>,
    /// What changed, for the window to read again.
    pub changed: Option<&'static str>,
}

impl From<Value> for Reply {
    fn from(value: Value) -> Self {
        Self {
            value,
            ..Default::default()
        }
    }
}

pub trait AppTool {
    type Input: DeserializeOwned + JsonSchema;
    const NAME: &'static str;
    const DESCRIPTION: &'static str;
    /// Offered while the person has the app locked.
    const LOCKED: bool = false;

    /// The conversation file this call reads, by id or name, to be fetched before it runs.
    fn wants(_input: &Self::Input) -> Option<String> {
        None
    }

    fn run(input: Self::Input, ctx: Ctx<'_>) -> Result<Reply>;
}

struct Entry {
    name: &'static str,
    description: &'static str,
    locked: bool,
    schema: fn() -> Value,
    wants: fn(&Value) -> Option<String>,
    run: fn(Value, Ctx<'_>) -> Result<Reply>,
}

fn entry<T: AppTool>() -> Entry {
    Entry {
        name: T::NAME,
        description: T::DESCRIPTION,
        locked: T::LOCKED,
        schema: || serde_json::to_value(schemars::schema_for!(T::Input)).unwrap_or_default(),
        wants: |args| T::wants(&serde_json::from_value(args.clone()).ok()?),
        run: |args, ctx| match serde_json::from_value(args) {
            Ok(input) => T::run(input, ctx),
            Err(e) => Ok(refusal("invalid", vec![problem("arguments", e.to_string())]).into()),
        },
    }
}

fn registry() -> Vec<Entry> {
    vec![
        entry::<read::Guide>(),
        entry::<read::Read>(),
        entry::<stage::Write>(),
        entry::<stage::Patch>(),
        entry::<stage::Remove>(),
        entry::<stage::ManifestTool>(),
        entry::<stage::Migrate>(),
        entry::<stage::Details>(),
        entry::<stage::Save>(),
        entry::<stage::Discard>(),
        entry::<read::Query>(),
        entry::<read::Files>(),
        entry::<promote::Promote>(),
        entry::<read::SetBadge>(),
        entry::<test::TestOpen>(),
        entry::<test::TestRead>(),
        entry::<test::TestAct>(),
        entry::<test::TestWait>(),
        entry::<test::TestScreenshot>(),
        entry::<test::TestErrors>(),
        entry::<test::TestClose>(),
    ]
}

/// What a request of the app's conversation declares; a locked app offers only what changes
/// nothing of the app itself.
pub fn declarations(locked: bool) -> Vec<Value> {
    registry()
        .into_iter()
        .filter(|tool| !locked || tool.locked)
        .map(|tool| {
            json!({
                "name": tool.name,
                "category": CATEGORY,
                "description": tool.description,
                "input_schema": (tool.schema)(),
            })
        })
        .collect()
}

/// The conversation file a call needs before it can run.
pub fn wants(name: &str, args: &Value) -> Option<String> {
    let tool = registry().into_iter().find(|tool| tool.name == name)?;
    (tool.wants)(args)
}

pub fn call(name: &str, args: Value, ctx: Ctx<'_>) -> Result<Reply> {
    let Some(tool) = registry().into_iter().find(|tool| tool.name == name) else {
        return Ok(refusal("invalid", vec![problem("unknown_tool", format!("there is no app_{name}"))]).into());
    };
    if !tool.locked && ctx.app()?.locked {
        return Ok(json!({ "status": "locked" }).into());
    }
    (tool.run)(args, ctx)
}

fn refusal(status: &str, problems: Vec<Value>) -> Value {
    json!({ "status": status, "problems": problems })
}

fn problem(code: &str, message: impl Into<String>) -> Value {
    json!(Problem::new(code, message))
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
