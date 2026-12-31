//! Keeps the plugins of this node in line with storage: prepared, started, watched, started
//! again after a pause when they stop, and stopped when they are turned off or removed.

use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use arc_swap::ArcSwap;
use parking_lot::Mutex;
use serde_json::{Map, Value};
use tokio::{
    sync::{Notify, watch},
    task::JoinHandle,
    time::Instant,
};

use super::{
    build::{self, Folders},
    fetch::PluginSource,
    files::PackageFiles,
    hooks::Afterwards,
    install,
    kind::PluginKind,
    link::{Inbound, LinkError, Nothing, PluginLink, PluginTool, ToolAnswer, local::LocalLink, remote::RemoteLink},
    manifest::{Isolation, Manifest, SettingType, SettingsBy},
    output::{Output, OutputPart},
    requirements, watch as watch_files,
};
use crate::{
    agents::supervisor::{HEALTHY_RUN, restart_delay},
    dependencies::VizierDependencies,
    integrations::kind::IntegrationKind,
    schema::{
        IntegrationChanged, IntegrationFamily,
        plugin::{Plugin, PluginHealth},
    },
    secrets::reference::{self, Scope},
    time::Timestamp,
    storage::{
        agent::AgentStorage,
        blob::{BlobKey, BlobStore},
        global_secret::GlobalSecretStorage,
        install_integration::InstallIntegrationStorage,
        plugin::PluginStorage,
    },
};

/// How often storage is looked at for changes made on other nodes.
const LOOK: Duration = Duration::from_secs(1);
const START_TIME: Duration = Duration::from_secs(30);
const LIST_TIME: Duration = Duration::from_secs(15);
/// How long a call waits for a plugin that is starting.
const CALL_WAITS: Duration = Duration::from_secs(10);
/// How often a missing program is looked for again.
const UNMET_LOOK: Duration = Duration::from_secs(30);
/// Work that began with the version before keeps it this long.
const OLD_VERSION_TIME: Duration = Duration::from_secs(600);
const MAX_OUTPUT: usize = 256 << 10;

/// What the runners tell the rest of this node.
#[derive(Default)]
struct Signal {
    /// Grows when what agents can call may have changed.
    tools: AtomicU64,
    /// Wakes the host: a state changed, or there is something to do.
    wake: Notify,
}

impl Signal {
    fn tools_changed(&self) {
        self.tools.fetch_add(1, Ordering::SeqCst);
        self.wake.notify_one();
    }
}

/// The plugins of this node.
#[derive(Default)]
pub struct Plugins {
    signal: Arc<Signal>,
    running: ArcSwap<BTreeMap<String, Arc<Running>>>,
    known: ArcSwap<Vec<Arc<Plugin>>>,
    /// Whether the plugins were read since this node started.
    read: AtomicBool,
    /// Linked folders that changed at the last look, and to what.
    changing: Mutex<HashMap<String, u64>>,
    /// Of each plugin, whatever version of it runs.
    afterwards: Mutex<HashMap<String, Arc<Afterwards>>>,
    pub files: PackageFiles,
}

impl Plugins {
    /// Look at storage now rather than at the next look.
    pub fn wake(&self) {
        self.signal.wake.notify_one();
    }

    /// Grows when what agents can call through plugins may have changed on this node.
    pub fn generation(&self) -> u64 {
        self.signal.tools.load(Ordering::SeqCst)
    }

    /// Whether the plugins were read since this node started.
    pub fn is_read(&self) -> bool {
        self.read.load(Ordering::SeqCst)
    }

    pub fn get(&self, id: &str) -> Option<Arc<Running>> {
        self.running.load().get(id).cloned()
    }

    /// The hooks of `plugin` that run afterwards, over all agents of this node.
    pub(super) fn afterwards(&self, plugin: &str) -> Arc<Afterwards> {
        self.afterwards.lock().entry(plugin.to_string()).or_default().clone()
    }

    /// The installed plugins, as last read.
    pub fn installed(&self) -> Arc<Vec<Arc<Plugin>>> {
        self.known.load_full()
    }

    /// `plugin` with the manifest it runs with here: that of a linked one is the one in its folder.
    pub fn as_it_runs(&self, mut plugin: Plugin) -> Plugin {
        if let PluginSource::Link { .. } = plugin.source
            && let Some(here) = self.known.load().iter().find(|known| known.id == plugin.id)
        {
            plugin.current.manifest = here.current.manifest.clone();
        }
        plugin
    }

    /// Read the installed plugins and make their kinds known. Starts nothing.
    pub async fn read(&self, deps: &VizierDependencies) -> anyhow::Result<()> {
        let plugins: Vec<Arc<Plugin>> = deps.storage.list_plugins().await?.into_iter().map(Arc::new).collect();
        self.known.store(Arc::new(plugins));
        self.read.store(true, Ordering::SeqCst);
        self.publish_kinds(deps);
        Ok(())
    }

    fn publish_kinds(&self, deps: &VizierDependencies) {
        let (running, known) = (self.running.load(), self.known.load());
        let kinds = known.iter().filter(|plugin| plugin.current.manifest.is_for_agents()).map(|plugin| {
            Arc::new(PluginKind::new(plugin.clone(), running.get(&plugin.id).cloned())) as Arc<dyn IntegrationKind>
        });
        deps.integration_kinds.replace_changing(kinds.collect());
        self.signal.tools_changed();
    }

    /// Whether a linked folder changed and then stayed as it is from one look to the next.
    async fn links_changed(&self) -> bool {
        let linked: Vec<_> =
            self.running.load().values().filter_map(|r| Some((r.plugin.id.clone(), r.linked.clone()?))).collect();
        if linked.is_empty() {
            return false;
        }
        let stamps = tokio::task::spawn_blocking(move || {
            linked.into_iter().map(|(id, link)| (id, link.stamp, watch_files::stamp(&link.dir))).collect::<Vec<_>>()
        });
        let stamps = stamps.await.unwrap_or_default();
        let mut changing = self.changing.lock();
        let mut settled = false;
        for (id, started_with, now) in stamps {
            settled |= started_with != now && changing.get(&id) == Some(&now);
            changing.insert(id, now);
        }
        settled
    }

    /// Bring what runs here in line with what is installed.
    async fn sync(&self, deps: &VizierDependencies) -> anyhow::Result<()> {
        let mut installed = vec![];
        for mut plugin in deps.storage.list_plugins().await? {
            let linked = Linked::read(&mut plugin).await;
            let (settings, secrets) = filled(deps, &plugin).await?;
            installed.push((Arc::new(plugin), settings, secrets, linked));
        }
        let before = self.running.load_full();
        let mut after = BTreeMap::new();
        for (plugin, settings, secrets, linked) in &installed {
            if !plugin.enabled || !deps.config.plugins.enabled {
                continue;
            }
            let running = match before.get(&plugin.id) {
                Some(running)
                    if running.fingerprint == plugin.current.fingerprint
                        && running.linked.as_ref().map(|l| l.stamp) == linked.as_ref().map(|l| l.stamp) =>
                {
                    if *running.restarted.lock() != plugin.restarted_at {
                        *running.restarted.lock() = plugin.restarted_at;
                        running.restart();
                    }
                    running.clone()
                }
                _ => Running::start(plugin, linked.clone(), deps, self.signal.clone()),
            };
            secrets.iter().for_each(|secret| running.output.hide(secret));
            running.settings.store(Arc::new(settings.clone()));
            after.insert(plugin.id.clone(), running);
        }
        for (id, old) in before.iter() {
            if after.get(id).is_some_and(|new| Arc::ptr_eq(new, old)) {
                continue;
            }
            // Turned off and removed stop at once, and so does what its author replaced; an older
            // version finishes what it is at.
            let finishes = after.contains_key(id) && old.linked.is_none();
            let (old, grace) = (old.clone(), if finishes { OLD_VERSION_TIME } else { Duration::ZERO });
            tokio::spawn(async move {
                tokio::time::sleep(grace).await;
                old.stop().await;
            });
        }
        self.known.store(Arc::new(installed.into_iter().map(|(plugin, ..)| plugin).collect()));
        self.running.store(Arc::new(after));
        self.read.store(true, Ordering::SeqCst);
        self.publish_kinds(deps);
        Ok(())
    }
}

/// A folder a plugin runs in while its author works on it.
#[derive(Debug, Clone)]
struct Linked {
    dir: PathBuf,
    /// Of its files when it was read.
    stamp: u64,
    /// What is wrong with its manifest as it is now.
    broken: Option<String>,
}

impl Linked {
    /// Put the manifest that is in the folder now into `plugin`, if it is a linked one.
    async fn read(plugin: &mut Plugin) -> Option<Self> {
        let PluginSource::Link { path } = &plugin.source else { return None };
        let dir = PathBuf::from(path);
        let at = dir.clone();
        let (stamp, read) =
            tokio::task::spawn_blocking(move || (watch_files::stamp(&at), Manifest::read(&at).map_err(|e| e.to_string()))).await.ok()?;
        let broken = match read {
            Ok(manifest) if manifest.id != plugin.id => Some(format!("id: it was linked as `{}`", plugin.id)),
            Ok(manifest) => {
                plugin.current.manifest = manifest;
                None
            }
            Err(e) => Some(e),
        };
        Some(Self { dir, stamp, broken })
    }
}

/// The install-wide settings of a plugin with its secrets filled in, and those secrets.
async fn filled(deps: &VizierDependencies, plugin: &Plugin) -> anyhow::Result<(Map<String, Value>, Vec<String>)> {
    let (mut settings, mut secrets) = (Map::new(), vec![]);
    for (key, value) in &plugin.settings {
        let Some(text) = value.as_str().filter(|text| !reference::find(text).is_empty()) else {
            settings.insert(key.clone(), value.clone());
            continue;
        };
        let mut values = HashMap::new();
        for secret in reference::find(text).into_iter().filter(|secret| secret.scope == Scope::Global) {
            if let Some(value) = deps.storage.get_global_secret(&secret.name).await? {
                secrets.push(value.clone());
                values.insert(secret.name, value);
            }
        }
        // One that is gone leaves the setting out, as if nobody had set it.
        if let Ok(text) = reference::fill(text, |secret| values.get(&secret.name).cloned().ok_or(())) {
            settings.insert(key.clone(), Value::String(text));
        }
    }
    Ok((settings, secrets))
}

/// The host's own work, for as long as Vizier runs. A node that isn't `hosting` only learns which
/// plugins there are.
pub async fn run(deps: VizierDependencies, node: String, hosting: bool) -> anyhow::Result<()> {
    let plugins = deps.plugins.clone();
    let mut installs = install::Installs::new(deps.clone(), node.clone());
    let mut reports = Reports::default();
    if hosting {
        installs.recover().await;
    }
    let (mut seen, mut told) = (None, 0);
    loop {
        if hosting && plugins.links_changed().await {
            seen = None;
        }
        match deps.storage.install_revision().await {
            Ok(revision) if seen != Some(revision) => {
                let done = if hosting { plugins.sync(&deps).await } else { plugins.read(&deps).await };
                match done {
                    Ok(()) => seen = Some(revision),
                    Err(e) => tracing::warn!("the installed plugins can't be read: {e:#}"),
                }
                if hosting && seen == Some(revision) {
                    installs.sweep(&plugins.known.load()).await;
                }
            }
            Ok(_) => {}
            Err(e) => tracing::warn!("cannot tell whether plugins changed: {e:#}"),
        }
        if hosting {
            if deps.config.plugins.enabled
                && let Err(e) = installs.look().await
            {
                tracing::warn!("plugin installs can't be read: {e:#}");
            }
            reports.write(&deps, &node, &plugins.running.load()).await;
        }
        let generation = plugins.generation();
        if generation != told {
            told = generation;
            tell_agents(&deps).await;
        }
        tokio::select! {
            _ = plugins.signal.wake.notified() => {}
            _ = tokio::time::sleep(LOOK) => {}
        }
    }
}

/// Have the agents compose their tools again, rather than at their next turn.
async fn tell_agents(deps: &VizierDependencies) {
    match deps.storage.list_agents().await {
        Ok(agents) if !agents.is_empty() => deps.transport.publish_integration_change(IntegrationChanged {
            integration_id: String::new(),
            family: IntegrationFamily::Addon,
            agents: agents.into_iter().map(|(id, _)| id).collect(),
        }),
        Ok(_) => {}
        Err(e) => tracing::warn!("agents weren't told that plugins changed: {e:#}"),
    }
}

/// What this node last wrote down of its plugins, so that only changes are written.
#[derive(Default)]
struct Reports {
    health: BTreeMap<String, (String, PluginHealth)>,
    output: HashMap<String, (String, u64)>,
}

/// Where a node keeps what a plugin printed, for the other nodes to show.
fn output_key(plugin: &str, node: &str) -> anyhow::Result<BlobKey> {
    let node: String = node.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    BlobKey::new(&format!("plugins/{plugin}/output/{node}"))
}

impl Reports {
    async fn write(&mut self, deps: &VizierDependencies, node: &str, running: &BTreeMap<String, Arc<Running>>) {
        if self.health.keys().any(|id| !running.contains_key(id)) || self.health.is_empty() {
            let keep: Vec<String> = running.keys().cloned().collect();
            if let Err(e) = deps.storage.forget_plugins(node, &keep).await {
                tracing::warn!("the state of plugins can't be written: {e:#}");
                return;
            }
            self.health.retain(|id, _| running.contains_key(id));
        }
        for (id, plugin) in running {
            let state = (plugin.fingerprint.clone(), plugin.health());
            if self.health.get(id) != Some(&state) {
                match deps.storage.report_plugin(node, id, &state.0, &state.1).await {
                    Ok(()) => {
                        self.health.insert(id.clone(), state);
                    }
                    Err(e) => tracing::warn!(plugin = %id, "its state can't be written: {e:#}"),
                }
            }
            let end = (plugin.fingerprint.clone(), plugin.output.end());
            if end.1 > 0 && self.output.get(id) != Some(&end) && write_output(deps, id, node, &plugin.output).await.is_ok() {
                self.output.insert(id.clone(), end);
            }
        }
    }
}

async fn write_output(deps: &VizierDependencies, plugin: &str, node: &str, output: &Output) -> anyhow::Result<()> {
    let stored = serde_json::to_vec(&output.snapshot())?;
    deps.blobs.put(&output_key(plugin, node)?, stored.into()).await?;
    Ok(())
}

/// What `plugin` printed lately on `node`.
pub async fn read_output(blobs: &dyn BlobStore, plugin: &str, node: &str, after: u64) -> anyhow::Result<OutputPart> {
    let Some(stored) = blobs.get(&output_key(plugin, node)?).await? else { return Ok(OutputPart::default()) };
    let (start, text): (u64, String) = serde_json::from_slice(&stored)?;
    Ok(OutputPart::of(&text, start, after))
}

/// One version of a plugin at work on this node.
pub struct Running {
    pub plugin: Arc<Plugin>,
    fingerprint: String,
    linked: Option<Linked>,
    /// The install-wide settings, for use: secrets are filled in.
    settings: ArcSwap<Map<String, Value>>,
    pub output: Output,
    /// Of the package. A program of its own has its own.
    health: Mutex<PluginHealth>,
    /// Its folder, once it can be started.
    ready: watch::Sender<Option<PathBuf>>,
    shared: Mutex<Option<Arc<Runner>>>,
    /// Programs for one agent or one set of settings, for as long as an agent uses them.
    others: Mutex<HashMap<String, Weak<Runner>>>,
    signal: Arc<Signal>,
    inbound: Arc<dyn Inbound>,
    preparing: Mutex<Option<JoinHandle<()>>>,
    /// Look for missing programs now.
    again: Notify,
    /// The last time a person asked for a restart, as far as it was followed.
    restarted: Mutex<Option<Timestamp>>,
}

impl Running {
    fn start(plugin: &Arc<Plugin>, linked: Option<Linked>, deps: &VizierDependencies, signal: Arc<Signal>) -> Arc<Self> {
        let running = Arc::new(Self {
            fingerprint: plugin.current.fingerprint.clone(),
            plugin: plugin.clone(),
            linked,
            settings: ArcSwap::default(),
            output: Output::new(MAX_OUTPUT),
            health: Mutex::new(PluginHealth::Preparing),
            ready: watch::Sender::new(None),
            shared: Mutex::default(),
            others: Mutex::default(),
            signal,
            inbound: Arc::new(Nothing),
            preparing: Mutex::default(),
            again: Notify::default(),
            restarted: Mutex::new(plugin.restarted_at),
        });
        let (folders, blobs) = (Folders::new(&deps.config.workspace), deps.blobs.clone());
        let allow_builds = deps.config.plugins.allow_builds;
        let me = running.clone();
        let task = tokio::spawn(async move { me.make_ready(folders, blobs, allow_builds).await });
        *running.preparing.lock() = Some(task);
        running
    }

    /// Changes whenever what it contributes to an agent may have.
    pub fn version(&self) -> u64 {
        self.signal.tools.load(Ordering::SeqCst)
    }

    pub fn manifest(&self) -> &Manifest {
        &self.plugin.current.manifest
    }

    fn set_health(&self, health: PluginHealth) {
        *self.health.lock() = health;
        self.signal.wake.notify_one();
    }

    /// How it does here.
    pub fn health(&self) -> PluginHealth {
        let own = self.health.lock().clone();
        match (own.is_ready(), &*self.shared.lock()) {
            (true, Some(runner)) => runner.state.health(),
            _ => own,
        }
    }

    async fn make_ready(self: Arc<Self>, folders: Folders, blobs: Arc<dyn BlobStore>, allow_builds: bool) {
        let manifest = self.manifest();
        let dir = match &self.linked {
            Some(Linked { broken: Some(why), .. }) => {
                self.output.line(&format!("vizier: {why}"));
                return self.set_health(PluginHealth::Failed { detail: why.clone() });
            }
            Some(linked) => linked.dir.clone(),
            None => match build::prepare(&folders, &blobs, manifest, &self.fingerprint, allow_builds, &self.output).await {
                Ok(dir) => dir,
                Err(e) => {
                    tracing::warn!(plugin = %manifest.id, "a plugin can't be prepared: {e}");
                    return self.set_health(PluginHealth::Failed { detail: e.to_string() });
                }
            },
        };
        while let Some(programs) = unmet(manifest).await {
            self.set_health(PluginHealth::Unmet { programs });
            let _ = tokio::time::timeout(UNMET_LOOK, self.again.notified()).await;
        }
        self.ready.send_replace(Some(dir));
        if self.is_shared() {
            let runner = self.new_runner(BTreeMap::new());
            *self.shared.lock() = Some(runner);
        }
        self.set_health(PluginHealth::Ready);
        self.signal.tools_changed();
    }

    /// Its folder, once everything it needs is there.
    pub fn dir(&self) -> Option<PathBuf> {
        self.ready.borrow().clone()
    }

    fn is_shared(&self) -> bool {
        let run = self.manifest().run.as_ref();
        self.manifest().has_a_program()
            && run.is_some_and(|run| run.isolation == Isolation::Shared && run.settings == SettingsBy::Request)
    }

    /// What a plugin is given for one agent: its defaults, what is set for the install, and what
    /// is set for the agent.
    pub fn settings_for(&self, own: &Value) -> Map<String, Value> {
        let defaults = self.manifest().settings.iter().filter_map(|s| Some((s.key.clone(), s.default.clone()?)));
        let mut settings: Map<String, Value> = defaults.collect();
        let given = |value: &Value| !value.is_null();
        settings.extend(self.settings.load().iter().filter(|(_, v)| given(v)).map(|(k, v)| (k.clone(), v.clone())));
        settings.extend(own.as_object().into_iter().flatten().filter(|(_, v)| given(v)).map(|(k, v)| (k.clone(), v.clone())));
        settings
    }

    /// The program that serves `agent` with these settings, started if there is none. `None` when
    /// the plugin has no program, or isn't ready to have one.
    pub fn runner(&self, agent: &str, settings: &Map<String, Value>) -> Option<Arc<Runner>> {
        if let Some(shared) = &*self.shared.lock() {
            return Some(shared.clone());
        }
        let run = self.manifest().run.as_ref().filter(|_| self.manifest().has_a_program() && !self.is_shared())?;
        self.ready.borrow().as_ref()?;
        let by_env = run.settings == SettingsBy::Env;
        let whose = if run.isolation == Isolation::Agent { agent } else { "" };
        let key = format!("{whose}\n{}", if by_env { Value::Object(settings.clone()).to_string() } else { String::new() });
        let mut others = self.others.lock();
        others.retain(|_, runner| runner.strong_count() > 0);
        if let Some(runner) = others.get(&key).and_then(Weak::upgrade) {
            return Some(runner);
        }
        let runner = self.new_runner(if by_env { environment(settings) } else { BTreeMap::new() });
        others.insert(key, Arc::downgrade(&runner));
        Some(runner)
    }

    fn new_runner(&self, env: BTreeMap<String, String>) -> Arc<Runner> {
        let how = How {
            manifest: self.manifest().clone(),
            dir: self.ready.borrow().clone().unwrap_or_default(),
            env,
            output: self.output.clone(),
            inbound: self.inbound.clone(),
        };
        let state = Arc::new(RunnerState::default());
        let task = tokio::spawn(keep(how, state.clone(), self.signal.clone()));
        Arc::new(Runner { state, task })
    }

    async fn stop(&self) {
        if let Some(preparing) = self.preparing.lock().take() {
            preparing.abort();
        }
        let mut runners: Vec<Arc<Runner>> = self.others.lock().drain().filter_map(|(_, r)| r.upgrade()).collect();
        runners.extend(self.shared.lock().take());
        futures::future::join_all(runners.iter().map(|runner| runner.stop())).await;
        self.set_health(PluginHealth::Off);
    }

    /// Stop its programs; each is started again at once.
    fn restart(&self) {
        self.again.notify_waiters();
        let mut runners: Vec<Arc<Runner>> = self.others.lock().values().filter_map(Weak::upgrade).collect();
        runners.extend(self.shared.lock().clone());
        for runner in runners {
            runner.state.again.notify_one();
        }
    }
}

/// The programs `manifest` needs to run that aren't there, if any.
async fn unmet(manifest: &Manifest) -> Option<Vec<String>> {
    let programs = requirements::check(manifest).await;
    let missing: Vec<String> = programs.into_iter().filter(|p| p.run && p.blocks()).map(|p| p.name).collect();
    (!missing.is_empty()).then_some(missing)
}

/// Settings as the variables a program started with them gets.
fn environment(settings: &Map<String, Value>) -> BTreeMap<String, String> {
    let text = |value: &Value| value.as_str().map_or_else(|| value.to_string(), str::to_string);
    settings.iter().map(|(key, value)| (format!("VIZIER_SETTING_{}", key.to_uppercase()), text(value))).collect()
}

/// Everything it takes to connect to a plugin.
pub(super) struct How {
    pub manifest: Manifest,
    pub dir: PathBuf,
    pub env: BTreeMap<String, String>,
    pub output: Output,
    pub inbound: Arc<dyn Inbound>,
}

impl How {
    /// Connect and read the tools, or say why not.
    pub async fn connect(&self) -> Result<(Arc<dyn PluginLink>, Vec<PluginTool>), String> {
        let run = self.manifest.run.clone().unwrap_or_default();
        let time = run.start_timeout.unwrap_or(START_TIME);
        let connecting = async {
            let link: Arc<dyn PluginLink> = match (&run.command, &run.url) {
                (Some(command), _) => Arc::new(
                    LocalLink::start(command, &self.dir, &self.env, self.output.clone(), self.inbound.clone()).await?,
                ),
                (None, Some(url)) => Arc::new(RemoteLink::connect(url, self.inbound.clone()).await?),
                (None, None) => return Err("it has no program".to_string()),
            };
            Ok(link)
        };
        let link = tokio::time::timeout(time, connecting)
            .await
            .map_err(|_| format!("it did not answer within {} seconds of its start", time.as_secs()))??;
        let tools = self.tools(&link).await?;
        Ok((link, tools))
    }

    async fn tools(&self, link: &Arc<dyn PluginLink>) -> Result<Vec<PluginTool>, String> {
        match link.tools(LIST_TIME).await {
            Ok(tools) => Ok(tools),
            // A plugin that only has hooks needs no tools, and may not know the request.
            Err(LinkError::Answered { .. }) if self.manifest.tools.is_none() => Ok(vec![]),
            Err(e) => Err(format!("its tools can't be listed: {e}")),
        }
    }
}

#[derive(Default)]
struct RunnerState {
    link: watch::Sender<Option<Arc<dyn PluginLink>>>,
    /// As last listed: they stay while it is started again.
    tools: ArcSwap<Vec<PluginTool>>,
    health: Mutex<PluginHealth>,
    again: Notify,
}

impl RunnerState {
    fn health(&self) -> PluginHealth {
        self.health.lock().clone()
    }
}

/// One program of a plugin, or the connection to its service, started again when it ends.
pub struct Runner {
    state: Arc<RunnerState>,
    task: JoinHandle<()>,
}

impl Drop for Runner {
    fn drop(&mut self) {
        self.task.abort();
        self.state.link.send_replace(None);
    }
}

impl Runner {
    pub fn tools(&self) -> Arc<Vec<PluginTool>> {
        self.state.tools.load_full()
    }

    pub fn health(&self) -> PluginHealth {
        self.state.health()
    }

    /// The connection. One that is starting is waited for, a while.
    pub async fn link(&self) -> Result<Arc<dyn PluginLink>, LinkError> {
        let mut link = self.state.link.subscribe();
        let _ = tokio::time::timeout(CALL_WAITS, link.wait_for(Option::is_some)).await;
        self.open()
    }

    /// The connection as it is now.
    pub fn open(&self) -> Result<Arc<dyn PluginLink>, LinkError> {
        if let Some(open) = &*self.state.link.borrow() {
            return Ok(open.clone());
        }
        Err(LinkError::Closed(match self.state.health() {
            PluginHealth::Restarting { detail, .. } => format!("it isn't running: {detail}"),
            PluginHealth::Unmet { programs } => format!("it needs {} on the server", programs.join(", ")),
            _ => "it isn't running".into(),
        }))
    }

    pub async fn call_tool(
        &self,
        name: &str,
        input: Map<String, Value>,
        meta: Value,
        timeout: Duration,
    ) -> Result<ToolAnswer, LinkError> {
        self.link().await?.call_tool(name, input, meta, timeout).await
    }

    async fn stop(&self) {
        self.task.abort();
        *self.state.health.lock() = PluginHealth::Off;
        let link = self.state.link.send_replace(None);
        if let Some(link) = link {
            link.stop().await;
        }
    }
}

/// Keep one connection to a plugin for as long as the runner is there.
async fn keep(how: How, state: Arc<RunnerState>, signal: Arc<Signal>) {
    let set = |health| {
        *state.health.lock() = health;
        signal.wake.notify_one();
    };
    // They were there a moment ago, when the plugin was made ready.
    let (mut failures, mut looked) = (0, true);
    loop {
        if !std::mem::take(&mut looked)
            && let Some(programs) = unmet(&how.manifest).await
        {
            set(PluginHealth::Unmet { programs });
            let _ = tokio::time::timeout(UNMET_LOOK, state.again.notified()).await;
            continue;
        }
        let why = match how.connect().await {
            Ok((link, tools)) => {
                let since = Instant::now();
                if **state.tools.load() != tools {
                    state.tools.store(Arc::new(tools));
                    signal.tools_changed();
                }
                state.link.send_replace(Some(link.clone()));
                set(PluginHealth::Ready);
                let why = loop {
                    tokio::select! {
                        why = link.closed() => break Some(why),
                        _ = state.again.notified() => break None,
                        _ = link.tools_changed() => if let Ok(tools) = how.tools(&link).await {
                            state.tools.store(Arc::new(tools));
                            signal.tools_changed();
                        }
                    }
                };
                state.link.send_replace(None);
                link.stop().await;
                if since.elapsed() >= HEALTHY_RUN {
                    failures = 0;
                }
                why
            }
            Err(why) => Some(why),
        };
        let Some(why) = why else {
            failures = 0;
            set(PluginHealth::Starting);
            continue;
        };
        failures += 1;
        let wait = restart_delay(failures);
        tracing::warn!(plugin = %how.manifest.id, failures, retry_in_secs = wait.as_secs(), "a plugin stopped: {why}");
        how.output.line(&format!("vizier: {why}; starting it again in {} seconds", wait.as_secs()));
        set(PluginHealth::Restarting { failures, detail: why });
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            _ = state.again.notified() => failures = 0,
        }
    }
}

/// The secret values among `settings` of a plugin.
pub(super) fn secrets_in(manifest: &Manifest, settings: &Map<String, Value>) -> Vec<String> {
    let mut out = vec![];
    for setting in &manifest.settings {
        match (setting.field_type, settings.get(&setting.key)) {
            (SettingType::Secret, Some(Value::String(value))) => out.push(value.clone()),
            (SettingType::SecretMap, Some(Value::Object(map))) => {
                out.extend(map.values().filter_map(|value| value.as_str().map(str::to_string)));
            }
            _ => {}
        }
    }
    out
}
