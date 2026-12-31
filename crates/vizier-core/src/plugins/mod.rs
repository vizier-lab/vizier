//! Plugins: packages from outside Vizier that add tools, hooks, a channel or parts of the WebUI.
//! Nothing of a package is run before a person approved exactly its content.

pub mod asks;
pub mod build;
pub mod fetch;
pub mod files;
pub mod hooks;
pub mod host;
pub mod install;
pub mod kind;
pub mod link;
pub mod manifest;
pub mod masks;
pub mod output;
pub mod package;
pub mod requirements;
pub mod review;
mod watch;
#[cfg(test)]
mod test_plugin;
#[cfg(test)]
mod tests;
