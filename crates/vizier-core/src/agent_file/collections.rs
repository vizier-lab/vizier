//! Collections that travel with an agent file: one walk over every model choice, rewriting
//! between install ids (`collection.<8 hex>`, `m-<8 hex>`) and file references (`collection.<n>`,
//! `m-<n>`).

use std::collections::{BTreeSet, HashMap};

use anyhow::{Result, anyhow};

use crate::config::provider::ProviderId;
use crate::dependencies::VizierDependencies;
use crate::schema::agent::ActivitiesPatch;
use crate::schema::{Collection, CollectionKind, CollectionModel};
use crate::service::agents::CreateAgentRequest;
use crate::storage::collection::CollectionStorage;

use super::vizierfile::{CollectionRequirement, Requirements, TriggerDefinition, Vizierfile};
use crate::agent_file::FORMAT;

pub fn is_real_collection(id: &ProviderId) -> bool {
    let Some(rest) = id.as_str().strip_prefix("collection.") else {
        return false;
    };
    rest.len() == 8 && rest.chars().all(|c| c.is_ascii_hexdigit())
}

pub fn file_ref_number(id: &ProviderId) -> Option<u32> {
    if !id.is_collection() || is_real_collection(id) {
        return None;
    }
    let rest = id.as_str().strip_prefix("collection.")?;
    let n: u32 = rest.parse().ok()?;
    (n > 0 && rest.chars().all(|c| c.is_ascii_digit())).then_some(n)
}

fn walk_activities(
    activities: &mut ActivitiesPatch,
    visit: &mut impl FnMut(&mut ProviderId, &mut String),
) {
    for slot in [
        &mut activities.learning,
        &mut activities.scheduled,
        &mut activities.triggers,
        &mut activities.review,
    ] {
        if let Some(patch) = slot
            && let (Some(Some(provider)), Some(Some(model))) =
                (patch.provider.as_mut(), patch.model.as_mut())
        {
            visit(provider, model);
        }
    }
}

/// Every place in an agent's choices that names a model, including the requirement's own model.
pub fn walk_choices(vf: &mut Vizierfile, visit: &mut impl FnMut(&mut ProviderId, &mut String)) {
    visit(&mut vf.requires.model.provider, &mut vf.requires.model.model);
    visit(&mut vf.agent.provider, &mut vf.agent.model);
    if let Some(activities) = &mut vf.agent.activities {
        walk_activities(activities, visit);
    }
    if let Some(tools) = &mut vf.agent.tools {
        if let Some(settings) = &mut tools.read_image_settings
            && let (Some(provider), Some(model)) = (&mut settings.provider, &mut settings.model)
        {
            visit(provider, model);
        }
        if let Some(settings) = &mut tools.image_gen_settings
            && let Some(collection) = &mut settings.collection
        {
            visit(&mut collection.id, &mut collection.model);
        }
    }
    for trigger in vf.triggers.iter_mut().flat_map(|list| list.iter_mut()) {
        if let Some(triage) = &mut trigger.triage
            && let (Some(provider), Some(model)) = (&mut triage.provider, &mut triage.model)
            && let Ok(mut id) = ProviderId::parse(provider)
        {
            visit(&mut id, model);
            *provider = id.to_string();
        }
    }
}

/// Every collection a file's choices use: real ids before export, or references before import.
pub fn used_collections(vf: &mut Vizierfile) -> Vec<ProviderId> {
    let mut seen = Vec::new();
    walk_choices(vf, &mut |provider, _| {
        if provider.is_collection() && !seen.contains(provider) {
            seen.push(provider.clone());
        }
    });
    seen
}

/// Whether the agent's choices (not requirements) still use `reference`.
pub fn agent_uses_collection(agent: &CreateAgentRequest, triggers: &[TriggerDefinition], reference: &ProviderId) -> bool {
    let mut vf = dummy();
    vf.agent = agent.clone();
    vf.triggers = Some(triggers.to_vec());
    let mut used = false;
    walk_choices(&mut vf, &mut |provider, _| {
        if provider == reference {
            used = true;
        }
    });
    used
}

fn dummy() -> Vizierfile {
    Vizierfile {
        format: FORMAT,
        vizier_version: String::new(),
        agent: CreateAgentRequest {
            agent_id: String::new(),
            name: String::new(),
            description: None,
            provider: ProviderId::new_static("placeholder"),
            model: String::new(),
            effort: None,
            activities: None,
            system_prompt: None,
            thinking_depth: None,
            checkpoint_threshold: None,
            max_tokens: None,
            context_window: None,
            tools: None,
            prompt_timeout: None,
            reflection_enabled: None,
            dream_enabled: None,
            dream_schedule: None,
            dream_provider: None,
            dream_model: None,
            avatar_url: None,
            profile: None,
            silent_read_initiative_chance: None,
            embedding: None,
            indexer: None,
        },
        skills: vec![],
        functions: vec![],
        requires: Requirements {
            model: super::vizierfile::ModelRequirement {
                provider: ProviderId::new_static("placeholder"),
                model: String::new(),
            },
            integrations: vec![],
            secrets: vec![],
            collections: vec![],
        },
        schedules: None,
        triggers: None,
    }
}

/// Rewrite real collection ids and model ids in `vf` to file references, adding the whole used
/// collections to `requires.collections`. Returns the collection names carried along.
pub async fn rewrite_for_export(deps: &VizierDependencies, vf: &mut Vizierfile) -> Result<Vec<String>> {
    let used = used_collections(vf);
    let mut found = Vec::new();
    for id in used {
        if !is_real_collection(&id) {
            continue;
        }
        if let Some(collection) = deps.storage.get_collection(&id).await? {
            found.push(collection);
        }
    }
    found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
    let mut map: HashMap<ProviderId, (ProviderId, HashMap<String, String>)> = HashMap::new();
    let mut requirements = Vec::new();
    let mut names = Vec::new();
    let mut next_model = 1usize;
    for (ci, collection) in found.iter().enumerate() {
        let reference = ProviderId::parse(&format!("collection.{}", ci + 1))
            .map_err(|e| anyhow!(e.to_string()))?;
        let mut models = Vec::new();
        let mut model_map = HashMap::new();
        for model in &collection.models {
            let file_model = format!("m-{}", next_model);
            next_model += 1;
            model_map.insert(model.id.clone(), file_model.clone());
            models.push(CollectionModel {
                id: file_model,
                ..model.clone()
            });
        }
        map.insert(collection.id.clone(), (reference.clone(), model_map));
        requirements.push(CollectionRequirement {
            r#ref: reference,
            name: collection.name.clone(),
            models,
        });
        names.push(collection.name.clone());
    }
    walk_choices(vf, &mut |provider, model| {
        if let Some((reference, model_map)) = map.get(provider) {
            *provider = reference.clone();
            if let Some(replacement) = model_map.get(model.as_str()) {
                *model = replacement.clone();
            }
        }
    });
    vf.requires.collections = requirements;
    Ok(names)
}

/// One collection the receiving install resolved for an import.
#[derive(Debug, Clone)]
pub struct ResolvedCollection {
    pub id: ProviderId,
    pub models: HashMap<String, String>,
}

/// Rewrite file references in `vf` (and its agent/triggers, which are cloned into the choices) to
/// the install's real collection and model ids.
pub fn rewrite_to_real(vf: &mut Vizierfile, resolved: &HashMap<ProviderId, ResolvedCollection>) -> Result<()> {
    let mut checked = resolved.clone();
    walk_choices(vf, &mut |provider, model| {
        if let Some(entry) = checked.get(provider).cloned() {
            *provider = entry.id.clone();
            if let Some(real) = entry.models.get(model.as_str()) {
                *model = real.clone();
            }
        }
    });
    Ok(())
}

/// Rewrite just an agent request's model choices from file references to real ids.
pub fn rewrite_agent_request(
    agent: &mut CreateAgentRequest,
    resolved: &HashMap<ProviderId, ResolvedCollection>,
) -> Result<()> {
    let mut temp = dummy();
    temp.agent = agent.clone();
    temp.requires.collections.clear();
    temp.triggers = None;
    rewrite_to_real(&mut temp, resolved)?;
    *agent = temp.agent;
    Ok(())
}

/// Validate a whole file's collections and every reference to them.
pub fn validate_file(vf: &Vizierfile) -> Result<()> {
    let mut refs = HashMap::new();
    let mut seen_names = BTreeSet::new();
    let mut model_ids = BTreeSet::new();
    for requirement in &vf.requires.collections {
        let Some(n) = file_ref_number(&requirement.r#ref) else {
            return Err(anyhow!(
                "collection ref '{}' must be collection.<n>",
                requirement.r#ref
            ));
        };
        if refs.contains_key(&requirement.r#ref) {
            return Err(anyhow!("two collections use the reference 'collection.{n}'"));
        }
        if !seen_names.insert(requirement.name.to_lowercase()) {
            return Err(anyhow!("two collections are named '{}'", requirement.name));
        }
        let mut local_ids = BTreeSet::new();
        for model in &requirement.models {
            if !model.id.starts_with("m-") || !model.id[2..].chars().all(|c| c.is_ascii_digit()) {
                return Err(anyhow!(
                    "collection '{}': model id '{}' must be m-<n> in a file",
                    requirement.name,
                    model.id
                ));
            }
            if !local_ids.insert(model.id.clone()) {
                return Err(anyhow!(
                    "collection '{}': two models use the id '{}'",
                    requirement.name,
                    model.id
                ));
            }
            if !model_ids.insert(model.id.clone()) && model.id.len() > 2 {
                // ids are unique in the file as a whole; requirement-local duplicates were caught
                // above, and repeated ids across requirements are refused too.
                return Err(anyhow!("two models in the file use the id '{}'", model.id));
            }
        }
        let collection = Collection {
            id: requirement.r#ref.clone(),
            name: requirement.name.clone(),
            models: requirement.models.clone(),
            created_at: crate::time::now(),
            updated_at: crate::time::now(),
        };
        crate::schema::collection::validate_collection(&collection)
            .map_err(|e| anyhow!("collection '{}': {} {}", requirement.name, e.field, e.message))?;
        refs.insert(requirement.r#ref.clone(), requirement);
    }
    let mut choices = vf.clone();
    let mut bad = Vec::new();
    walk_choices(&mut choices, &mut |provider, model| {
        if !provider.is_collection() {
            return;
        }
        match refs.get(&*provider) {
            None => bad.push(format!("collection '{}' is not in requires.collections", provider)),
            Some(requirement) => {
                if !requirement.models.iter().any(|m| m.id == *model) {
                    bad.push(format!(
                        "model '{}' is not in collection '{}'",
                        model, requirement.name
                    ));
                }
            }
        }
    });
    if let Some(problem) = bad.into_iter().next() {
        return Err(anyhow!(problem));
    }
    Ok(())
}

/// Make the models' ids the server's shape while keeping what each file model meant.
pub fn created_models(requirement: &CollectionRequirement) -> (Vec<CollectionModel>, HashMap<String, String>) {
    let mut map = HashMap::new();
    let models = requirement
        .models
        .iter()
        .map(|model| {
            let id = crate::schema::new_model_id();
            map.insert(model.id.clone(), id.clone());
            CollectionModel { id, ..model.clone() }
        })
        .collect();
    (models, map)
}

pub fn same_kind(model: &CollectionModel) -> CollectionKind {
    model.kind
}
