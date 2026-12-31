//! The connection to one running plugin, whatever it runs as.

use std::time::Duration;

use serde_json::{Map, Value};

use crate::schema::VizierAttachment;

pub mod local;
mod mcp;
pub mod remote;
pub mod script;

/// The key of `_meta` that Vizier's own additions are under, and the name of the extension it
/// announces.
pub const META: &str = "vizier";
/// Grows only when something is changed or removed.
pub const PROTOCOL: u32 = 1;

/// A tool as the plugin lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct PluginTool {
    pub name: String,
    pub description: String,
    pub input: Value,
    pub output: Option<Value>,
}

/// What a tool answered.
#[derive(Debug, Clone, Default)]
pub struct ToolAnswer {
    pub value: Value,
    pub images: Vec<VizierAttachment>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LinkError {
    /// There is no connection, or it ended meanwhile.
    Closed(String),
    TooLate,
    /// The plugin itself answered with an error.
    Answered { message: String, data: Option<Value> },
}

impl std::fmt::Display for LinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Closed(why) => f.write_str(why),
            Self::TooLate => f.write_str("it did not answer in time"),
            Self::Answered { message, .. } => f.write_str(message),
        }
    }
}

impl std::error::Error for LinkError {}

/// An answer to something a plugin asked for that says no.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    /// A word the plugin can act on: `not_declared`, `call_over`, …
    pub kind: &'static str,
    pub message: String,
}

impl Refusal {
    pub fn new(kind: &'static str, message: impl Into<String>) -> Self {
        Self { kind, message: message.into() }
    }
}

/// What a plugin asks of Vizier over its connection.
#[async_trait::async_trait]
pub trait Inbound: Send + Sync {
    async fn asked(&self, method: &str, params: Value) -> Result<Value, Refusal> {
        let _ = params;
        Err(Refusal::new("not_available", format!("Vizier has no `{method}`")))
    }

    async fn told(&self, method: &str, params: Value) {
        let _ = (method, params);
    }
}

/// For a connection that is only made to see whether it works.
pub struct Nothing;

impl Inbound for Nothing {}

/// One connection to a plugin. Dropping it stops the plugin's program, if it has one here.
#[async_trait::async_trait]
pub trait PluginLink: Send + Sync {
    async fn tools(&self, timeout: Duration) -> Result<Vec<PluginTool>, LinkError>;

    /// `meta` goes under [`META`]. Dropping the call tells the plugin that nobody waits any more.
    async fn call_tool(
        &self,
        name: &str,
        input: Map<String, Value>,
        meta: Value,
        timeout: Duration,
    ) -> Result<ToolAnswer, LinkError>;

    /// One of Vizier's own requests, `vizier/…`.
    async fn ask(&self, method: &str, params: Value, meta: Value, timeout: Duration) -> Result<Value, LinkError>;

    /// Resolves when the plugin says its tools changed.
    async fn tools_changed(&self);

    /// Resolves once the connection is over, with why.
    async fn closed(&self) -> String;

    /// End it: asked first, then made to.
    async fn stop(&self);
}
