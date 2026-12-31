//! Plugins, for people whose role lets them install some: what is installed, how it does, and
//! every change. What runs on the server is started by [`crate::plugins::host`].

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    ServiceError, Services,
    install_integrations::{UsingAgent, agents_with},
    integrations::{storage, usernames},
};
use crate::{
    access::{Caller, perm},
    auth::Principal,
    integrations::kind::KindField,
    plugins::{
        fetch::{FetchError, PluginSource},
        host, install,
        kind::{check_values, field},
        manifest::{Isolation, Manifest, NeededSource, OnFailure, Point, SetFor, Setting, SettingType, ToolFilter},
        output::OutputPart,
        requirements::ProgramCheck,
        review::{Blocker, Changes, PluginTrait, Review, ReviewScript, traits},
    },
    schema::{
        InstallAction, InstallEventDraft, PluginAnswer, PluginCommand,
        plugin::{InstallProblem, InstallState, Plugin, PluginHealth, PluginInstall, PluginLimits, PluginNode},
        policy::PolicySubject,
    },
    secrets::reference::{self, Scope},
    storage::{
        blob::BlobKey,
        connection_policy::ConnectionPolicyStorage,
        plugin::{PluginChange, PluginStorage},
    },
    time::Timestamp,
};

/// What asking models may cost a day where nobody set a limit, in US dollars.
const DAILY_COST: f64 = 1.0;
/// The same for models without a price, in calls.
const DAILY_CALLS: u32 = 200;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PluginView {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub version: String,
    pub source: PluginSource,
    pub enabled: bool,
    /// How it does, on the node where it does worst.
    pub health: PluginHealth,
    /// What it may do and adds, what matters most first.
    pub adds: Vec<PluginTrait>,
    /// The agents that have it, by name.
    pub agents: Vec<UsingAgent>,
    /// Whether agents can have it, as an addon.
    pub for_agents: bool,
    /// The installed plugins that need it.
    pub needed_by: Vec<String>,
}

/// Where a plugin steps into what agents do.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct HookView {
    pub id: String,
    pub at: Point,
    /// It only looks, and may stop what it sees.
    pub guard: bool,
    /// It holds nothing up: it runs when the work has gone on.
    pub after: bool,
    /// The step is stopped when it fails.
    pub denies_on_failure: bool,
    /// The tools it is asked about; absent for all of them.
    pub tools: Option<Vec<String>>,
    /// What agents are told about it.
    pub tells_agent: Option<String>,
}

fn hooks(manifest: &Manifest) -> Vec<HookView> {
    let view = |hook: &crate::plugins::manifest::Hook| HookView {
        id: hook.id.clone(),
        at: hook.at,
        guard: hook.guard,
        after: hook.after,
        denies_on_failure: hook.on_failure == OnFailure::Deny,
        tools: match &hook.tools {
            ToolFilter::All => None,
            ToolFilter::Only(names) => Some(names.iter().cloned().collect()),
        },
        tells_agent: hook.tells_agent.clone(),
    };
    manifest.hooks.iter().map(view).collect()
}

/// Another plugin it builds on.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct NeededView {
    pub id: String,
    /// The installed plugin's name.
    pub name: Option<String>,
    /// The versions that will do.
    pub wanted: String,
    /// The version installed.
    pub installed: Option<String>,
    /// It is installed in a version that will do, and on.
    pub met: bool,
    pub optional: bool,
    pub why: Option<String>,
    /// Where its author says it can be had.
    pub source: Option<PluginSource>,
}

fn needed_source(source: &NeededSource) -> Option<PluginSource> {
    let subfolder = source.subfolder.clone();
    match (&source.git, &source.archive) {
        (Some(url), _) => Some(PluginSource::Git { url: url.clone(), reference: None, subfolder, secret: None }),
        (None, Some(url)) => Some(PluginSource::Archive { url: url.clone(), subfolder, secret: None }),
        (None, None) => None,
    }
}

fn needs(manifest: &Manifest, plugins: &[Plugin]) -> Vec<NeededView> {
    let view = |need: &crate::plugins::manifest::NeededPlugin| {
        let has = plugins.iter().find(|plugin| plugin.id == need.id);
        NeededView {
            id: need.id.clone(),
            name: has.map(|plugin| plugin.current.manifest.name.clone()),
            wanted: need.version.to_string(),
            installed: has.map(|plugin| plugin.current.manifest.version.to_string()),
            met: has.is_some_and(|plugin| plugin.enabled && need.version.matches(&plugin.current.manifest.version)),
            optional: need.optional,
            why: need.why.clone(),
            source: need.source.as_ref().and_then(needed_source),
        }
    };
    manifest.requires.plugins.iter().map(view).collect()
}

/// A version somebody approved.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PluginVersionView {
    pub version: String,
    /// The commit of its repository.
    pub commit: Option<String>,
    pub fingerprint: String,
    pub approved_by: String,
    #[cfg_attr(feature = "utoipa", schema(value_type = String, format = DateTime))]
    pub approved_at: Timestamp,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PluginDetail {
    pub plugin: PluginView,
    /// Markdown.
    pub description: Option<String>,
    pub author: Option<String>,
    pub license: Option<String>,
    pub homepage: Option<String>,
    pub installed_by: String,
    #[cfg_attr(feature = "utoipa", schema(value_type = String, format = DateTime))]
    pub installed_at: Timestamp,
    pub current: PluginVersionView,
    /// The version going back returns to.
    pub previous: Option<PluginVersionView>,
    /// The settings for the whole install.
    pub fields: Vec<KindField>,
    /// What they are set to, secrets by their reference.
    #[cfg_attr(feature = "utoipa", schema(value_type = Object))]
    pub settings: Value,
    /// Required settings nobody has set.
    pub missing: Vec<String>,
    pub limits: PluginLimits,
    /// The program of its own each agent has, rather than one for all of them.
    pub one_for_each_agent: bool,
    pub programs: Vec<ProgramCheck>,
    pub needs: Vec<NeededView>,
    pub hooks: Vec<HookView>,
    /// How it does on each node that runs plugins.
    pub nodes: Vec<PluginNode>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PluginPatch {
    #[serde(default)]
    pub enabled: Option<bool>,
    /// The settings for the whole install, replaced as a whole.
    #[serde(default)]
    #[cfg_attr(feature = "utoipa", schema(value_type = Option<Object>))]
    pub settings: Option<BTreeMap<String, Value>>,
    #[serde(default)]
    pub limits: Option<PluginLimits>,
    /// From a `needs_confirming` answer: do it although it affects others.
    #[serde(default)]
    pub confirm: Option<String>,
}

/// What a change would do besides what was asked for.
#[derive(Debug, Clone, Serialize)]
struct Consequences {
    agents: usize,
    lifts_policy: bool,
    turns_off: Vec<String>,
    goes_on_without: Vec<String>,
}

/// What a person sees before approving an install or update.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ReviewView {
    pub id: String,
    pub name: String,
    pub version: String,
    pub summary: String,
    pub author: Option<String>,
    pub license: Option<String>,
    pub homepage: Option<String>,
    /// Markdown.
    pub description: Option<String>,
    pub adds: Vec<PluginTrait>,
    /// The hosts it says it talks to. Vizier doesn't hold it to them.
    pub network: Vec<String>,
    /// Why it asks a model, if it does.
    pub model: Option<String>,
    pub fields: Vec<KindField>,
    pub limits: PluginLimits,
    /// The command that runs it, or the address of its service.
    pub runs: Option<String>,
    pub one_for_each_agent: bool,
    pub hooks: Vec<HookView>,
    pub programs: Vec<ProgramCheck>,
    pub needs: Vec<NeededView>,
    /// The commands that build it, run once after approval.
    pub commands: Vec<Vec<String>>,
    /// How long building it may take, in seconds.
    pub build_timeout: u64,
    pub scripts: Vec<ReviewScript>,
    /// Why it can't be approved as it is.
    pub blocked_by: Vec<Blocker>,
    /// For an update: what differs from the installed version.
    pub changes: Option<Changes>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct InstallView {
    pub id: String,
    /// Known once the package was read.
    pub plugin_id: Option<String>,
    pub is_update: bool,
    pub source: PluginSource,
    pub state: InstallState,
    pub problem: Option<InstallProblem>,
    /// Exactly these files are approved.
    pub fingerprint: Option<String>,
    pub commit: Option<String>,
    pub review: Option<ReviewView>,
    pub started_by: String,
    #[cfg_attr(feature = "utoipa", schema(value_type = String, format = DateTime))]
    pub updated_at: Timestamp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct StartInstall {
    /// Where a new plugin comes from, or where an installed one comes from now on.
    #[serde(default)]
    pub source: Option<PluginSource>,
    /// The installed plugin to bring another version of.
    #[serde(default)]
    pub update: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ApproveInstall {
    /// Of the files that were reviewed.
    pub fingerprint: String,
    /// The settings for the whole install.
    #[serde(default)]
    #[cfg_attr(feature = "utoipa", schema(value_type = Object))]
    pub settings: BTreeMap<String, Value>,
    #[serde(default)]
    pub limits: Option<PluginLimits>,
}

fn require(who: &Principal, permission: &'static str) -> Result<(), ServiceError> {
    let caller = Caller::from(who);
    if caller.is_system || caller.has(permission) {
        return Ok(());
    }
    Err(ServiceError::MissingPermission {
        permission: permission.into(),
        message: format!("Your role doesn't include {permission}"),
    })
}

fn may(who: &Principal) -> Result<(), ServiceError> {
    require(who, perm::SETTINGS_PLUGINS)
}

fn conflict(code: &str, message: impl Into<String>) -> ServiceError {
    ServiceError::Conflict { message: message.into(), code: Some(code.into()), data: None }
}

fn install_settings(manifest: &Manifest) -> impl Iterator<Item = &Setting> + Clone {
    manifest.settings.iter().filter(|setting| setting.set_for == SetFor::Install)
}

fn unset(manifest: &Manifest, settings: &BTreeMap<String, Value>) -> Vec<String> {
    let is_set = |setting: &&Setting| {
        settings.get(&setting.key).or(setting.default.as_ref()).is_some_and(|v| !v.is_null() && v.as_str() != Some(""))
    };
    install_settings(manifest).filter(|s| s.required && !is_set(s)).map(|s| s.key.clone()).collect()
}

/// Check values a person sends for the whole install. A secret is given by naming a global one, so
/// that it is kept in one place; whoever names one has to be allowed to manage them.
fn check_settings(who: &Principal, manifest: &Manifest, before: &BTreeMap<String, Value>, settings: &BTreeMap<String, Value>) -> Result<(), ServiceError> {
    let values = Value::Object(settings.clone().into_iter().collect());
    check_values(install_settings(manifest), &values).map_err(ServiceError::invalid)?;
    let mut names_a_secret = false;
    for setting in install_settings(manifest) {
        let Some(value) = settings.get(&setting.key).filter(|value| !value.is_null()) else { continue };
        let texts: Vec<&str> = match value {
            Value::Object(map) => map.values().filter_map(Value::as_str).collect(),
            other => other.as_str().into_iter().collect(),
        };
        let secret = matches!(setting.field_type, SettingType::Secret | SettingType::SecretMap);
        for text in texts {
            let refers = reference::find(text);
            if reference::malformed(text) || refers.iter().any(|r| r.scope == Scope::Agent) || (!secret && !refers.is_empty()) {
                return Err(ServiceError::invalid(format!("{} can't refer to that secret", setting.label)));
            }
            if secret && refers.is_empty() && !text.is_empty() {
                return Err(ServiceError::invalid(format!(
                    "{} takes a global secret, ${{global:secret:NAME}}, not a value", setting.label
                )));
            }
            names_a_secret |= !refers.is_empty();
        }
    }
    // Another setting may decide where the secret goes.
    match names_a_secret && before != settings {
        true => require(who, perm::SETTINGS_SECRETS),
        false => Ok(()),
    }
}

/// The limits in force: a plugin that asks models always has some.
fn limits(manifest: &Manifest, given: PluginLimits) -> Result<PluginLimits, ServiceError> {
    if manifest.permissions.model.is_none() {
        return Ok(PluginLimits::default());
    }
    if given.daily_cost.is_some_and(|cost| !cost.is_finite() || cost < 0.0) {
        return Err(ServiceError::invalid("a daily cost is an amount in US dollars"));
    }
    Ok(PluginLimits {
        daily_cost: given.daily_cost.or(Some(DAILY_COST)),
        daily_calls: given.daily_calls.or(Some(DAILY_CALLS)),
    })
}

/// The state worth knowing among those of several nodes.
fn worst(plugin: &Plugin, nodes: &[PluginNode]) -> PluginHealth {
    if !plugin.enabled {
        return PluginHealth::Off;
    }
    let weight = |health: &PluginHealth| match health {
        PluginHealth::Failed { .. } => 6,
        PluginHealth::Unmet { .. } => 5,
        PluginHealth::Waiting { .. } => 4,
        PluginHealth::Restarting { .. } => 3,
        PluginHealth::Preparing => 2,
        PluginHealth::Starting => 1,
        PluginHealth::Ready | PluginHealth::Off => 0,
    };
    let current = nodes.iter().filter(|node| node.fingerprint == plugin.current.fingerprint);
    current.map(|node| &node.health).max_by_key(|health| weight(health)).cloned().unwrap_or_default()
}

/// The installed plugins that need `id`, by whether they can go on without it.
fn needing<'a>(plugins: &'a [Plugin], id: &str) -> impl Iterator<Item = (&'a Plugin, bool)> {
    plugins.iter().filter_map(move |plugin| {
        let need = plugin.current.manifest.requires.plugins.iter().find(|need| need.id == id)?;
        Some((plugin, need.optional))
    })
}

struct Known {
    plugins: Vec<Plugin>,
    nodes: BTreeMap<String, Vec<PluginNode>>,
    agents: HashMap<String, Vec<UsingAgent>>,
    /// Whether the configuration lets this server run plugins.
    allowed: bool,
}

impl Known {
    async fn read(s: &Services, who: &Principal) -> Result<Self, ServiceError> {
        let store = &s.deps().storage;
        let plugins = store.list_plugins().await.map_err(storage)?;
        let plugins: Vec<Plugin> = plugins.into_iter().map(|plugin| s.deps().plugins.as_it_runs(plugin)).collect();
        let kinds: Vec<&str> =
            plugins.iter().filter(|p| p.current.manifest.is_for_agents()).map(|p| p.id.as_str()).collect();
        Ok(Self {
            nodes: store.plugin_nodes().await.map_err(storage)?,
            agents: agents_with(s, who, &kinds).await?,
            allowed: s.deps().config.plugins.enabled,
            plugins,
        })
    }

    fn view(&self, plugin: &Plugin) -> PluginView {
        let manifest = &plugin.current.manifest;
        PluginView {
            id: plugin.id.clone(),
            name: manifest.name.clone(),
            summary: manifest.summary.clone(),
            version: manifest.version.to_string(),
            source: plugin.source.clone(),
            enabled: plugin.enabled,
            health: match plugin.enabled && !self.allowed {
                true => PluginHealth::Failed { detail: "plugins are turned off in this server's configuration".into() },
                false => worst(plugin, self.nodes.get(&plugin.id).map_or(&[], Vec::as_slice)),
            },
            adds: traits(manifest).into_iter().collect(),
            agents: self.agents.get(&plugin.id).cloned().unwrap_or_default(),
            for_agents: manifest.is_for_agents(),
            needed_by: needing(&self.plugins, &plugin.id).map(|(p, _)| p.current.manifest.name.clone()).collect(),
        }
    }

    fn find(&self, id: &str) -> Result<&Plugin, ServiceError> {
        self.plugins.iter().find(|plugin| plugin.id == id).ok_or_else(gone)
    }
}

fn gone() -> ServiceError {
    ServiceError::NotFound("plugin not found".into())
}

pub async fn list(s: &Services, who: &Principal) -> Result<Vec<PluginView>, ServiceError> {
    may(who)?;
    let known = Known::read(s, who).await?;
    let mut views: Vec<PluginView> = known.plugins.iter().map(|plugin| known.view(plugin)).collect();
    views.sort_by_cached_key(|view| view.name.to_lowercase());
    Ok(views)
}

pub async fn get(s: &Services, who: &Principal, id: &str) -> Result<PluginDetail, ServiceError> {
    may(who)?;
    let known = Known::read(s, who).await?;
    let plugin = known.find(id)?;
    let manifest = &plugin.current.manifest;
    let users = usernames(s).await;
    let name = |id: &String| users.get(id).cloned().unwrap_or_else(|| id.clone());
    let version = |version: &crate::schema::plugin::PluginVersion| PluginVersionView {
        version: version.manifest.version.to_string(),
        commit: version.commit.clone(),
        fingerprint: version.fingerprint.clone(),
        approved_by: name(&version.approved_by),
        approved_at: version.approved_at,
    };
    let description = match manifest.description_file() {
        None => manifest.description.clone(),
        Some(file) => {
            let file = s.deps().plugins.files.get(s.deps().blobs.as_ref(), &plugin.current, file).await.map_err(storage)?;
            file.map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        }
    };
    Ok(PluginDetail {
        plugin: known.view(plugin),
        description,
        author: manifest.author.clone(),
        license: manifest.license.clone(),
        homepage: manifest.homepage.clone(),
        installed_by: name(&plugin.installed_by),
        installed_at: plugin.installed_at,
        current: version(&plugin.current),
        previous: plugin.previous.as_ref().map(version),
        fields: install_settings(manifest).map(field).collect(),
        settings: Value::Object(plugin.settings.clone().into_iter().collect()),
        missing: unset(manifest, &plugin.settings),
        limits: plugin.limits,
        one_for_each_agent: manifest.run.as_ref().is_some_and(|run| run.isolation == Isolation::Agent),
        programs: crate::plugins::requirements::look(manifest),
        needs: needs(manifest, &known.plugins),
        hooks: hooks(manifest),
        nodes: known.nodes.get(id).cloned().unwrap_or_default(),
    })
}

/// Do what `consequences` say only for a person who has seen exactly them.
fn confirmed(what: &str, plugin: &Plugin, consequences: &Consequences, confirm: Option<&str>) -> Result<(), ServiceError> {
    if consequences.agents == 0 && !consequences.lifts_policy && consequences.turns_off.is_empty() {
        return Ok(());
    }
    let mut data = json!(consequences);
    let seen = format!("{what}\n{}\n{}\n{data}", plugin.id, plugin.current.fingerprint);
    let token: String = Sha256::digest(seen).iter().map(|byte| format!("{byte:02x}")).collect();
    if confirm == Some(token.as_str()) {
        return Ok(());
    }
    data["confirm"] = token.into();
    Err(ServiceError::Conflict {
        message: "this affects agents or other plugins; confirm it".into(),
        code: Some("needs_confirming".into()),
        data: Some(data),
    })
}

async fn consequences(s: &Services, known: &Known, plugin: &Plugin) -> Result<Consequences, ServiceError> {
    let policies = s.deps().storage.list_policies().await.map_err(storage)?;
    let subject = PolicySubject::addon(&plugin.id);
    let needing = |optional: bool| {
        let theirs = needing(&known.plugins, &plugin.id).filter(|(p, may_lack)| p.enabled && *may_lack == optional);
        theirs.map(|(p, _)| p.current.manifest.name.clone()).collect()
    };
    Ok(Consequences {
        agents: known.agents.get(&plugin.id).map_or(0, Vec::len),
        lifts_policy: policies.iter().any(|policy| policy.subject == subject && policy.gives_it()),
        turns_off: needing(false),
        goes_on_without: needing(true),
    })
}

/// Turn off the plugins that can't do without `id`, and those that can't do without them.
async fn turn_off_needing(s: &Services, who: &Principal, known: &Known, id: &str) -> Result<(), ServiceError> {
    let (mut off, mut look) = (BTreeSet::new(), vec![id.to_string()]);
    while let Some(id) = look.pop() {
        for (plugin, optional) in needing(&known.plugins, &id) {
            if plugin.enabled && !optional && off.insert(plugin.id.clone()) {
                look.push(plugin.id.clone());
            }
        }
    }
    for id in off {
        let change = PluginChange { enabled: Some(false), lift_policy: true, ..Default::default() };
        let event = InstallEventDraft::new(&who.user_id, InstallAction::TurnedOff);
        s.deps().storage.change_plugin(&id, &change, &event).await.map_err(storage)?;
    }
    Ok(())
}

pub async fn update(s: &Services, who: &Principal, id: &str, patch: PluginPatch) -> Result<PluginDetail, ServiceError> {
    may(who)?;
    let known = Known::read(s, who).await?;
    let plugin = known.find(id)?;
    let manifest = &plugin.current.manifest;
    let mut change = PluginChange::default();
    let mut fields = vec![];
    if let Some(settings) = patch.settings {
        check_settings(who, manifest, &plugin.settings, &settings)?;
        let keys = settings.keys().chain(plugin.settings.keys()).collect::<BTreeSet<_>>();
        fields.extend(keys.into_iter().filter(|key| settings.get(*key) != plugin.settings.get(*key)).cloned());
        change.settings = Some(settings);
    }
    if let Some(given) = patch.limits {
        change.limits = Some(limits(manifest, given)?);
        fields.push("limits".into());
    }
    let mut action = InstallAction::Edited;
    if let Some(enabled) = patch.enabled.filter(|enabled| *enabled != plugin.enabled) {
        if enabled {
            if let Some(missing) = missing_plugin(&known, manifest) {
                return Err(missing);
            }
        } else {
            confirmed("turn off", plugin, &consequences(s, &known, plugin).await?, patch.confirm.as_deref())?;
            turn_off_needing(s, who, &known, id).await?;
            change.lift_policy = true;
        }
        change.enabled = Some(enabled);
        action = if enabled { InstallAction::TurnedOn } else { InstallAction::TurnedOff };
    }
    write(s, who, id, change, InstallEventDraft { fields, ..InstallEventDraft::new(&who.user_id, action) }).await
}

/// Why a plugin can't be on: one it can't do without isn't installed, is off or is of another
/// version.
fn missing_plugin(known: &Known, manifest: &Manifest) -> Option<ServiceError> {
    let has = |need: &crate::plugins::manifest::NeededPlugin| {
        known.plugins.iter().any(|p| p.id == need.id && p.enabled && need.version.matches(&p.current.manifest.version))
    };
    let need = manifest.requires.plugins.iter().find(|need| !need.optional && !has(need))?;
    Some(ServiceError::Conflict {
        message: format!("it needs the plugin {} {} to be installed and on", need.id, need.version),
        code: Some("plugin_missing".into()),
        data: Some(json!({ "needs": need.id, "wanted": need.version.to_string() })),
    })
}

async fn write(s: &Services, who: &Principal, id: &str, change: PluginChange, event: InstallEventDraft) -> Result<PluginDetail, ServiceError> {
    if !s.deps().storage.change_plugin(id, &change, &event).await.map_err(storage)? {
        return Err(gone());
    }
    s.deps().plugins.wake();
    get(s, who, id).await
}

/// Start its programs again.
pub async fn restart(s: &Services, who: &Principal, id: &str) -> Result<PluginDetail, ServiceError> {
    may(who)?;
    let event = InstallEventDraft { fields: vec!["restart".into()], ..InstallEventDraft::new(&who.user_id, InstallAction::Edited) };
    write(s, who, id, PluginChange { restart: true, ..Default::default() }, event).await
}

/// Put the version before in force. It was built already.
pub async fn go_back(s: &Services, who: &Principal, id: &str) -> Result<PluginDetail, ServiceError> {
    may(who)?;
    let known = Known::read(s, who).await?;
    let Some(previous) = &known.find(id)?.previous else {
        return Err(conflict("no_previous", "there is no version to go back to"));
    };
    if let Some(missing) = missing_plugin(&known, &previous.manifest) {
        return Err(missing);
    }
    for (plugin, optional) in needing(&known.plugins, id) {
        let wants = plugin.current.manifest.requires.plugins.iter().find(|need| need.id == id);
        if !optional && plugin.enabled && wants.is_some_and(|need| !need.version.matches(&previous.manifest.version)) {
            return Err(version_conflict(id, plugin));
        }
    }
    let event = InstallEventDraft::new(&who.user_id, InstallAction::WentBack);
    write(s, who, id, PluginChange { go_back: true, ..Default::default() }, event).await
}

fn version_conflict(id: &str, wanted_by: &Plugin) -> ServiceError {
    ServiceError::Conflict {
        message: format!("{} needs another version of it", wanted_by.current.manifest.name),
        code: Some("version_conflict".into()),
        data: Some(json!({ "plugin": id, "wanted_by": wanted_by.id })),
    }
}

/// Remove it with its files. What agents set up for it is kept, for when it comes back.
pub async fn remove(s: &Services, who: &Principal, id: &str, confirm: Option<&str>) -> Result<(), ServiceError> {
    may(who)?;
    let known = Known::read(s, who).await?;
    let plugin = known.find(id)?;
    confirmed("remove", plugin, &consequences(s, &known, plugin).await?, confirm)?;
    turn_off_needing(s, who, &known, id).await?;
    let event = InstallEventDraft::new(&who.user_id, InstallAction::Removed);
    if !s.deps().storage.delete_plugin(id, &event).await.map_err(storage)? {
        return Err(gone());
    }
    let files = BlobKey::new(&format!("plugins/{id}")).map_err(storage)?;
    if let Err(e) = s.deps().blobs.delete_prefix(&files).await {
        tracing::warn!(plugin = %id, "the files of a removed plugin can't be deleted: {e:#}");
    }
    s.deps().plugins.wake();
    Ok(())
}

/// What it printed lately, on `node` or on the first that runs it.
pub async fn output(s: &Services, who: &Principal, id: &str, node: Option<&str>, after: u64) -> Result<OutputPart, ServiceError> {
    may(who)?;
    let nodes = s.deps().storage.plugin_nodes().await.map_err(storage)?.remove(id).unwrap_or_default();
    let Some(node) = node.map(str::to_string).or_else(|| nodes.first().map(|n| n.node.clone())) else {
        return Ok(OutputPart::default());
    };
    host::read_output(s.deps().blobs.as_ref(), id, &node, after).await.map_err(storage)
}

/// The icon a plugin brings, and its type.
pub async fn icon(s: &Services, id: &str) -> Option<(bytes::Bytes, &'static str)> {
    let plugin = s.deps().plugins.installed().iter().find(|plugin| plugin.id == id).cloned()?;
    let name = plugin.current.manifest.icon.clone()?;
    let kind = match name.rsplit('.').next()? {
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "webp" => "image/webp",
        "jpg" | "jpeg" => "image/jpeg",
        _ => return None,
    };
    let icon = s.deps().plugins.files.get(s.deps().blobs.as_ref(), &plugin.current, &name).await.ok()??;
    Some((icon, kind))
}

// ---------------------------------------------------------------------------------------------
// Installing
// ---------------------------------------------------------------------------------------------

fn review_view(review: Review, chosen: PluginLimits, plugins: &[Plugin]) -> ReviewView {
    let Review { manifest, readme, programs, commands, scripts, blocked_by, changes } = review;
    let run = manifest.run.clone().unwrap_or_default();
    ReviewView {
        adds: traits(&manifest).into_iter().collect(),
        network: manifest.permissions.network.iter().cloned().collect(),
        model: manifest.permissions.model.clone(),
        fields: install_settings(&manifest).map(field).collect(),
        limits: limits(&manifest, chosen).unwrap_or_default(),
        runs: run.command.map(|words| words.join(" ")).or(run.url),
        one_for_each_agent: run.isolation == Isolation::Agent,
        hooks: hooks(&manifest),
        needs: needs(&manifest, plugins),
        build_timeout: crate::plugins::build::timeout(&manifest).as_secs(),
        id: manifest.id,
        name: manifest.name,
        version: manifest.version.to_string(),
        summary: manifest.summary,
        author: manifest.author,
        license: manifest.license,
        homepage: manifest.homepage,
        description: readme,
        programs,
        commands,
        scripts,
        blocked_by,
        changes,
    }
}

async fn install_view(s: &Services, install: PluginInstall) -> InstallView {
    let users = usernames(s).await;
    let plugins = s.deps().storage.list_plugins().await.unwrap_or_default();
    InstallView {
        started_by: users.get(&install.started_by).cloned().unwrap_or(install.started_by),
        review: install.review.map(|review| review_view(review, install.limits, &plugins)),
        id: install.id,
        plugin_id: install.plugin_id,
        is_update: install.is_update,
        source: install.source,
        state: install.state,
        problem: install.problem,
        fingerprint: install.fingerprint,
        commit: install.commit,
        updated_at: install.updated_at,
    }
}

fn refused(e: FetchError) -> ServiceError {
    ServiceError::Unprocessable { code: e.code().into(), message: e.to_string(), data: json!({}) }
}

/// Fetch a package to look at. Nothing of it is run.
pub async fn start_install(s: &Services, who: &Principal, body: StartInstall) -> Result<InstallView, ServiceError> {
    may(who)?;
    let store = &s.deps().storage;
    let source = match (body.source, &body.update) {
        (Some(source), _) => source,
        (None, Some(id)) => store.get_plugin(id).await.map_err(storage)?.ok_or_else(gone)?.source,
        (None, None) => return Err(ServiceError::invalid("say where the plugin comes from")),
    };
    source.check().map_err(refused)?;
    if source.secret().is_some() {
        require(who, perm::SETTINGS_SECRETS)?;
    }
    if !s.deps().config.plugins.enabled {
        return Err(conflict("plugins_off", "plugins are turned off in this server's configuration"));
    }
    let install = PluginInstall {
        id: uuid::Uuid::new_v4().to_string(),
        plugin_id: body.update.clone(),
        is_update: body.update.is_some(),
        source,
        fingerprint: None,
        commit: None,
        state: InstallState::Fetching,
        problem: None,
        review: None,
        settings: BTreeMap::new(),
        limits: PluginLimits::default(),
        for_install: None,
        started_by: who.user_id.clone(),
        approved_by: None,
        node: None,
        updated_at: crate::time::now(),
    };
    store.save_install(&install).await.map_err(storage)?;
    s.deps().plugins.wake();
    Ok(install_view(s, install).await)
}

async fn stored(s: &Services, id: &str) -> Result<PluginInstall, ServiceError> {
    let install = s.deps().storage.get_install(id).await.map_err(storage)?;
    install.ok_or_else(|| ServiceError::NotFound("install not found".into()))
}

/// The attempts that aren't cleared away yet, newest first.
pub async fn list_installs(s: &Services, who: &Principal) -> Result<Vec<InstallView>, ServiceError> {
    may(who)?;
    let mut out = vec![];
    for install in s.deps().storage.list_installs().await.map_err(storage)? {
        out.push(install_view(s, install).await);
    }
    Ok(out)
}

pub async fn get_install(s: &Services, who: &Principal, id: &str) -> Result<InstallView, ServiceError> {
    may(who)?;
    Ok(install_view(s, stored(s, id).await?).await)
}

async fn moved(s: &Services, install: PluginInstall, from: InstallState) -> Result<InstallView, ServiceError> {
    if !s.deps().storage.move_install(&install, from).await.map_err(storage)? {
        return Err(conflict("changed_since_review", "it changed meanwhile; look at it again"));
    }
    s.deps().plugins.wake();
    Ok(install_view(s, install).await)
}

/// Look for what it needs once more.
pub async fn check_install(s: &Services, who: &Principal, id: &str) -> Result<InstallView, ServiceError> {
    may(who)?;
    let mut install = stored(s, id).await?;
    if install.state != InstallState::Review {
        return Ok(install_view(s, install).await);
    }
    install::blocked(&mut install, &s.deps().config.plugins);
    moved(s, install, InstallState::Review).await
}

/// Build and turn on exactly the files that were reviewed.
pub async fn approve(s: &Services, who: &Principal, id: &str, body: ApproveInstall) -> Result<InstallView, ServiceError> {
    may(who)?;
    let mut install = stored(s, id).await?;
    if install.state != InstallState::Review || install.fingerprint.as_deref() != Some(&body.fingerprint) {
        return Err(conflict("changed_since_review", "it isn't what you looked at any more; look at it again"));
    }
    let blocked = install::blocked(&mut install, &s.deps().config.plugins);
    if blocked.contains(&Blocker::BuildsNotAllowed) {
        return Err(ServiceError::Forbidden("this server's configuration doesn't allow plugins that have to be built".into()));
    }
    if !blocked.is_empty() {
        return Err(ServiceError::Conflict {
            message: "something it needs is missing".into(),
            code: Some("blocked".into()),
            data: Some(json!({ "blocked_by": blocked })),
        });
    }
    let manifest = install.review.as_ref().map(|review| review.manifest.clone()).ok_or_else(gone)?;
    check_settings(who, &manifest, &BTreeMap::new(), &body.settings)?;
    install.limits = limits(&manifest, body.limits.unwrap_or_default())?;
    install.settings = body.settings;
    install.approved_by = Some(who.user_id.clone());
    install.state = InstallState::Building;
    install.node = None;
    moved(s, install, InstallState::Review).await
}

/// Stop it. A version that is installed isn't touched.
pub async fn cancel(s: &Services, who: &Principal, id: &str) -> Result<InstallView, ServiceError> {
    may(who)?;
    let install = stored(s, id).await?;
    if install.state.is_over() {
        return Ok(install_view(s, install).await);
    }
    let from = install.state;
    moved(s, PluginInstall { state: InstallState::Cancelled, ..install }, from).await
}

/// Begin one that failed or was cancelled again: by building the files that were approved, or by
/// fetching it.
pub async fn retry(s: &Services, who: &Principal, id: &str) -> Result<InstallView, ServiceError> {
    may(who)?;
    let install = stored(s, id).await?;
    if !matches!(install.state, InstallState::Failed | InstallState::Cancelled) {
        return Err(conflict("not_failed", "it is still going on"));
    }
    let from = install.state;
    let again = match install.approved_by.is_some() && install.review.is_some() {
        true => PluginInstall { state: InstallState::Building, approved_by: Some(who.user_id.clone()), ..install },
        false => PluginInstall { state: InstallState::Fetching, review: None, fingerprint: None, ..install },
    };
    moved(s, PluginInstall { problem: None, node: None, ..again }, from).await
}

/// What its build printed after `after`.
pub async fn install_output(s: &Services, who: &Principal, id: &str, after: u64) -> Result<OutputPart, ServiceError> {
    may(who)?;
    install::read_output(s.deps().blobs.as_ref(), id, after).await.map_err(storage)
}

// ---------------------------------------------------------------------------------------------
// The command line
// ---------------------------------------------------------------------------------------------

/// Who a change made with `vizier plugin` is recorded as.
const COMMAND_LINE: &str = "the server's command line";

/// Whoever reaches the command socket or the storage runs the server, so may do anything here.
fn command_line() -> Principal {
    Principal {
        user_id: COMMAND_LINE.into(),
        username: COMMAND_LINE.into(),
        permissions: vec![],
        role: crate::storage::user::Role {
            models: None,
            role_id: String::new(),
            name: String::new(),
            permissions: vec![],
            is_system: true,
            created_at: crate::time::now(),
        },
        method: crate::auth::AuthMethod::Jwt,
    }
}

/// Do what `vizier plugin` asks. Both a running Vizier and the command line itself, when none
/// runs, answer with this.
pub async fn command(s: &Services, command: PluginCommand) -> PluginAnswer {
    let who = command_line();
    let done = async {
        let value = match command {
            PluginCommand::List => json!(list(s, &who).await?),
            PluginCommand::Start(body) => json!(start_install(s, &who, body).await?),
            PluginCommand::StartArchive { path, update } => {
                let (name, bytes) = read_archive(&path).await?;
                let stored = s.deps().file_manager.upload(&name, bytes).await.map_err(storage)?;
                let source = Some(PluginSource::Upload { file: stored.id });
                json!(start_install(s, &who, StartInstall { source, update }).await?)
            }
            PluginCommand::Install { id } => json!(get_install(s, &who, &id).await?),
            PluginCommand::Approve { id, body } => json!(approve(s, &who, &id, body).await?),
            PluginCommand::Cancel { id } => json!(cancel(s, &who, &id).await?),
            PluginCommand::BuildOutput { id, after } => json!(install_output(s, &who, &id, after).await?),
            PluginCommand::Set { id, enabled, confirm } => {
                let patch = PluginPatch { enabled: Some(enabled), confirm, ..Default::default() };
                json!(update(s, &who, &id, patch).await?.plugin)
            }
            PluginCommand::Back { id } => json!(go_back(s, &who, &id).await?.plugin),
            PluginCommand::Remove { id, confirm } => {
                remove(s, &who, &id, confirm.as_deref()).await?;
                Value::Null
            }
            PluginCommand::Logs { id, after } => {
                Known::read(s, &who).await?.find(&id)?;
                json!(output(s, &who, &id, None, after).await?)
            }
        };
        Ok::<_, ServiceError>(value)
    };
    match done.await {
        Ok(value) => PluginAnswer::Done(value),
        Err(e) => {
            let (code, data) = match &e {
                ServiceError::Conflict { code, data, .. } => (code.clone(), data.clone()),
                ServiceError::Unprocessable { code, data, .. } => (Some(code.clone()), Some(data.clone())),
                _ => (None, None),
            };
            PluginAnswer::Refused { message: e.message().to_string(), code, data }
        }
    }
}

async fn read_archive(path: &std::path::Path) -> Result<(String, Vec<u8>), ServiceError> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let bytes = tokio::fs::read(path).await;
    Ok((name, bytes.map_err(|e| ServiceError::invalid(format!("{} can't be read: {e}", path.display())))?))
}
