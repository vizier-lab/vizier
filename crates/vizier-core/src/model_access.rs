//! What a role allows: every provider, or only the collections and providers it lists.

use anyhow::Result;

use crate::{
    config::provider::ProviderId,
    schema::{
        AgentConfig, StoppedWork, agent::AgentActivity,
    },
    storage::{
        VizierStorage,
        collection::CollectionStorage,
        trigger::TriggerStorage,
        user::{Role, UserStorage},
    },
};

/// What a role allows.
#[derive(Debug, Clone, PartialEq)]
pub enum Allowed {
    /// Every provider, including ones added later.
    Every,
    /// Only these collections and providers. An id that no longer exists stays in the list
    /// without effect.
    Only(Vec<ProviderId>),
}

impl Allowed {
    pub fn from_role(role: &Role) -> Self {
        if role.is_system {
            return Self::Every;
        }
        match &role.models {
            None => Self::Every,
            Some(list) => Self::Only(list.clone()),
        }
    }

    pub fn permits(&self, id: &ProviderId) -> bool {
        match self {
            Self::Every => true,
            Self::Only(list) => list.contains(id),
        }
    }
}

/// The limit for an agent's own work: its owner's role. An agent without an owner, or whose
/// owner's account is gone, is not limited. A storage error is returned, never treated as
/// allowed.
pub async fn for_agent(storage: &VizierStorage, config: &AgentConfig) -> Result<Allowed> {
    let Some(owner_id) = config.owner_id.as_deref() else {
        return Ok(Allowed::Every);
    };
    let Some(user) = storage.get_user_by_id(owner_id).await? else {
        return Ok(Allowed::Every);
    };
    let Some(role) = storage.get_role(&user.role_id).await? else {
        return Ok(Allowed::Every);
    };
    Ok(Allowed::from_role(&role))
}

/// The limit for a model a person chose (a chat override or a worker's principal). A storage
/// error is returned, never treated as allowed.
pub async fn for_person(storage: &VizierStorage, user_id: &str) -> Result<Allowed> {
    let Some(user) = storage.get_user_by_id(user_id).await? else {
        return Ok(Allowed::Every);
    };
    let Some(role) = storage.get_role(&user.role_id).await? else {
        return Ok(Allowed::Every);
    };
    Ok(Allowed::from_role(&role))
}

/// One model an agent's configuration uses, for `stopped_work` and the role check.
#[derive(Debug, Clone)]
pub struct ModelUse {
    pub work: String,
    pub provider: ProviderId,
    pub model: String,
}

/// Every model an agent's settings use: its chat and activities, `read_image`, and the triage
/// model of each trigger (`image_gen` is added by the image-generation feature).
pub async fn model_uses(
    storage: &VizierStorage,
    agent_id: &str,
    config: &AgentConfig,
) -> Vec<ModelUse> {
    let mut uses = Vec::new();
    for activity in AgentActivity::ALL {
        let choice = config.choice_for(activity);
        uses.push(ModelUse {
            work: match activity {
                AgentActivity::Chat => "chat",
                AgentActivity::Learning => "learning",
                AgentActivity::Scheduled => "scheduled",
                AgentActivity::Triggers => "triggers",
                AgentActivity::Review => "review",
            }
            .to_string(),
            provider: choice.provider,
            model: choice.model,
        });
    }
    let read_image = &config.tools.read_image.settings;
    if let (Some(provider), Some(model)) = (read_image.provider.clone(), read_image.model.clone())
        && !model.trim().is_empty()
    {
        uses.push(ModelUse {
            work: "read_image".into(),
            provider,
            model,
        });
    }
    if config.tools.image_gen.enabled {
        let settings = &config.tools.image_gen.settings;
        if let Some(collection) = &settings.collection {
            uses.push(ModelUse {
                work: "image_gen".into(),
                provider: collection.id.clone(),
                model: collection.model.clone(),
            });
        } else if let Some(provider) = settings.provider.credentials() {
            uses.push(ModelUse {
                work: "image_gen".into(),
                provider,
                model: settings
                    .model
                    .clone()
                    .filter(|m| !m.trim().is_empty())
                    .unwrap_or_else(|| settings.provider.default_model().to_string()),
            });
        }
    }
    for trigger in storage
        .list_triggers(Some(agent_id))
        .await
        .unwrap_or_default()
    {
        if let Some((provider, model)) = trigger.triage.as_ref().and_then(|t| t.model())
            && let Ok(provider) = ProviderId::parse(provider)
        {
            uses.push(ModelUse {
                work: "triage".into(),
                provider,
                model: model.to_string(),
            });
        }
    }
    uses
}

async fn collection_model_name(
    storage: &VizierStorage,
    provider: &ProviderId,
    model: &str,
) -> (String, bool) {
    if !provider.is_collection() {
        return (model.to_string(), true);
    }
    let collection = match storage.get_collection(provider).await {
        Ok(Some(collection)) => collection,
        _ => return (model.to_string(), false),
    };
    match collection.models.iter().find(|m| m.id == model) {
        Some(found) => (found.name.clone(), true),
        None => (model.to_string(), false),
    }
}

/// Which work of an agent cannot run, and why.
pub async fn stopped_work(
    storage: &VizierStorage,
    agent_id: &str,
    config: &AgentConfig,
) -> Vec<StoppedWork> {
    let allowed = for_agent(storage, config)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!("could not read the role model limit; refusing: {e}");
            Allowed::Only(Vec::new())
        });
    let mut out = Vec::new();
    for use_ in model_uses(storage, agent_id, config).await {
        let (name, exists) = collection_model_name(storage, &use_.provider, &use_.model).await;
        let reason = if !allowed.permits(&use_.provider) {
            Some("not_allowed")
        } else if !exists {
            Some("missing")
        } else {
            None
        };
        if let Some(reason) = reason {
            out.push(StoppedWork {
                work: use_.work,
                provider: use_.provider,
                model: use_.model,
                name,
                reason: reason.to_string(),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::{AuthMethod, Principal};
    use crate::config::VizierConfig;
    use crate::dependencies::VizierDependencies;
    use crate::schema::AgentConfig;
    use crate::storage::user::{Role, UserStorage};

    fn role(id: &str, is_system: bool, models: Option<Vec<ProviderId>>) -> Role {
        Role {
            role_id: id.into(),
            name: id.into(),
            permissions: vec![],
            is_system,
            created_at: crate::time::now(),
            models,
        }
    }

    #[test]
    fn system_roles_and_missing_lists_allow_every_provider() {
        let everyone = Allowed::from_role(&role("admin", true, Some(vec![])));
        assert_eq!(everyone, Allowed::Every);
        assert!(everyone.permits(&ProviderId::new_static("openai")));
        let none = Allowed::from_role(&role("member", false, None));
        assert!(none.permits(&ProviderId::new_static("anything")));
    }

    #[test]
    fn a_list_allows_only_its_providers_and_an_empty_list_allows_nothing() {
        let collection = ProviderId::parse("collection.12345678").unwrap();
        let allowed = Allowed::from_role(&role(
            "member",
            false,
            Some(vec![collection.clone(), ProviderId::OPENAI]),
        ));
        assert!(allowed.permits(&collection));
        assert!(allowed.permits(&ProviderId::OPENAI));
        assert!(!allowed.permits(&ProviderId::ANTHROPIC));
        // A deleted id stays in the list without allowing anything else.
        assert!(!allowed.permits(&ProviderId::parse("collection.deadbeef").unwrap()));
        let empty = Allowed::from_role(&role("member", false, Some(vec![])));
        assert_eq!(empty, Allowed::Only(vec![]));
        assert!(!empty.permits(&ProviderId::OPENAI));
    }

    async fn deps() -> (VizierDependencies, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let config = VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        };
        (VizierDependencies::new(config).await.unwrap(), dir)
    }

    #[tokio::test]
    async fn an_agent_follows_its_owners_role_and_has_no_limit_without_one() {
        let (deps, _dir) = deps().await;
        let _ = Principal {
            user_id: "x".into(),
            username: "x".into(),
            role: role("x", false, None),
            permissions: vec![],
            method: AuthMethod::Jwt,
        };
        let role = deps
            .storage
            .create_role("Member", vec![], false)
            .await
            .unwrap();
        deps.storage
            .update_role_models(&role.role_id, Some(vec![ProviderId::OPENAI]))
            .await
            .unwrap();
        let user = deps
            .storage
            .create_user("mia", "h", &role.role_id)
            .await
            .unwrap();

        let mut config: AgentConfig = crate::tests_support::agent_config("a");
        config.owner_id = Some(user.user_id.clone());
        let allowed = for_agent(&deps.storage, &config).await.unwrap();
        assert!(allowed.permits(&ProviderId::OPENAI));
        assert!(!allowed.permits(&ProviderId::ANTHROPIC));

        // The owner's account is gone: counts as no owner.
        deps.storage.delete_user(&user.user_id).await.unwrap();
        let allowed = for_agent(&deps.storage, &config).await.unwrap();
        assert_eq!(allowed, Allowed::Every);

        // An agent with no owner is not limited.
        config.owner_id = None;
        assert_eq!(for_agent(&deps.storage, &config).await.unwrap(), Allowed::Every);

        // A person's own choice follows their role.
        let allowed = for_person(&deps.storage, "unknown").await.unwrap();
        assert_eq!(allowed, Allowed::Every);
    }

    #[tokio::test]
    async fn a_system_role_always_allows_every_provider() {
        let (deps, _dir) = deps().await;
        let system = deps.storage.create_role("system", vec![], true).await.unwrap();
        deps.storage
            .update_role_models(&system.role_id, Some(vec![]))
            .await
            .unwrap();
        let user = deps
            .storage
            .create_user("root", "h", &system.role_id)
            .await
            .unwrap();
        let allowed = for_person(&deps.storage, &user.user_id).await.unwrap();
        assert_eq!(allowed, Allowed::Every);
    }

    #[tokio::test]
    async fn a_storage_error_refuses_rather_than_allowing() {
        let (deps, _dir) = deps().await;
        // Removing the user table leaves the lookup failing; the caller must refuse.
        deps.sql.lock().unwrap().execute_batch("DROP TABLE user").unwrap();
        let err = for_person(&deps.storage, "someone").await;
        assert!(err.is_err());
    }
}
