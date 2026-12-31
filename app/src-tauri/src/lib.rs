//! The Vizier desktop app: an embedded `VizierRuntime` plus the glue that lets a window talk
//! to it. Everything but [`shell`] is plain Rust and tested without a webview.

pub mod accounts;
pub mod agent_access;
pub mod apps;
pub mod awake;
pub mod backend;
pub mod browser;
pub mod companion;
pub mod desktop;
pub mod engine;
pub mod ipc;
pub mod local_inbox;
pub mod old_signins;
pub mod projects;
pub mod remote;
pub mod sessions;
pub mod settings;
pub mod shortcut;
#[cfg(feature = "shell")]
pub mod speech;
pub mod uploads;
pub mod web_access;

#[cfg(feature = "shell")]
pub mod shell;
