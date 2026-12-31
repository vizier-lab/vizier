//! Model collections: a named set of real models chosen like a provider. Only an
//! administrator may make, change or delete one.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::{
    auth::Principal,
    config::provider::ProviderId,
    dependencies::VizierDependencies,
    schema::{
        AgentActivity, Collection, CollectionKind, CollectionModel, RealModel,
        new_collection_id, new_model_id,
    },
    service::{
        ServiceError,
        catalogue::provider_summaries,
        usage::{self, AffectedAgent, collection_providers},
    },
    storage::{
        agent::AgentStorage,
        collection::CollectionStorage,
        provider::{CustomProviderStorage, ProviderStorage},
        trigger::TriggerStorage,
        user::UserStorage,
    },
};

const PERMISSION: &str = "settings:providers";

/// One row of `GET /collections`.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct CollectionResponse {
    pub id: ProviderId,
    pub name: String,
    pub models: Vec<CollectionModel>,
    /// How many agents use the collection.
    pub agents: usize,
    /// How many connected providers it draws on.
    pub providers: usize,
}

/// One collection model as an agent uses it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct UsedModel {
    pub id: String,
    pub name: String,
}

/// An agent that uses a collection, with the collection models and kinds of work that do.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct UsedByAgent {
    pub id: String,
    pub name: String,
    pub models: Vec<UsedModel>,
    pub work: Vec<String>,
}

/// A role that allows the collection.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct RoleRef {
    pub role_id: String,
    pub name: String,
}

/// One collection with who uses it and what it cannot reach.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct CollectionDetailResponse {
    pub id: ProviderId,
    pub name: String,
    pub models: Vec<CollectionModel>,
    pub agents: usize,
    pub providers: usize,
    pub used_by: Vec<UsedByAgent>,
    pub roles: Vec<RoleRef>,
    /// Real models in it that no connected provider offers.
    pub unavailable: Vec<RealModel>,
}

/// The body of create and update.
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct CollectionBody {
    pub name: String,
    #[serde(default)]
    pub models: Option<Vec<CollectionModel>>,
}

fn internal(e: impl std::fmt::Display) -> ServiceError {
    ServiceError::Internal(e.to_string())
}

fn invalid(e: crate::schema::Invalid) -> ServiceError {
    ServiceError::invalid(e.to_string())
}

fn parse_id(raw: &str) -> Result<ProviderId, ServiceError> {
    let id = ProviderId::parse(raw).map_err(|_| ServiceError::invalid("invalid collection id"))?;
    if !id.is_collection() {
        return Err(ServiceError::invalid("invalid collection id"));
    }
    Ok(id)
}

async fn load(deps: &VizierDependencies, raw: &str) -> Result<Collection, ServiceError> {
    let id = parse_id(raw)?;
    match deps.storage.get_collection(&id).await {
        Ok(Some(collection)) => Ok(collection),
        Ok(None) => Err(ServiceError::NotFound("collection not found".into())),
        Err(e) => Err(internal(e)),
    }
}

/// Check the name is 1–64 characters and not taken by another collection.
async fn check_name(
    deps: &VizierDependencies,
    name: &str,
    except: Option<&ProviderId>,
) -> Result<(), ServiceError> {
    let trimmed = name.trim();
    let chars = trimmed.chars().count();
    if chars == 0 || chars > crate::schema::collection::MAX_NAME_CHARS {
        return Err(ServiceError::invalid(format!(
            "name: must be 1 to {} characters",
            crate::schema::collection::MAX_NAME_CHARS
        )));
    }
    let wanted = trimmed.to_lowercase();
    let existing = deps.storage.list_collections().await.map_err(internal)?;
    if existing
        .iter()
        .any(|c| Some(&c.id) != except && c.name.trim().to_lowercase() == wanted)
    {
        return Err(ServiceError::invalid(format!(
            "name: another collection is already named \"{trimmed}\""
        )));
    }
    Ok(())
}

/// Real models `deps` can reach right now, by provider.
struct Reachable {
    connected: HashSet<ProviderId>,
    deps: VizierDependencies,
}

impl Reachable {
    async fn load(deps: &VizierDependencies) -> Self {
        let summaries = provider_summaries(deps).await;
        let connected = summaries
            .into_iter()
            .filter(|p| p.can_chat() || p.connection.status == "connected")
            .map(|p| p.id)
            .collect();
        Self {
            connected,
            deps: deps.clone(),
        }
    }

    /// Whether the provider is connected and offers this model for chat.
    async fn offers_chat(&self, provider: &ProviderId, model: &str) -> bool {
        if !self.connected.contains(provider) {
            return false;
        }
        if *provider == ProviderId::DUMMYPLUG {
            return true;
        }
        if let Ok(Some(custom)) = self.deps.storage.get_custom_provider(provider).await {
            return custom.models.iter().any(|m| m.id == model);
        }
        if *provider == ProviderId::OLLAMA || *provider == ProviderId::LLAMA_CPP {
            return true;
        }
        self.deps
            .catalogue
            .models(provider, true)
            .iter()
            .any(|m| m.id == model)
    }

    async fn unavailable(&self, real: &RealModel) -> bool {
        !self.offers_chat(&real.provider, &real.model).await
    }
}

fn all_real_models(model: &CollectionModel) -> Vec<&RealModel> {
    let mut out: Vec<&RealModel> = model.steps.iter().collect();
    for rule in &model.rules {
        out.push(&rule.r#use);
    }
    if let Some(reader) = &model.reader {
        out.push(reader);
    }
    out
}

fn collection_real_models(collection: &Collection) -> Vec<&RealModel> {
    collection
        .models
        .iter()
        .flat_map(all_real_models)
        .collect()
}

/// Both chat and image models are accepted; schema validation checks their rules and steps.
fn check_kind_limits(_model: &CollectionModel) -> Result<(), ServiceError> {
    Ok(())
}

/// Refuse a new real model that no connected provider offers. One already saved may stay
/// after its provider is disconnected.
async fn check_new_real_models(
    deps: &VizierDependencies,
    models: &[CollectionModel],
    existing: Option<&Collection>,
) -> Result<(), ServiceError> {
    let known: Vec<(ProviderId, String)> = existing
        .map(|c| {
            collection_real_models(c)
                .into_iter()
                .map(|r| (r.provider.clone(), r.model.clone()))
                .collect()
        })
        .unwrap_or_default();
    let reachable = Reachable::load(deps).await;
    for (i, model) in models.iter().enumerate() {
        let image_kind = model.kind == CollectionKind::Image;
        let mut fields: Vec<(String, &RealModel, bool)> = model
            .steps
            .iter()
            .enumerate()
            .map(|(j, real)| (format!("models[{i}].steps[{j}]"), real, image_kind))
            .collect();
        for (j, rule) in model.rules.iter().enumerate() {
            fields.push((format!("models[{i}].rules[{j}].use"), &rule.r#use, image_kind));
        }
        if let Some(reader) = &model.reader {
            fields.push((format!("models[{i}].reader"), reader, false));
        }
        for (field, real, is_image) in fields {
            if known.contains(&(real.provider.clone(), real.model.clone())) {
                continue;
            }
            if is_image {
                if crate::schema::agent::ImageGenProvider::for_provider(&real.provider).is_none() {
                    return Err(ServiceError::invalid(format!(
                        "{field} ({}): provider \"{}\" does not draw pictures",
                        model.name.trim(),
                        real.provider
                    )));
                }
                if real.model.trim().is_empty() {
                    return Err(ServiceError::invalid(format!(
                        "{field} ({}): the model id must not be empty",
                        model.name.trim()
                    )));
                }
                let connected = reachable.connected.contains(&real.provider)
                    || real.provider == ProviderId::DUMMYPLUG;
                if !connected {
                    return Err(ServiceError::invalid(format!(
                        "{field} ({}): provider \"{}\" is not connected",
                        model.name.trim(),
                        real.provider
                    )));
                }
                continue;
            }
            if !reachable.connected.contains(&real.provider) {
                return Err(ServiceError::invalid(format!(
                    "{field} ({}): provider \"{}\" is not connected",
                    model.name.trim(),
                    real.provider
                )));
            }
            if !reachable.offers_chat(&real.provider, &real.model).await {
                return Err(ServiceError::invalid(format!(
                    "{field} ({}): model \"{}\" is not offered by \"{}\"",
                    model.name.trim(),
                    real.model,
                    real.provider
                )));
            }
        }
    }
    Ok(())
}

/// Check the models as the body sent them, saving ids the client sent back.
fn build_models(
    sent: Vec<CollectionModel>,
    existing: Option<&Collection>,
) -> Result<Vec<CollectionModel>, ServiceError> {
    let mut out = Vec::with_capacity(sent.len());
    for (i, mut model) in sent.into_iter().enumerate() {
        model.name = model.name.trim().to_string();
        check_kind_limits(&model).map_err(|e| match e {
            ServiceError::Invalid { message, .. } => ServiceError::invalid(format!(
                "model \"{}\": {message}",
                model.name
            )),
            other => other,
        })?;
        if model.id.trim().is_empty() {
            model.id = new_model_id();
        } else if let Some(saved) = existing.and_then(|c| c.models.iter().find(|m| m.id == model.id)) {
            if saved.kind != model.kind {
                return Err(ServiceError::invalid(format!(
                    "models[{i}].kind ({}): the kind of a saved model cannot be changed",
                    model.name
                )));
            }
        } else if existing.is_some() {
            return Err(ServiceError::invalid(format!(
                "models[{i}].id ({}): the model id \"{}\" is not in the collection",
                model.name, model.id
            )));
        } else {
            return Err(ServiceError::invalid(format!(
                "models[{i}].id ({}): a new collection cannot keep the model id \"{}\"",
                model.name, model.id
            )));
        }
        out.push(model);
    }
    Ok(out)
}

fn validate(models: &[CollectionModel]) -> Result<(), ServiceError> {
    let temp = Collection {
        id: new_collection_id(),
        name: "validation".into(),
        models: models.to_vec(),
        created_at: crate::time::now(),
        updated_at: crate::time::now(),
    };
    // The collection's own name is checked separately.
    for model in &temp.models {
        crate::schema::collection::validate_model(model).map_err(invalid)?;
    }
    let mut names: Vec<String> = Vec::new();
    let mut ids: Vec<String> = Vec::new();
    for model in models {
        let name = model.name.trim().to_lowercase();
        if names.contains(&name) {
            return Err(ServiceError::invalid(format!(
                "name ({}): another model in the collection has this name",
                model.name
            )));
        }
        names.push(name);
        if ids.contains(&model.id) {
            return Err(ServiceError::invalid(format!(
                "id ({}): two models share this id",
                model.name
            )));
        }
        ids.push(model.id.clone());
    }
    Ok(())
}

/// The collection models and kinds of work each agent uses.
async fn used_by_agents(
    deps: &VizierDependencies,
    collection: &Collection,
) -> Result<Vec<UsedByAgent>, ServiceError> {
    let agents = deps.storage.list_agents().await.map_err(internal)?;
    let triggers = deps.storage.list_triggers(None).await.unwrap_or_default();
    let model_name = |id: &str| -> Option<&CollectionModel> {
        collection.models.iter().find(|m| m.id == id)
    };
    let mut out = vec![];
    for (agent_id, config) in agents {
        let mut models: Vec<UsedModel> = vec![];
        let mut work: Vec<String> = vec![];
        let mut note = |id: &str, kind: &str| {
            let Some(found) = model_name(id) else {
                return;
            };
            if !models.iter().any(|m| m.id == found.id) {
                models.push(UsedModel {
                    id: found.id.clone(),
                    name: found.name.clone(),
                });
            }
            if !work.iter().any(|w| w == kind) {
                work.push(kind.to_string());
            }
        };
        for activity in AgentActivity::ALL {
            let choice = config.choice_for(activity);
            if choice.provider == collection.id {
                note(&choice.model, activity.as_str());
            }
        }
        let read_image = &config.tools.read_image;
        if read_image.enabled
            && read_image.settings.provider.as_ref() == Some(&collection.id)
            && let Some(model) = read_image.settings.model.as_deref()
        {
            note(model, "read_image");
        }
        for trigger in triggers.iter().filter(|t| t.agent_id == agent_id) {
            if let Some((provider, model)) = trigger.triage.as_ref().and_then(|t| t.model())
                && ProviderId::parse(provider).ok().as_ref() == Some(&collection.id)
            {
                note(model, "triage");
            }
        }
        if !work.is_empty() {
            out.push(UsedByAgent {
                id: agent_id,
                name: config.name,
                models,
                work,
            });
        }
    }
    Ok(out)
}

fn providers_count(collection: &Collection) -> usize {
    collection_providers(collection).len()
}

pub async fn list(
    deps: &VizierDependencies,
    user: &Principal,
) -> Result<Vec<CollectionResponse>, ServiceError> {
    crate::access::require(user, PERMISSION)?;
    let collections = deps.storage.list_collections().await.map_err(internal)?;
    let mut out = Vec::with_capacity(collections.len());
    for collection in collections {
        let used = used_by_agents(deps, &collection).await?.len();
        let providers = providers_count(&collection);
        out.push(CollectionResponse {
            id: collection.id,
            name: collection.name,
            models: collection.models,
            agents: used,
            providers,
        });
    }
    Ok(out)
}

/// Create a collection while importing an agent file. Its real models need not be connected yet;
/// their failures are shown at run time. The caller's permission and the name rules still hold.
pub async fn create_from_import(
    deps: &VizierDependencies,
    user: &Principal,
    name: &str,
    models: Vec<CollectionModel>,
) -> Result<Collection, ServiceError> {
    crate::access::require(user, PERMISSION)?;
    let name = name.trim().to_string();
    check_name(deps, &name, None).await?;
    validate(&models)?;
    let now = crate::time::now();
    let collection = Collection {
        id: new_collection_id(),
        name,
        models,
        created_at: now,
        updated_at: now,
    };
    crate::schema::collection::validate_collection(&collection).map_err(invalid)?;
    deps.storage.upsert_collection(&collection).await.map_err(internal)?;
    Ok(collection)
}

pub async fn get(
    deps: &VizierDependencies,
    user: &Principal,
    id: &str,
) -> Result<CollectionDetailResponse, ServiceError> {
    crate::access::require(user, PERMISSION)?;
    let collection = load(deps, id).await?;
    let used_by = used_by_agents(deps, &collection).await?;
    let reachable = Reachable::load(deps).await;
    let mut unavailable: Vec<RealModel> = vec![];
    for real in collection_real_models(&collection) {
        if reachable.unavailable(real).await && !unavailable.contains(real) {
            unavailable.push(real.clone());
        }
    }
    Ok(CollectionDetailResponse {
        id: collection.id.clone(),
        name: collection.name.clone(),
        models: collection.models.clone(),
        agents: used_by.len(),
        providers: providers_count(&collection),
        used_by,
        roles: {
            let mut roles = Vec::new();
            if let Ok(list) = crate::storage::user::UserStorage::list_roles(&*deps.storage).await {
                for role in list {
                    if role.models.as_ref().is_none_or(|m| m.contains(&collection.id)) {
                        roles.push(RoleRef { role_id: role.role_id, name: role.name });
                    }
                }
            }
            roles
        },
        unavailable,
    })
}

pub async fn create(
    deps: &VizierDependencies,
    user: &Principal,
    body: CollectionBody,
) -> Result<CollectionDetailResponse, ServiceError> {
    crate::access::require(user, PERMISSION)?;
    let name = body.name.trim().to_string();
    check_name(deps, &name, None).await?;
    let models = build_models(body.models.unwrap_or_default(), None)?;
    check_new_real_models(deps, &models, None).await?;
    validate(&models)?;
    let now = crate::time::now();
    let collection = Collection {
        id: new_collection_id(),
        name,
        models,
        created_at: now,
        updated_at: now,
    };
    crate::schema::collection::validate_collection(&collection).map_err(invalid)?;
    deps.storage.upsert_collection(&collection).await.map_err(internal)?;
    get(deps, user, collection.id.as_str()).await
}

pub async fn update(
    deps: &VizierDependencies,
    user: &Principal,
    id: &str,
    body: CollectionBody,
    confirm: bool,
) -> Result<CollectionDetailResponse, ServiceError> {
    crate::access::require(user, PERMISSION)?;
    let current = load(deps, id).await?;
    let name = body.name.trim().to_string();
    check_name(deps, &name, Some(&current.id)).await?;
    let models = build_models(body.models.unwrap_or_default(), Some(&current))?;
    check_new_real_models(deps, &models, Some(&current)).await?;
    validate(&models)?;

    if !confirm {
        let kept: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        let removed: Vec<&str> = current
            .models
            .iter()
            .map(|m| m.id.as_str())
            .filter(|mid| !kept.contains(mid))
            .collect();
        if !removed.is_empty() {
            let used = used_by_agents(deps, &current).await?;
            let affected: Vec<AffectedAgent> = used
                .into_iter()
                .filter(|agent| {
                    agent.models.iter().any(|m| removed.contains(&m.id.as_str()))
                })
                .map(|agent| AffectedAgent {
                    id: agent.id,
                    name: agent.name,
                    features: agent.work,
                })
                .collect();
            if !affected.is_empty() {
                return Err(usage::in_use_conflict(
                    "a removed model",
                    affected,
                    "save without it",
                ));
            }
        }
    }

    let updated = Collection {
        id: current.id.clone(),
        name,
        models,
        created_at: current.created_at,
        updated_at: crate::time::now(),
    };
    crate::schema::collection::validate_collection(&updated).map_err(invalid)?;
    deps.storage.upsert_collection(&updated).await.map_err(internal)?;
    get(deps, user, updated.id.as_str()).await
}

pub async fn remove(
    deps: &VizierDependencies,
    user: &Principal,
    id: &str,
    confirm: bool,
) -> Result<(), ServiceError> {
    crate::access::require(user, PERMISSION)?;
    let current = load(deps, id).await?;
    if !confirm {
        let used = used_by_agents(deps, &current).await?;
        let affected: Vec<AffectedAgent> = used
            .into_iter()
            .map(|agent| AffectedAgent {
                id: agent.id,
                name: agent.name,
                features: agent.work,
            })
            .collect();
        if !affected.is_empty() {
            return Err(usage::in_use_conflict("this collection", affected, "delete"));
        }
    }
    deps.storage.delete_collection(&current.id).await.map_err(internal)?;
    if let Ok(roles) = deps.storage.list_roles().await {
        for role in roles {
            if let Some(list) = &role.models
                && list.contains(&current.id)
            {
                let left: Vec<ProviderId> = list
                    .iter()
                    .filter(|id| **id != current.id)
                    .cloned()
                    .collect();
                if let Err(e) = deps
                    .storage
                    .update_role_models(&role.role_id, Some(left))
                    .await
                {
                    tracing::warn!(role = %role.role_id, "could not remove a deleted collection from a role: {e}");
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        auth::Role,
        schema::{ProviderCredentials, ProviderEntry, Rule, RuleWhen},
    };

    fn principal(with_settings: bool) -> Principal {
        let permissions: Vec<String> = if with_settings {
            vec![PERMISSION.to_string()]
        } else {
            vec!["agents:create".to_string()]
        };
        Principal {
            user_id: "root".into(),
            username: "root".into(),
            role: Role {
                role_id: "r".into(),
                name: if with_settings { "admin".into() } else { "member".into() },
                permissions: permissions.clone(),
                is_system: with_settings,
                created_at: crate::time::now(),
                models: None,
            },
            permissions,
            method: crate::auth::AuthMethod::Jwt,
        }
    }

    async fn deps() -> (VizierDependencies, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let config = crate::config::VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        };
        let deps = VizierDependencies::new(config).await.unwrap();
        deps.storage
            .upsert_provider(&ProviderEntry {
                id: ProviderId::DUMMYPLUG,
                credentials: ProviderCredentials {
                    base_url: Some("http://127.0.0.1:9/v1".into()),
                    ..Default::default()
                },
            })
            .await
            .unwrap();
        (deps, dir)
    }

    fn chat_model(name: &str, model: &str) -> CollectionModel {
        CollectionModel {
            id: String::new(),
            name: name.into(),
            kind: CollectionKind::Chat,
            steps: vec![RealModel::new(ProviderId::DUMMYPLUG, model)],
            rules: vec![],
            reader: None,
        }
    }

    fn body(name: &str, models: Vec<CollectionModel>) -> CollectionBody {
        CollectionBody {
            name: name.into(),
            models: Some(models),
        }
    }

    #[tokio::test]
    async fn only_settings_providers_may_write() {
        let (deps, _d) = deps().await;
        let admin = principal(true);
        let member = principal(false);
        let err = list(&deps, &member).await.unwrap_err();
        assert_eq!(err.status(), 403);
        let err = create(&deps, &member, body("Team", vec![])).await.unwrap_err();
        assert_eq!(err.status(), 403);
        create(&deps, &admin, body("Team", vec![chat_model("Everyday", "m")]))
            .await
            .unwrap();
        let id = list(&deps, &admin).await.unwrap()[0].id.as_str().to_string();
        assert_eq!(update(&deps, &member, &id, body("X", vec![]), true).await.unwrap_err().status(), 403);
        assert_eq!(remove(&deps, &member, &id, true).await.unwrap_err().status(), 403);
    }

    #[tokio::test]
    async fn broken_rules_are_refused_naming_the_field_and_model() {
        let (deps, _d) = deps().await;
        let admin = principal(true);
        let err = create(&deps, &admin, body("", vec![chat_model("Everyday", "m")]))
            .await
            .unwrap_err();
        assert!(err.message().contains("name"), "{err}");

        let mut image = chat_model("Pictures", "m");
        image.kind = CollectionKind::Image;
        let created_image = create(&deps, &admin, body("Team", vec![image])).await.unwrap();
        assert_eq!(created_image.models[0].kind, CollectionKind::Image);
        remove(&deps, &admin, created_image.id.as_str(), true).await.unwrap();

        let mut two = chat_model("Everyday", "m");
        two.steps.push(RealModel::new(ProviderId::DUMMYPLUG, "other"));
        let created_two = create(&deps, &admin, body("Team", vec![two])).await.unwrap();
        assert_eq!(created_two.models[0].steps.len(), 2);
        remove(&deps, &admin, created_two.id.as_str(), true).await.unwrap();

        let mut ruled = chat_model("Everyday", "m");
        ruled.rules.push(Rule {
            when: RuleWhen::Images,
            topic: None,
            r#use: RealModel::new(ProviderId::DUMMYPLUG, "m"),
        });
        let created_ruled = create(&deps, &admin, body("Ruled", vec![ruled])).await.unwrap();
        assert_eq!(created_ruled.models[0].rules.len(), 1);
        remove(&deps, &admin, created_ruled.id.as_str(), true).await.unwrap();

        let mut missing_reader = chat_model("Everyday", "m");
        missing_reader.rules.push(Rule {
            when: RuleWhen::Topic,
            topic: Some("code".into()),
            r#use: RealModel::new(ProviderId::DUMMYPLUG, "m"),
        });
        let err = create(&deps, &admin, body("Topics", vec![missing_reader]))
            .await
            .unwrap_err();
        assert!(err.message().contains("reader"), "{err}");

        let err = create(&deps, &admin, body("Team", vec![chat_model("Everyday", "m"), chat_model("everyday", "m")]))
            .await
            .unwrap_err();
        assert!(err.message().to_lowercase().contains("everyday"), "{err}");

        // An empty list is allowed by the data model; the collection is simply not offered.
        create(&deps, &admin, body("Empty", vec![])).await.unwrap();
    }

    #[tokio::test]
    async fn ids_sent_back_are_kept_and_a_new_collection_cannot_keep_one() {
        let (deps, _d) = deps().await;
        let admin = principal(true);
        let mut keep = chat_model("Everyday", "m");
        keep.id = "m-12345678".into();
        let err = create(&deps, &admin, body("Team", vec![keep.clone()]))
            .await
            .unwrap_err();
        assert!(err.message().contains("m-12345678"), "{err}");

        let created = create(&deps, &admin, body("Team", vec![chat_model("Everyday", "m")]))
            .await
            .unwrap();
        let model_id = created.models[0].id.clone();
        let mut sent = chat_model("Everyday", "m");
        sent.id = model_id.clone();
        let updated = update(&deps, &admin, created.id.as_str(), body("Team", vec![sent]), true)
            .await
            .unwrap();
        assert_eq!(updated.models[0].id, model_id);

        let mut unknown = chat_model("Everyday", "m");
        unknown.id = "m-deadbeef".into();
        let err = update(&deps, &admin, created.id.as_str(), body("Team", vec![unknown]), true)
            .await
            .unwrap_err();
        assert!(err.message().contains("m-deadbeef"), "{err}");
    }

    #[tokio::test]
    async fn delete_and_removing_a_used_model_name_the_agents_until_confirmed() {
        let (deps, _d) = deps().await;
        let admin = principal(true);
        let created = create(&deps, &admin, body("Team", vec![chat_model("Everyday", "m")]))
            .await
            .unwrap();
        let model_id = created.models[0].id.clone();
        let mut config = crate::tests_support::agent_config("nancy");
        config.name = "Nancy".into();
        config.provider = created.id.clone();
        config.model = model_id.clone();
        deps.storage.create_agent("nancy", &config).await.unwrap();

        let listed = list(&deps, &admin).await.unwrap();
        assert_eq!(listed[0].agents, 1);
        assert_eq!(listed[0].providers, 1);

        let detail = get(&deps, &admin, created.id.as_str()).await.unwrap();
        assert_eq!(detail.used_by[0].name, "Nancy");
        assert_eq!(detail.used_by[0].models[0].name, "Everyday");
        assert!(detail.used_by[0].work.contains(&"chat".into()));
        assert_eq!(detail.unavailable.len(), 0, "dummyplug accepts any model name");

        let err = remove(&deps, &admin, created.id.as_str(), false).await.unwrap_err();
        match err {
            ServiceError::Conflict { message, data, .. } => {
                assert!(message.contains("Nancy"), "{message}");
                let agents = data.unwrap()["agents"].as_array().unwrap().clone();
                assert_eq!(agents[0]["id"], "nancy");
            }
            other => panic!("a conflict, not {other:?}"),
        }

        // Saving without the model the agent uses is refused too.
        let err = update(&deps, &admin, created.id.as_str(), body("Team", vec![]), false)
            .await
            .unwrap_err();
        assert_eq!(err.status(), 409);
        assert!(err.message().contains("Nancy"), "{err}");

        // Confirming goes ahead, and deleting an unused collection needs no confirmation.
        update(&deps, &admin, created.id.as_str(), body("Team", vec![]), true)
            .await
            .unwrap();
        remove(&deps, &admin, created.id.as_str(), false).await.unwrap();
        assert!(list(&deps, &admin).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn collections_are_listed_for_chat_only_with_their_models() {
        use crate::service::catalogue::{self, ModelCapability};
        use crate::schema::ModelOverride;

        let (deps, _d) = deps().await;
        let admin = principal(true);
        let created = create(&deps, &admin, body("Team", vec![chat_model("Everyday", "m")]))
            .await
            .unwrap();

        let chat = catalogue::list_providers(&deps, None, Some("chat"), None).await;
        let listing = chat
            .iter()
            .find(|p| p.id == created.id)
            .expect("the collection is offered under kind=chat");
        assert_eq!(listing.origin, crate::catalogue::ProviderOrigin::Collection);
        assert_eq!(listing.connection.status, "connected");
        assert!(listing.fields.is_empty());
        assert_eq!(listing.model_count, 1);

        for kind in ["media", "local", "custom"] {
            let other = catalogue::list_providers(&deps, None, Some(kind), None).await;
            assert!(
                other.iter().all(|p| p.id != created.id),
                "kind={kind} leaves collections out"
            );
        }

        let models = catalogue::models_for(&deps, &created.id, false, ModelCapability::Chat)
            .await
            .expect("the collection's models");
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, created.models[0].id);
        assert_eq!(models[0].name, "Everyday");
        assert!(
            catalogue::models_for(&deps, &created.id, false, ModelCapability::Embedding)
                .await
                .is_none()
        );

        let accepted = catalogue::validate_chat_model_override(
            &deps,
            &ModelOverride {
                provider: created.id.to_string(),
                model: created.models[0].id.clone(),
            },
        )
        .await
        .expect("a collection model is accepted");
        assert_eq!(accepted.0, created.id);
        assert!(
            catalogue::validate_chat_model_override(
                &deps,
                &ModelOverride {
                    provider: created.id.to_string(),
                    model: "m-deadbeef".into(),
                },
            )
            .await
            .is_err()
        );
    }
}
