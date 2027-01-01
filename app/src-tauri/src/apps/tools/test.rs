//! The tools of a test run. The window runs them, since only it can act in the app's frame;
//! they are declared here with the rest, and answer `unavailable` should one reach the desktop.


// The inputs exist for the schemas the model reads; the window reads the arguments itself.
#![allow(dead_code)]

use anyhow::Result;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

use super::{AppTool, Ctx, Reply, stage::NoInput};

macro_rules! window_tool {
    ($tool:ident, $name:literal, $input:ty, $description:literal) => {
        pub struct $tool;

        impl AppTool for $tool {
            type Input = $input;
            const NAME: &'static str = $name;
            const DESCRIPTION: &'static str = $description;

            fn run(_: $input, _: Ctx<'_>) -> Result<Reply> {
                Ok(json!({ "status": "unavailable", "reason": "the app is not on screen" }).into())
            }
        }
    };
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReadInput {}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Click,
    /// Replace what the field holds with `text`.
    Type,
    /// Choose the option whose value is `text`.
    Select,
    Key,
    Scroll,
    /// Use the app's sidebar, which is not part of the page: give `event`.
    Sidebar,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SidebarEventKind {
    Select,
    Add,
    Search,
    Context,
    Filter,
}

/// A use of the sidebar, with the ids app_test_read gave.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct SidebarEvent {
    #[serde(rename = "type")]
    pub kind: SidebarEventKind,
    /// The row, add, context or filter; none for search.
    #[serde(default)]
    pub id: Option<String>,
    /// search and context: the text or option. filter: true or false for a switch, else the option.
    #[serde(default)]
    pub value: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ActInput {
    pub action: Action,
    /// The element, from app_test_read.
    #[serde(default, rename = "ref")]
    pub element: Option<String>,
    /// type and select: the text.
    #[serde(default)]
    pub text: Option<String>,
    /// type: press Enter afterwards.
    #[serde(default)]
    pub submit: Option<bool>,
    /// key: for example Enter, Escape or ArrowDown.
    #[serde(default)]
    pub key: Option<String>,
    /// scroll: which way.
    #[serde(default)]
    pub direction: Option<Direction>,
    /// sidebar: what to do in it.
    #[serde(default)]
    pub event: Option<SidebarEvent>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum WaitFor {
    /// Until the page stops changing.
    Settle,
    Text,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct WaitInput {
    #[serde(rename = "for")]
    pub wanted: WaitFor,
    /// text: the text to appear.
    #[serde(default)]
    pub value: Option<String>,
    /// 1000 to 20000; 10000 by default.
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ScreenshotInput {
    /// Receive the picture in your next step; true by default.
    #[serde(default)]
    pub see: Option<bool>,
}

window_tool!(TestOpen, "test_open", NoInput, "Try the app: show what is staged, or else the latest version, \
in the person's open app over a copy of the data, under a Testing bar they can stop. Nothing done in the \
test is kept, and app_query still reads the real data. Close it with app_test_close.");
window_tool!(TestRead, "test_read", ReadInput, "Outline the tested page: its text and the elements you can \
act on, each with a ref; and its sidebar, if it has one.");
window_tool!(TestAct, "test_act", ActInput, "Click, type, select, press a key or scroll in the tested page, or use its sidebar. \
The events are made by script: hover, drag and drop and file pickers do not respond.");
window_tool!(TestWait, "test_wait", WaitInput, "Wait for the tested page to stop changing, or for a text to \
appear.");
window_tool!(TestScreenshot, "test_screenshot", ScreenshotInput, "Take a picture of the tested page. It is \
saved to the conversation files.");
window_tool!(TestErrors, "test_errors", NoInput, "The tested page's errors, console messages and failed \
loads, and the messages it would have sent to the chat.");
window_tool!(TestClose, "test_close", NoInput, "End the test run; the app goes back to its saved version.");
