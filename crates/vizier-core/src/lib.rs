//! vizier: a runtime for AI agents with their own tools, memory and providers.
//!
//! The crate has two tiers of public items:
//!
//! - **Stable**: [`runtime::VizierRuntime`] and its options, events and health, [`auth`],
//!   [`build`], [`config`], [`error`], [`schema`] (the request/response types a host sends and reads),
//!   [`server_role`] (which of the server's roles a process runs), [`transport::VizierTransport`],
//!   [`agents_client`] (the seam the gateway side reaches agents through) and [`access`]. These
//!   are documented and checked for breaking changes.
//! - **Adapter surface** (`#[doc(hidden)]`): the modules the HTTP adapter and the command-line
//!   binary reach into today (`dependencies`, `storage`, `agents`, …). They are public only so
//!   those crates can be built on top of this one, are **not** part of the API, and will be
//!   replaced by application services (phase 5 of vizier-lab/vizier#102).
//!
//! Everything else is private to the crate.
//!
//! # Starting an engine
//!
//! ```no_run
//! use vizier_core::prelude::*;
//!
//! # async fn run() -> vizier_core::Result<()> {
//! let config = VizierConfig::with_workspace("/path/I/choose".into());
//! let mut runtime = VizierRuntime::start(RuntimeOptions {
//!     config,
//!     ..Default::default()
//! })
//! .await?;
//!
//! match runtime.wait().await {
//!     RuntimeExit::Requested => {}
//!     RuntimeExit::SubsystemStopped { name, outcome } => {
//!         eprintln!("{name} stopped: {outcome}"); // the host decides what to do
//!     }
//! }
//! runtime.shutdown().await
//! # }
//! ```
//!
//! Requests and agent commands go through [`transport::VizierTransport`], reached with
//! [`runtime::VizierRuntime::transport`]: `send_request` for a chat turn and `send_agent_command`
//! to create, update or delete an agent. See `examples/headless.rs`.

#![allow(unused)]
#[macro_use]
extern crate tracing;

use crate::error::VizierError;

pub type Result<T> = std::result::Result<T, VizierError>;

/// The items a host needs to start an engine, create an agent and send it a message.
pub mod prelude {
    pub use crate::Result;
    pub use crate::access::Caller;
    pub use crate::agents_client::{AgentUnavailable, AgentUnavailableReason, AgentsClient};
    pub use crate::auth::{AuthMethod, Principal, Role};
    pub use crate::config::VizierConfig;
    pub use crate::error::VizierError;
    pub use crate::runtime::{
        AlwaysYes, ControlClaim, ControlClaimer, Gate, GateKey, HealthReport, RuntimeEvent, RuntimeEvents, RuntimeExit, RuntimeOptions,
        SubsystemState, VizierRuntime,
    };
    pub use crate::server_role::{ServerRole, ServerRoleSet};
    pub use crate::schema::{
        AgentCommand, AgentCommandResult, AgentConfig, VizierChannelId, VizierRequest,
        VizierRequestContent, VizierResponse, VizierResponseContent, VizierSession,
    };
    pub use crate::transport::{SessionEvent, VizierTransport};
}

// Stable tier.
pub mod access;
pub mod agents_client;
/// Saving an agent to a file and creating one from it.
pub mod agent_file;
pub mod auth;
/// What this build was compiled with, as capability names.
pub mod build;
pub mod config;
pub mod error;
pub mod recovery;
pub mod runtime;
pub mod schema;
pub mod server_role;
pub mod time;
pub mod service;
pub mod transport;

// Adapter surface: used by the HTTP adapter and the binary, unstable.
#[doc(hidden)]
pub mod agents;
#[doc(hidden)]
pub mod artifacts;
#[doc(hidden)]
pub mod catalogue;
/// Deleting old conversations and files.
pub mod cleanup;
pub mod collections;
#[doc(hidden)]
pub mod channels;
#[doc(hidden)]
pub mod consultations;
#[doc(hidden)]
pub mod custom_tools;
#[doc(hidden)]
pub mod dependencies;
#[doc(hidden)]
pub mod integrations;
/// Learning from chats once they are quiet.
pub mod learning;
#[doc(hidden)]
pub mod llm;
pub mod model_access;
pub(crate) mod download;
pub(crate) mod local_models;
#[cfg(feature = "provider-media")]
pub mod local_speech;
/// Live voice: a spoken conversation with an agent. Always compiled; the
/// switch is the per-agent `live_voice.enabled` setting, off by default.
pub mod live_voice;
/// Managing agents for the person asking (the Metavizier addon).
#[cfg(feature = "addon-metavizier")]
pub(crate) mod metavizier;
pub(crate) mod notifications;
/// Platform account linking: who a Discord or Telegram
/// sender is, proven by a one-time code.
#[doc(hidden)]
pub mod platform_links;
/// Plugins: packages from outside that add tools, hooks, channels and parts of the WebUI.
#[doc(hidden)]
pub mod plugins;
#[doc(hidden)]
pub(crate) mod provider_keys;
pub(crate) mod provider_migration;
#[doc(hidden)]
pub mod previews;
pub mod questions;
pub(crate) mod scheduler;
pub(crate) mod secrets;
/// Triggers: start an unattended run when something happens.
#[doc(hidden)]
pub mod triggers;
#[doc(hidden)]
pub mod session_files;
#[doc(hidden)]
pub mod setup;
pub mod speech;
#[doc(hidden)]
pub mod skill;
#[doc(hidden)]
pub mod storage;
#[doc(hidden)]
pub mod telemetry;
#[doc(hidden)]
pub mod ui_pages;
pub(crate) mod usage;
#[doc(hidden)]
pub mod utils;

// Private to the engine.
pub(crate) mod constant;
pub(crate) mod embedding;
pub(crate) mod encryption;
pub(crate) mod file_manager;
pub mod image_generation;
pub(crate) mod indexer;
pub(crate) mod process;
pub(crate) mod sandbox;
pub(crate) mod stt;
pub(crate) mod tts;

#[cfg(test)]
mod tests_support;
#[cfg(test)]
mod recovery_tests;
