//! A file of the conversation becomes a file of the app.

use anyhow::Result;
use schemars::JsonSchema;
use serde::Deserialize;

use super::{
    AppTool, Ctx, Reply, problem, refusal,
    stage::{put_file, stage},
};
use crate::apps::assets::clean_path;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PromoteInput {
    /// The file's path in the app, e.g. `lib/three.module.js` or `models/ship.glb`;
    /// `index.html` takes an HTML file as the page.
    pub path: String,
    /// A session file of this conversation, by id or name (list_session_files lists them). Its
    /// bytes are copied now; the session file is unchanged.
    pub file: String,
}

pub struct Promote;

impl AppTool for Promote {
    type Input = PromoteInput;
    const NAME: &'static str = "promote";
    const DESCRIPTION: &'static str = "Stage a session file of this conversation as a file of this app, at a \
path the page loads it from: a library you saved, a file you built, an image, a sound, a model, a font or \
WebAssembly. Nothing is saved until app_save.";

    fn wants(input: &PromoteInput) -> Option<String> {
        Some(input.file.clone())
    }

    fn run(input: PromoteInput, mut ctx: Ctx<'_>) -> Result<Reply> {
        let path = match clean_path(&input.path) {
            Ok(path) => path.to_string(),
            Err(why) => {
                return Ok(refusal("invalid", vec![problem(why.code(), why.message(&input.path))]).into());
            }
        };
        let Some((_, bytes)) = ctx.fetched.take() else {
            let why = format!("this conversation has no file `{}`; list_session_files lists them", input.file);
            return Ok(refusal("invalid", vec![problem("session_file_not_found", why)]).into());
        };
        stage(&ctx, |staged| put_file(&ctx, staged, &path, &bytes))
    }
}
