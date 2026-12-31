//! What an import would do with a file: its facts, the new agent's settings, each requirement
//! with whether this install meets it, and what the importer's role leaves out. Nothing is
//! written.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;

use crate::access::{AgentAction, allows};
use crate::auth::Principal;
use crate::dependencies::VizierDependencies;
use crate::integrations::policy::{self, AgentPolicies};
use crate::schema::{
    AgentConfig, MCP_KIND,
    policy::{Availability, PolicySubject},
};
use crate::storage::{agent::AgentStorage, install_integration::InstallIntegrationStorage};
use crate::storage::collection::CollectionStorage;

use super::archive::AgentFile;
use super::vizierfile::{CollectionRequirement, IntegrationRequirement, Vizierfile};
use crate::schema::AgentActivity;
use super::{ImportPlan, LeftOut, PlanNote, PlannedCollection, PlannedCollectionState, PlannedIntegration, PlannedSecret, RequirementState};

pub async fn plan(deps: &VizierDependencies, who: &Principal, file: &AgentFile) -> Result<ImportPlan> {
    let original = &file.vizierfile;
    let (planned_collections, resolved) = plan_collections(deps, who, original).await?;
    let mut mapped = original.clone();
    super::collections::rewrite_to_real(&mut mapped, &resolved)?;
    let vf = &mapped;
    let mut collection_states: std::collections::HashMap<
        crate::config::provider::ProviderId,
        RequirementState,
    > = Default::default();
    for (req, planned) in original.requires.collections.iter().zip(&planned_collections) {
        let state = match &planned.state {
            PlannedCollectionState::Here { id } => {
                let inner = collection_model_state(deps, req).await;
                collection_states.insert(id.clone(), inner.clone());
                inner
            }
            PlannedCollectionState::WillCreate => collection_model_state(deps, req).await,
            PlannedCollectionState::Unavailable { .. } => RequirementState::ProviderNotConnected,
        };
        collection_states.insert(req.r#ref.clone(), state);
    }
    let mut agent = vf.agent.clone();
    agent.agent_id = free_id(deps, &agent.agent_id).await?;
    let limits = Limits::of(deps, who, &owned_config(who, vf)).await?;

    let left_out = limits.left_out_all(deps, vf);
    if left_out.iter().any(|l| l.what == "shell")
        && let Some(tools) = agent.tools.as_mut()
    {
        tools.shell = None;
    }
    let out = |what: &str, name: &str| left_out.iter().any(|l| l.what == what && l.name == name);
    // A requirement used only by what is left out isn't asked for.
    let unused = |used_by: &[String]| {
        !used_by.is_empty() && used_by.iter().all(|u| out("function", u) || out("trigger", u) || out("integration", u))
    };

    let integrations = vf
        .requires
        .integrations
        .iter()
        .filter(|r| !out("integration", &r.name) && !unused(&r.used_by))
        .map(|r| {
            let requirement = limits.with_usable_references(deps, r);
            PlannedIntegration { state: integration_state(deps, &requirement), requirement }
        })
        .collect();
    let secrets = vf
        .requires
        .secrets
        .iter()
        .filter(|r| !out("secret", &r.name) && !unused(&r.used_by))
        .map(|r| PlannedSecret { requirement: r.clone(), state: RequirementState::NeedsValue })
        .collect();
    let schedules = vf.schedules.clone().unwrap_or_default();
    let triggers = vf
        .triggers
        .clone()
        .unwrap_or_default()
        .into_iter()
        .filter(|t| !out("trigger", &t.slug))
        .collect();

    let mut notes = Vec::new();
    if !file.unknown_keys.is_empty() {
        notes.push(PlanNote::NewerVizier { version: vf.vizier_version.clone(), unknown_keys: file.unknown_keys.clone() });
    }
    let config = vf.agent.clone().into_config();
    for activity in AgentActivity::ALL {
        let own = config.activities.get(activity).and_then(|setting| setting.model());
        if let Some((provider, model)) = own
            && state_of(deps, provider, &collection_states).await != RequirementState::Met
        {
            notes.push(PlanNote::ActivityNotConnected {
                activity: activity.as_str().into(),
                provider: provider.clone(),
                model: model.into(),
            });
        }
    }
    let top_state = state_of(deps, &vf.requires.model.provider, &collection_states).await;
    Ok(ImportPlan {
        file: file.facts.clone(),
        model: top_state,
        agent,
        collections: planned_collections,
        parts: file.parts(),
        integrations,
        secrets,
        schedules,
        triggers,
        left_out,
        notes,
    })
}

async fn state_of(
    deps: &VizierDependencies,
    provider: &crate::config::provider::ProviderId,
    states: &std::collections::HashMap<crate::config::provider::ProviderId, RequirementState>,
) -> RequirementState {
    match states.get(provider) {
        Some(state) => state.clone(),
        None => model_state(deps, provider).await,
    }
}

fn collection_real_models(req: &CollectionRequirement) -> Vec<crate::schema::RealModel> {
    let mut out = Vec::new();
    for model in &req.models {
        for real in model
            .steps
            .iter()
            .chain(model.rules.iter().map(|r| &r.r#use))
            .chain(model.reader.iter())
        {
            if !out.contains(real) {
                out.push(real.clone());
            }
        }
    }
    out
}

pub async fn collection_model_state(
    deps: &VizierDependencies,
    req: &CollectionRequirement,
) -> RequirementState {
    for real in collection_real_models(req) {
        if real_model_connected(deps, &real.provider).await {
            return RequirementState::Met;
        }
    }
    RequirementState::ProviderNotConnected
}

async fn real_model_connected(
    deps: &VizierDependencies,
    provider: &crate::config::provider::ProviderId,
) -> bool {
    use crate::catalogue::{ProviderOrigin, data::ProviderKind};
    crate::service::catalogue::provider_summaries(deps).await.into_iter().any(|p| {
        p.id == *provider
            && (p.connection.source.is_some() || p.kind == ProviderKind::Local || p.origin == ProviderOrigin::Custom)
    })
}

async fn plan_collections(
    deps: &VizierDependencies,
    who: &Principal,
    vf: &Vizierfile,
) -> Result<(
    Vec<PlannedCollection>,
    std::collections::HashMap<
        crate::config::provider::ProviderId,
        super::collections::ResolvedCollection,
    >,
)> {
    let existing = deps.storage.list_collections().await.unwrap_or_default();
    let allowed = crate::model_access::for_person(&deps.storage, &who.user_id)
        .await
        .unwrap_or_else(|_| crate::model_access::Allowed::Only(Vec::new()));
    let can_create = who.permissions.iter().any(|p| p == "settings:providers")
        || who.role.permissions.iter().any(|p| p == "settings:providers");
    let mut planned = Vec::new();
    let mut resolved = std::collections::HashMap::new();
    for req in &vf.requires.collections {
        let mut used_ids = std::collections::HashSet::new();
        let mut copy = vf.clone();
        super::collections::walk_choices(&mut copy, &mut |provider, model| {
            if *provider == req.r#ref {
                used_ids.insert(model.clone());
            }
        });
        let unavailable = {
            let mut list = Vec::new();
            for real in collection_real_models(req) {
                if !real_model_connected(deps, &real.provider).await {
                    list.push(real);
                }
            }
            list
        };
        let existing_match = existing
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(&req.name));
        let state = if let Some(collection) = existing_match {
            let found: std::collections::HashMap<String, String> = req
                .models
                .iter()
                .filter_map(|file_model| {
                    collection
                        .models
                        .iter()
                        .find(|m| {
                            m.name.eq_ignore_ascii_case(&file_model.name)
                                && m.kind == file_model.kind
                        })
                        .map(|m| (file_model.id.clone(), m.id.clone()))
                })
                .collect();
            let all_used = used_ids.iter().all(|id| found.contains_key(id));
            if !all_used {
                PlannedCollectionState::Unavailable { reason: "model_missing".into() }
            } else if !allowed.permits(&collection.id) {
                PlannedCollectionState::Unavailable { reason: "role_models".into() }
            } else {
                resolved.insert(
                    req.r#ref.clone(),
                    super::collections::ResolvedCollection {
                        id: collection.id.clone(),
                        models: found,
                    },
                );
                PlannedCollectionState::Here { id: collection.id.clone() }
            }
        } else if !can_create {
            PlannedCollectionState::Unavailable { reason: "role_providers".into() }
        } else if matches!(allowed, crate::model_access::Allowed::Only(_)) {
            PlannedCollectionState::Unavailable { reason: "role_models".into() }
        } else {
            PlannedCollectionState::WillCreate
        };
        planned.push(PlannedCollection {
            requirement: req.clone(),
            state,
            unavailable,
        });
    }
    Ok((planned, resolved))
}

/// The file's agent as it would be stored for `who`: the config the role checks are asked on.
pub fn owned_config(who: &Principal, vf: &Vizierfile) -> AgentConfig {
    let mut config = vf.agent.clone().into_config();
    config.owner_id = Some(who.user_id.clone());
    config.shared_to.clear();
    config
}

/// `wanted` when no agent has it, else the first of `wanted-2`, `wanted-3`, … that is free.
pub async fn free_id(deps: &VizierDependencies, wanted: &str) -> Result<String> {
    let taken = |id: String| async move {
        Ok::<_, anyhow::Error>(deps.storage.get_agent(&id).await?.is_some() || crate::service::agent_file::importing(deps, &id))
    };
    if !taken(wanted.to_string()).await? {
        return Ok(wanted.to_string());
    }
    for n in 2.. {
        let id = format!("{wanted}-{n}");
        if !taken(id.clone()).await? {
            return Ok(id);
        }
    }
    unreachable!("an unbounded range always yields a free id")
}

/// Whether the model's provider is connected here: saved credentials, a key in the environment,
/// a local provider, or a custom one.
pub async fn model_state(deps: &VizierDependencies, provider: &crate::config::provider::ProviderId) -> RequirementState {
    if provider.is_collection() {
        if let Ok(Some(collection)) = deps.storage.get_collection(provider).await {
            let mut checked = Vec::new();
            for model in &collection.models {
                for real in model.steps.iter().chain(model.rules.iter().map(|r| &r.r#use)).chain(model.reader.iter()) {
                    if !checked.contains(&real.provider) {
                        checked.push(real.provider.clone());
                        if real_model_connected(deps, &real.provider).await {
                            return RequirementState::Met;
                        }
                    }
                }
            }
        }
        return RequirementState::ProviderNotConnected;
    }
    if real_model_connected(deps, provider).await {
        RequirementState::Met
    } else {
        RequirementState::ProviderNotConnected
    }
}

/// What an integration in the file still needs before it can be created.
pub fn integration_state(deps: &VizierDependencies, requirement: &IntegrationRequirement) -> RequirementState {
    let needs = still_missing(deps, requirement, &requirement.settings);
    if needs.is_empty() { RequirementState::Met } else { RequirementState::NeedsKey { needs } }
}

/// What an integration lacks if it is created with `settings`: the secrets the file named that
/// have no value, and what its kind requires.
pub fn still_missing(
    deps: &VizierDependencies,
    requirement: &IntegrationRequirement,
    settings: &serde_json::Value,
) -> Vec<String> {
    let empty = |path: &str| {
        let value = match path.split_once('.') {
            Some((key, name)) => settings.get(key).and_then(|map| map.get(name)),
            None => settings.get(path),
        };
        !value.is_some_and(super::strip::has_value)
    };
    let Some(kind) = deps.integration_kinds.get(&requirement.kind) else {
        return requirement.needs.iter().filter(|path| empty(path)).cloned().collect();
    };
    // Whether the server makes each up itself, by the secret field it is in.
    let secrets: BTreeMap<String, bool> = super::export::secret_paths(&kind.listing())
        .into_iter()
        .map(|(path, generated)| (path.trim_end_matches(".*").to_string(), generated))
        .collect();
    let mut missing: Vec<String> = requirement
        .needs
        .iter()
        .filter(|path| secrets.get(path.split('.').next().unwrap_or(path)) == Some(&false) && empty(path))
        .cloned()
        .collect();
    for path in super::export::required_settings(kind.as_ref(), settings) {
        if !missing.contains(&path) {
            missing.push(path);
        }
    }
    missing
}

/// What the importer's role and this install allow, asked once.
pub struct Limits {
    shell: bool,
    functions: bool,
    secrets: bool,
    integrations: bool,
    public_webhooks: bool,
    kinds_off: BTreeSet<String>,
    /// What an administrator decided for all agents, and so for the one being made.
    policies: AgentPolicies,
    /// Names of the global MCP servers every agent has to use.
    required_servers: BTreeSet<String>,
}

impl Limits {
    pub async fn of(deps: &VizierDependencies, who: &Principal, config: &AgentConfig) -> Result<Limits> {
        let policies = AgentPolicies::read(&deps.storage, "").await?;
        let servers = deps.storage.list_global_servers().await?;
        let required = servers
            .into_iter()
            .filter(|server| policies.availability(&PolicySubject::server(&server.id)) == Availability::Required);
        Ok(Limits {
            shell: allows(who, config, AgentAction::Shell),
            functions: allows(who, config, AgentAction::Functions),
            secrets: allows(who, config, AgentAction::Secrets),
            integrations: allows(who, config, AgentAction::Integrations),
            public_webhooks: allows(who, config, AgentAction::OpenPublicWebhook),
            kinds_off: crate::integrations::effective::kinds_off(&deps.storage).await?.into_iter().collect(),
            required_servers: required.map(|server| server.name).collect(),
            policies,
        })
    }

    /// Everything in the file this import can't bring, each with why.
    pub fn left_out(&self, vf: &Vizierfile) -> Vec<LeftOut> {
        let note = |what: &str, name: &str, reason: &str| LeftOut { what: what.into(), name: name.into(), reason: reason.into() };
        let mut out = Vec::new();
        if vf.agent.tools.as_ref().is_some_and(|t| t.shell.is_some()) && !self.shell {
            out.push(note("shell", "shell", "role_shell"));
        }
        if !self.functions {
            out.extend(vf.functions.iter().map(|f| note("function", &f.definition.name, "role_functions")));
        }
        if !self.secrets {
            out.extend(vf.requires.secrets.iter().map(|s| note("secret", &s.name, "role_secrets")));
        }
        out
    }

    /// Why an integration can't come along on this install, if it can't.
    pub fn integration_blocked(&self, deps: &VizierDependencies, requirement: &IntegrationRequirement) -> Option<&'static str> {
        if deps.integration_kinds.missing_flag(&requirement.kind).is_some() || deps.integration_kinds.get(&requirement.kind).is_none() {
            Some("kind_unavailable")
        } else if self.kinds_off.contains(&requirement.kind) {
            Some("kind_turned_off")
        } else if !self.integrations {
            Some("role_integrations")
        } else if self.policies.availability(&PolicySubject::addon(&requirement.kind)) == Availability::Required
            || (requirement.kind == MCP_KIND && self.required_servers.contains(&requirement.name))
        {
            Some("set_by_administrator")
        } else {
            None
        }
    }

    /// Why a trigger can't come along, if it can't.
    pub fn trigger_blocked(&self, deps: &VizierDependencies, kind: &str) -> Option<&'static str> {
        match deps.triggers.kinds.get(kind) {
            None => Some("kind_unavailable"),
            Some(kind) if kind.is_public() && !self.public_webhooks => Some("role_public_webhooks"),
            Some(_) => None,
        }
    }

    pub fn functions(&self) -> bool {
        self.functions
    }

    pub fn secrets(&self) -> bool {
        self.secrets
    }

    /// The requirement as this person can bring it. Naming a secret in a connection takes the
    /// right to manage the agent's secrets, so without it those settings are asked for instead.
    /// Settings an administrator locked stay behind.
    pub fn with_usable_references(&self, deps: &VizierDependencies, requirement: &IntegrationRequirement) -> IntegrationRequirement {
        let mut requirement = requirement.clone();
        if let Some(rule) = self.policies.addon(&requirement.kind)
            && let Some(kind) = deps.integration_kinds.get(&requirement.kind)
        {
            let locked = policy::locked_fields(kind.as_ref(), rule);
            if let Some(settings) = requirement.settings.as_object_mut() {
                settings.retain(|field, _| !locked.contains(field));
            }
            requirement.needs.retain(|need| !locked.contains(need.split('.').next().unwrap_or_default()));
        }
        if !self.secrets
            && let Some(kind) = deps.integration_kinds.get(&requirement.kind)
        {
            let paths: Vec<String> = super::export::secret_paths(&kind.listing()).into_iter().map(|(path, _)| path).collect();
            let (settings, asked) = super::strip::strip_references(&paths, &requirement.settings);
            requirement.settings = settings;
            requirement.needs.extend(asked);
        }
        requirement
    }
}

impl Limits {
    /// `left_out` with the integrations and triggers this install or role can't take.
    pub fn left_out_all(&self, deps: &VizierDependencies, vf: &Vizierfile) -> Vec<LeftOut> {
        let mut out = self.left_out(vf);
        for r in &vf.requires.integrations {
            if let Some(reason) = self.integration_blocked(deps, r) {
                out.push(LeftOut { what: "integration".into(), name: r.name.clone(), reason: reason.into() });
            }
        }
        for t in vf.triggers.iter().flatten() {
            if let Some(reason) = self.trigger_blocked(deps, &t.kind) {
                out.push(LeftOut { what: "trigger".into(), name: t.slug.clone(), reason: reason.into() });
            }
        }
        out
    }
}
