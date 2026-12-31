//! Installing a plugin or another version of one: fetched and read, then approved by a person,
//! then built, started once to see that it answers, and turned on. Each step is a state in
//! storage, so any node can say how far it is, and what a person approved is exactly what runs.

use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use tokio::task::JoinHandle;

use super::{
    build::{self, Folders},
    fetch::{self, FetchError, PluginSource},
    host::How,
    link::Nothing,
    manifest::{Isolation, Manifest, SetFor, SettingsBy},
    output::{Output, OutputPart},
    package, requirements,
    review::{self, Blocker},
};
use crate::{
    agents::tools::ToolCategory,
    dependencies::VizierDependencies,
    schema::{
        InstallAction, InstallEventDraft,
        plugin::{InstallProblem, InstallState, Plugin, PluginInstall, PluginVersion},
    },
    storage::{
        blob::{BlobKey, BlobStore},
        global_secret::GlobalSecretStorage,
        plugin::PluginStorage,
    },
};

const MAX_OUTPUT: usize = 1 << 20;
/// How long a finished attempt can still be looked at.
const KEPT: i64 = 24;
/// How long a review waits for somebody.
const REVIEW_KEPT: i64 = 24 * 14;
/// A step no node has moved for this long belongs to a node that is gone.
const LOST: i64 = 2;

fn problem(code: &str, message: impl Into<String>) -> InstallProblem {
    InstallProblem { code: code.into(), message: message.into(), field: None }
}

impl From<FetchError> for InstallProblem {
    fn from(e: FetchError) -> Self {
        problem(e.code(), e.to_string())
    }
}

/// The attempts this node is at work on.
pub(super) struct Installs {
    deps: VizierDependencies,
    node: String,
    folders: Folders,
    tasks: HashMap<String, JoinHandle<()>>,
}

impl Drop for Installs {
    fn drop(&mut self) {
        self.tasks.values().for_each(JoinHandle::abort);
    }
}

impl Installs {
    pub(super) fn new(deps: VizierDependencies, node: String) -> Self {
        let folders = Folders::new(&deps.config.workspace);
        Self { deps, node, folders, tasks: HashMap::new() }
    }

    /// End what this node was at work on when it stopped.
    pub(super) async fn recover(&self) {
        self.folders.clear_staging().await;
        let Ok(installs) = self.deps.storage.list_installs().await else { return };
        for install in installs {
            if install.state.is_running() && install.node.as_deref() == Some(&self.node) {
                fail(&self.deps, install, problem("restarted", "Vizier was restarted meanwhile")).await;
            }
        }
    }

    /// Take what waits for a node, and stop what was cancelled.
    pub(super) async fn look(&mut self) -> anyhow::Result<()> {
        self.tasks.retain(|_, task| !task.is_finished());
        let now = crate::time::now();
        for install in self.deps.storage.list_installs().await? {
            let age = now - install.updated_at;
            if install.state.is_over()
                && let Some(task) = self.tasks.remove(&install.id)
            {
                task.abort();
            }
            match (install.state, &install.node) {
                (InstallState::Fetching | InstallState::Building, None) => {
                    if self.deps.storage.claim_install(&install.id, install.state, &self.node).await? {
                        let id = install.id.clone();
                        let install = PluginInstall { node: Some(self.node.clone()), ..install };
                        self.tasks.insert(id, tokio::spawn(work(self.deps.clone(), self.folders.clone(), install)));
                    }
                }
                (state, Some(node)) if state.is_running() && *node != self.node && age.num_hours() >= LOST => {
                    fail(&self.deps, install, problem("restarted", "the server that worked on it is gone")).await;
                }
                (state, _) if state.is_over() && age.num_hours() >= KEPT => self.forget(&install).await?,
                (InstallState::Review, _) if age.num_hours() >= REVIEW_KEPT => self.forget(&install).await?,
                _ => {}
            }
        }
        Ok(())
    }

    async fn forget(&self, install: &PluginInstall) -> anyhow::Result<()> {
        if let (Some(plugin), Some(fingerprint)) = (&install.plugin_id, &install.fingerprint) {
            drop_package(&self.deps, plugin, fingerprint).await;
        }
        self.deps.storage.delete_install(&install.id).await?;
        let _ = self.deps.blobs.delete(&output_key(&install.id)?).await;
        Ok(())
    }

    /// Delete the folders of versions that are neither installed nor on their way.
    pub(super) async fn sweep(&self, installed: &[Arc<Plugin>]) {
        let Ok(installs) = self.deps.storage.list_installs().await else { return };
        let is = |version: Option<&PluginVersion>, fingerprint: &str| version.is_some_and(|v| v.fingerprint == fingerprint);
        self.folders
            .sweep(|id, fingerprint| {
                installed.iter().any(|plugin| {
                    plugin.id == id && (is(Some(&plugin.current), fingerprint) || is(plugin.previous.as_ref(), fingerprint))
                }) || installs.iter().any(|i| !i.state.is_over() && i.fingerprint.as_deref() == Some(fingerprint))
            })
            .await;
    }
}

/// Delete a stored package, unless it is of a version that is installed.
async fn drop_package(deps: &VizierDependencies, plugin: &str, fingerprint: &str) {
    let Ok(installed) = deps.storage.get_plugin(plugin).await else { return };
    let used = |plugin: &Plugin| {
        plugin.current.fingerprint == fingerprint || plugin.previous.as_ref().is_some_and(|v| v.fingerprint == fingerprint)
    };
    if !installed.as_ref().is_some_and(used)
        && let Ok(key) = package::blob_key(plugin, fingerprint)
    {
        let _ = deps.blobs.delete(&key).await;
    }
}

fn output_key(install: &str) -> anyhow::Result<BlobKey> {
    BlobKey::new(&format!("plugin-installs/{install}/output"))
}

/// What the build of `install` printed after `after`.
pub async fn read_output(blobs: &dyn BlobStore, install: &str, after: u64) -> anyhow::Result<OutputPart> {
    let Some(stored) = blobs.get(&output_key(install)?).await? else { return Ok(OutputPart::default()) };
    let (start, text): (u64, String) = serde_json::from_slice(&stored)?;
    Ok(OutputPart::of(&text, start, after))
}

async fn write_output(deps: &VizierDependencies, install: &str, output: &Output) {
    let written = async {
        deps.blobs.put(&output_key(install)?, serde_json::to_vec(&output.snapshot())?.into()).await
    };
    if let Err(e) = written.await {
        tracing::warn!("the output of a plugin's build can't be written: {e:#}");
    }
}

async fn fail(deps: &VizierDependencies, install: PluginInstall, problem: InstallProblem) {
    let from = install.state;
    tracing::warn!(install = %install.id, plugin = install.plugin_id.as_deref().unwrap_or(""), "a plugin isn't installed: {}", problem.message);
    let failed = PluginInstall { state: InstallState::Failed, problem: Some(problem), ..install };
    if let Err(e) = deps.storage.move_install(&failed, from).await {
        tracing::warn!("a failed plugin install can't be written: {e:#}");
    }
}

/// Bring `install` to where it needs a person, or to its end.
async fn work(deps: VizierDependencies, folders: Folders, mut install: PluginInstall) {
    let staging = folders.staging(&install.id);
    let done = match install.state {
        InstallState::Fetching => fetch(&deps, &staging, &mut install).await,
        _ => build(&deps, &folders, &mut install).await,
    };
    if let Err(problem) = done {
        fail(&deps, install, problem).await;
    }
    let _ = tokio::fs::remove_dir_all(staging).await;
    deps.plugins.wake();
}

/// Write `install` in its new state. Whoever cancelled it meanwhile wins.
async fn go_to(deps: &VizierDependencies, install: &mut PluginInstall, state: InstallState) -> Result<(), InstallProblem> {
    let from = std::mem::replace(&mut install.state, state);
    match deps.storage.move_install(install, from).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(problem("cancelled", "it was cancelled")),
        Err(e) => {
            install.state = from;
            Err(problem("storage", format!("its state can't be saved: {e:#}")))
        }
    }
}

async fn fetch(deps: &VizierDependencies, staging: &std::path::Path, install: &mut PluginInstall) -> Result<(), InstallProblem> {
    let io = |e: std::io::Error| problem("fetch_failed", format!("the package can't be written here: {e}"));
    let failed = |e: anyhow::Error| problem("fetch_failed", format!("{e:#}"));
    let work = staging.join("work");
    tokio::fs::create_dir_all(&work).await.map_err(io)?;
    let secret = match install.source.secret() {
        None => None,
        Some(name) => Some(
            deps.storage
                .get_global_secret(name)
                .await
                .map_err(failed)?
                .ok_or_else(|| problem("fetch_failed", format!("there is no global secret {name}")))?,
        ),
    };
    let upload = match &install.source {
        PluginSource::Upload { file } => {
            let (_, bytes) = deps.file_manager.get(file).await.map_err(failed)?;
            let path = staging.join("upload");
            tokio::fs::write(&path, bytes).await.map_err(io)?;
            Some(path)
        }
        _ => None,
    };
    let dir = staging.join("package");
    let fetched = fetch::fetch(&install.source, secret.as_deref(), upload, &work, &dir).await?;

    let manifest = Manifest::read(&dir).map_err(|e| InstallProblem {
        code: "manifest".into(),
        message: e.to_string(),
        field: Some(e.field),
    })?;
    let installed = deps.storage.get_plugin(&manifest.id).await.map_err(failed)?;
    check_id(deps, install, &manifest, installed.is_some())?;

    let packed = staging.join("packed");
    let (from, to) = (dir.clone(), packed.clone());
    let fingerprint = tokio::task::spawn_blocking(move || {
        let fingerprint = package::fingerprint(&from)?;
        package::pack(&from, &to)?;
        Ok::<_, package::PackageError>(fingerprint)
    })
    .await
    .map_err(|e| failed(e.into()))?
    .map_err(|e| InstallProblem::from(FetchError::from(e)))?;
    if installed.as_ref().is_some_and(|plugin| plugin.current.fingerprint == fingerprint) {
        return Err(problem("up_to_date", "that is the version installed already"));
    }
    let key = package::blob_key(&manifest.id, &fingerprint).map_err(|e| problem("fetch_failed", e.to_string()))?;
    let bytes = tokio::fs::read(&packed).await.map_err(io)?;
    deps.blobs.put(&key, bytes.into()).await.map_err(failed)?;

    install.plugin_id = Some(manifest.id.clone());
    install.commit = fetched.commit;
    install.fingerprint = Some(fingerprint);
    let config = deps.config.plugins.clone();
    let before = installed.map(|plugin| plugin.current.manifest);
    let review = tokio::task::spawn_blocking(move || review::review(&dir, manifest, before.as_ref(), &config))
        .await
        .map_err(|e| failed(e.into()))?;
    install.review = Some(review);
    install.node = None;
    go_to(deps, install, InstallState::Review).await
}

/// Refuse a name something else already has.
fn check_id(deps: &VizierDependencies, install: &PluginInstall, manifest: &Manifest, installed: bool) -> Result<(), InstallProblem> {
    let id = &manifest.id;
    let kinds = &deps.integration_kinds;
    let ours = kinds.fixed(id).is_some() || kinds.missing_flag(id).is_some();
    if ours || ToolCategory::ALL.iter().any(|category| category.name() == id) {
        let message = format!("`{id}` is the name of something Vizier has itself; the plugin needs another id");
        return Err(InstallProblem { field: Some("id".into()), ..problem("id_taken", message) });
    }
    match (&install.plugin_id, installed) {
        (Some(wanted), _) if install.is_update && wanted != id => {
            Err(problem("manifest", format!("it is the plugin `{id}`, not `{wanted}`")))
        }
        (_, true) if !install.is_update => {
            Err(problem("id_taken", format!("a plugin with the id `{id}` is installed already; update that one instead")))
        }
        (_, false) if install.is_update => Err(problem("not_installed", format!("`{id}` is no longer installed"))),
        _ => Ok(()),
    }
}

async fn build(deps: &VizierDependencies, folders: &Folders, install: &mut PluginInstall) -> Result<(), InstallProblem> {
    let output = Output::new(MAX_OUTPUT);
    let id = install.id.clone();
    // Written while it runs, for whoever watches.
    let writing = async {
        let mut written = 0;
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            if output.end() != written {
                written = output.end();
                write_output(deps, &id, &output).await;
            }
        }
    };
    let done = tokio::select! {
        done = build_and_check(deps, folders, install, &output) => done,
        () = writing => unreachable!("writing never ends"),
    };
    if let Err(problem) = &done {
        output.line(&format!("vizier: {}", problem.message));
    }
    write_output(deps, &id, &output).await;
    done
}

async fn build_and_check(
    deps: &VizierDependencies,
    folders: &Folders,
    install: &mut PluginInstall,
    output: &Output,
) -> Result<(), InstallProblem> {
    let lost = || problem("storage", "what was approved is no longer stored");
    let manifest = install.review.as_ref().ok_or_else(lost)?.manifest.clone();
    let fingerprint = install.fingerprint.clone().ok_or_else(lost)?;

    let programs = requirements::check(&manifest).await;
    if let Some(program) = programs.iter().find(|program| program.blocks()) {
        let found = program.version.as_ref().map_or("it isn't there".into(), |v| format!("found {v}"));
        let message = format!("it needs {} {}: {found}", program.name, program.wanted.as_deref().unwrap_or(""));
        if let Some(review) = &mut install.review {
            review.programs = programs;
            review.judge(&deps.config.plugins);
        }
        return Err(problem("programs", message));
    }
    let dir = match &install.source {
        PluginSource::Link { path } => PathBuf::from(path),
        _ => build::prepare(folders, &deps.blobs, &manifest, &fingerprint, deps.config.plugins.allow_builds, output)
            .await
            .map_err(|e| problem("build_failed", e.to_string()))?,
    };
    go_to(deps, install, InstallState::Checking).await?;
    start_once(&manifest, dir, output).await.map_err(|why| problem("start_failed", why))?;

    let before = deps.storage.get_plugin(&manifest.id).await.map_err(|e| problem("storage", format!("{e:#}")))?;
    check_id(deps, install, &manifest, before.is_some())?;
    let approved_by = install.approved_by.clone().ok_or_else(lost)?;
    let now = crate::time::now();
    let current = PluginVersion {
        fingerprint,
        commit: install.commit.clone(),
        manifest: manifest.clone(),
        approved_by: approved_by.clone(),
        approved_at: now,
    };
    let action = if before.is_some() { InstallAction::Updated } else { InstallAction::Installed };
    let plugin = Plugin {
        id: manifest.id.clone(),
        source: install.source.clone(),
        current,
        enabled: before.as_ref().is_none_or(|plugin| plugin.enabled),
        limits: before.as_ref().map_or(install.limits, |plugin| plugin.limits),
        settings: match &before {
            // What was set stays, as far as the new version still has it.
            Some(plugin) => kept_settings(&manifest, plugin, install),
            None => install.settings.clone(),
        },
        installed_by: before.as_ref().map_or(approved_by.clone(), |plugin| plugin.installed_by.clone()),
        installed_at: before.as_ref().map_or(now, |plugin| plugin.installed_at),
        restarted_at: None,
        previous: before.as_ref().map(|plugin| plugin.current.clone()),
    };
    deps.storage
        .save_plugin(&plugin, &InstallEventDraft::new(&approved_by, action))
        .await
        .map_err(|e| problem("storage", format!("it can't be saved: {e:#}")))?;
    if let Some(gone) = before.and_then(|plugin| plugin.previous) {
        drop_package(deps, &plugin.id, &gone.fingerprint).await;
    }
    go_to(deps, install, InstallState::Ready).await
}

fn kept_settings(manifest: &Manifest, before: &Plugin, install: &PluginInstall) -> BTreeMap<String, serde_json::Value> {
    let mut settings = before.settings.clone();
    settings.extend(install.settings.clone());
    settings.retain(|key, value| {
        manifest.settings.iter().any(|s| s.key == *key && s.set_for == SetFor::Install && s.accepts(value))
    });
    settings
}

/// Start it and read its tools, then stop it again.
async fn start_once(manifest: &Manifest, dir: PathBuf, output: &Output) -> Result<(), String> {
    let run = manifest.run.clone().unwrap_or_default();
    // One that reads its settings at its start can't start before anybody set them.
    let needs_settings = run.settings == SettingsBy::Env && manifest.settings.iter().any(|setting| setting.required);
    if !manifest.has_a_program() || needs_settings {
        return Ok(());
    }
    output.line(match run.isolation {
        Isolation::Shared => "vizier: starting it",
        Isolation::Agent => "vizier: starting it once, without an agent",
    });
    let how = How { manifest: manifest.clone(), dir, env: BTreeMap::new(), output: output.clone(), inbound: Arc::new(Nothing) };
    let (link, tools) = how.connect().await?;
    link.stop().await;
    let has = |name: &String| tools.iter().any(|tool| tool.name == *name);
    if let Some(offered) = &manifest.tools
        && let Some(name) = offered.only.iter().flatten().chain(&offered.hidden).find(|name| !has(name))
    {
        return Err(format!("the manifest names a tool `{name}`, which the plugin doesn't have"));
    }
    output.line(&format!("vizier: it answered, with {} tools", tools.len()));
    Ok(())
}

/// Why `install` can't be approved as it is, looked at again now.
pub fn blocked(install: &mut PluginInstall, config: &crate::config::PluginsConfig) -> Vec<Blocker> {
    match &mut install.review {
        Some(review) => {
            review.look(config);
            review.blocked_by.clone()
        }
        None => vec![],
    }
}
