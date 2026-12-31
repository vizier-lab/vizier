//! Installed plugins, the attempts to install one, and what each node reports of them. Every
//! change of what is installed adds its record in the same transaction, which moves the revision
//! agents compare their tools with.

use std::collections::BTreeMap;

use anyhow::Result;
use serde_json::Value;

use crate::{
    schema::{
        InstallEventDraft,
        plugin::{HookPlace, InstallState, Plugin, PluginEvent, PluginHealth, PluginInstall, PluginLimits, PluginNode},
    },
    storage::VizierStorage,
    time::Timestamp,
};

/// What a person changes on an installed plugin.
#[derive(Debug, Clone, Default)]
pub struct PluginChange {
    pub enabled: Option<bool>,
    pub settings: Option<BTreeMap<String, Value>>,
    pub limits: Option<PluginLimits>,
    /// Put the version before in force.
    pub go_back: bool,
    /// Start its programs again.
    pub restart: bool,
    /// Take back what an administrator decided about which agents have it.
    pub lift_policy: bool,
}

#[async_trait::async_trait]
pub trait PluginStorage {
    /// Every installed plugin, by id. One that can't be read is an error, never left out: it
    /// could be the one that guards.
    async fn list_plugins(&self) -> Result<Vec<Plugin>>;

    async fn get_plugin(&self, id: &str) -> Result<Option<Plugin>>;

    /// Install `plugin`, or replace the installed one: its current version becomes the previous.
    async fn save_plugin(&self, plugin: &Plugin, event: &InstallEventDraft) -> Result<()>;

    /// Whether the plugin was there.
    async fn change_plugin(&self, id: &str, change: &PluginChange, event: &InstallEventDraft) -> Result<bool>;

    /// Remove it, and that agents must have it. What agents set up for it stays.
    async fn delete_plugin(&self, id: &str, event: &InstallEventDraft) -> Result<bool>;

    async fn save_install(&self, install: &PluginInstall) -> Result<()>;

    async fn get_install(&self, id: &str) -> Result<Option<PluginInstall>>;

    /// Attempts that aren't cleared away yet, newest first.
    async fn list_installs(&self) -> Result<Vec<PluginInstall>>;

    /// Write `install` only while its state is still `from`. Whether it was: a person may have
    /// cancelled it, or another node taken it.
    async fn move_install(&self, install: &PluginInstall, from: InstallState) -> Result<bool>;

    /// Take an install in `state` that no node is at work on. Whether this node has it now.
    async fn claim_install(&self, id: &str, state: InstallState, node: &str) -> Result<bool>;

    async fn delete_install(&self, id: &str) -> Result<()>;

    async fn report_plugin(&self, node: &str, plugin: &str, fingerprint: &str, health: &PluginHealth) -> Result<()>;

    /// Forget what `node` said of plugins other than `keep`.
    async fn forget_plugins(&self, node: &str, keep: &[String]) -> Result<()>;

    async fn plugin_nodes(&self) -> Result<BTreeMap<String, Vec<PluginNode>>>;

    /// Where hooks were put, by position. Those of plugins that are gone may be among them.
    async fn hook_order(&self) -> Result<Vec<HookPlace>>;

    /// Put every hook where `places` says, and forget the places before.
    async fn set_hook_order(&self, places: &[HookPlace], event: &InstallEventDraft) -> Result<()>;

    /// Its `seq` is given here, whatever it says.
    async fn add_plugin_event(&self, event: &PluginEvent) -> Result<()>;

    /// The newest `limit` events of `plugin` before the one numbered `before`, newest first.
    async fn plugin_events(&self, plugin: &str, before: Option<i64>, limit: u32) -> Result<Vec<PluginEvent>>;

    async fn forget_plugin_events(&self, before: Timestamp) -> Result<()>;
}

#[async_trait::async_trait]
impl PluginStorage for VizierStorage {
    async fn list_plugins(&self) -> Result<Vec<Plugin>> {
        self.0.list_plugins().await
    }

    async fn get_plugin(&self, id: &str) -> Result<Option<Plugin>> {
        self.0.get_plugin(id).await
    }

    async fn save_plugin(&self, plugin: &Plugin, event: &InstallEventDraft) -> Result<()> {
        self.0.save_plugin(plugin, event).await
    }

    async fn change_plugin(&self, id: &str, change: &PluginChange, event: &InstallEventDraft) -> Result<bool> {
        self.0.change_plugin(id, change, event).await
    }

    async fn delete_plugin(&self, id: &str, event: &InstallEventDraft) -> Result<bool> {
        self.0.delete_plugin(id, event).await
    }

    async fn save_install(&self, install: &PluginInstall) -> Result<()> {
        self.0.save_install(install).await
    }

    async fn get_install(&self, id: &str) -> Result<Option<PluginInstall>> {
        self.0.get_install(id).await
    }

    async fn list_installs(&self) -> Result<Vec<PluginInstall>> {
        self.0.list_installs().await
    }

    async fn move_install(&self, install: &PluginInstall, from: InstallState) -> Result<bool> {
        self.0.move_install(install, from).await
    }

    async fn claim_install(&self, id: &str, state: InstallState, node: &str) -> Result<bool> {
        self.0.claim_install(id, state, node).await
    }

    async fn delete_install(&self, id: &str) -> Result<()> {
        self.0.delete_install(id).await
    }

    async fn report_plugin(&self, node: &str, plugin: &str, fingerprint: &str, health: &PluginHealth) -> Result<()> {
        self.0.report_plugin(node, plugin, fingerprint, health).await
    }

    async fn forget_plugins(&self, node: &str, keep: &[String]) -> Result<()> {
        self.0.forget_plugins(node, keep).await
    }

    async fn plugin_nodes(&self) -> Result<BTreeMap<String, Vec<PluginNode>>> {
        self.0.plugin_nodes().await
    }

    async fn hook_order(&self) -> Result<Vec<HookPlace>> {
        self.0.hook_order().await
    }

    async fn set_hook_order(&self, places: &[HookPlace], event: &InstallEventDraft) -> Result<()> {
        self.0.set_hook_order(places, event).await
    }

    async fn add_plugin_event(&self, event: &PluginEvent) -> Result<()> {
        self.0.add_plugin_event(event).await
    }

    async fn plugin_events(&self, plugin: &str, before: Option<i64>, limit: u32) -> Result<Vec<PluginEvent>> {
        self.0.plugin_events(plugin, before, limit).await
    }

    async fn forget_plugin_events(&self, before: Timestamp) -> Result<()> {
        self.0.forget_plugin_events(before).await
    }
}
