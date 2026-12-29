//! Role model-limit checks for service writes.

use crate::{
    auth::Principal,
    config::provider::ProviderId,
    dependencies::VizierDependencies,
    model_access::{self, Allowed},
    schema::{AgentConfig, MODEL_NOT_ALLOWED, agent::AgentActivity},
    service::ServiceError,
};

/// The 403 a refused model write gets.
pub fn refusal(provider: &ProviderId, model: &str) -> ServiceError {
    ServiceError::Invalid {
        status: 403,
        message: format!("the model \"{provider}/{model}\" {MODEL_NOT_ALLOWED}"),
        code: Some("model_not_allowed".into()),
    }
}

/// The role an agent's own models are checked against: its owner's, or the person creating it.
pub async fn allowed_for_agent(
    deps: &VizierDependencies,
    existing: Option<&AgentConfig>,
    who: &Principal,
) -> Allowed {
    let looked = match existing {
        Some(config) => crate::model_access::for_agent(&deps.storage, config).await,
        None => crate::model_access::for_person(&deps.storage, &who.user_id).await,
    };
    match looked {
        Ok(allowed) => allowed,
        Err(e) => {
            tracing::warn!("could not read the role model limit; refusing: {e}");
            Allowed::Only(Vec::new())
        }
    }
}

pub fn check(allowed: &Allowed, provider: &ProviderId, model: &str) -> Result<(), ServiceError> {
    if allowed.permits(provider) {
        Ok(())
    } else {
        Err(refusal(provider, model))
    }
}

fn activity_model(config: &AgentConfig, activity: AgentActivity) -> Option<(ProviderId, String)> {
    config
        .activities
        .get(activity)
        .and_then(|setting| setting.model())
        .map(|(provider, model)| (provider.clone(), model.to_string()))
}

fn read_image_model(config: &AgentConfig) -> Option<(ProviderId, String)> {
    let settings = &config.tools.read_image.settings;
    settings
        .provider
        .clone()
        .zip(settings.model.clone().filter(|m| !m.trim().is_empty()))
}

/// Check only values that are new or changed from `existing`.
pub async fn check_agent_changes(
    deps: &VizierDependencies,
    existing: Option<&AgentConfig>,
    who: &Principal,
    config: &AgentConfig,
) -> Result<(), ServiceError> {
    let allowed = allowed_for_agent(deps, existing, who).await;
    let changed = |provider: &ProviderId, model: &str, was: Option<(ProviderId, String)>| {
        was.as_ref().is_none_or(|(old_p, old_m)| old_p != provider || old_m != model)
    };
    if existing.is_none_or(|e| e.provider != config.provider || e.model != config.model) {
        check(&allowed, &config.provider, &config.model)?;
    }
    for activity in AgentActivity::ALL {
        let now = activity_model(config, activity);
        let before = existing.and_then(|e| activity_model(e, activity));
        if let Some((provider, model)) = now
            && changed(&provider, &model, before)
            && (existing.is_some() || activity != AgentActivity::Chat)
        {
            check(&allowed, &provider, &model)?;
        }
    }
    if let Some((provider, model)) = read_image_model(config) {
        let before = existing.and_then(read_image_model);
        if changed(&provider, &model, before) {
            check(&allowed, &provider, &model)?;
        }
    }
    let image_gen = |config: &AgentConfig| -> Option<(ProviderId, String)> {
        if !config.tools.image_gen.enabled {
            return None;
        }
        let settings = &config.tools.image_gen.settings;
        if let Some(collection) = &settings.collection {
            return Some((collection.id.clone(), collection.model.clone()));
        }
        let provider = settings.provider.credentials()?;
        Some((
            provider,
            settings
                .model
                .clone()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or_else(|| settings.provider.default_model().to_string()),
        ))
    };
    if let Some((provider, model)) = image_gen(config) {
        let before = existing.and_then(image_gen);
        if changed(&provider, &model, before) {
            check(&allowed, &provider, &model)?;
        }
    }
    Ok(())
}

/// Check a trigger's triage model.
pub async fn check_trigger_model(
    deps: &VizierDependencies,
    config: &AgentConfig,
    provider: &str,
    model: &str,
) -> Result<(), ServiceError> {
    let provider = ProviderId::parse(provider)
        .map_err(|e| ServiceError::invalid(e.to_string()))?;
    let allowed = model_access::for_agent(&deps.storage, config)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!("could not read the role model limit; refusing: {e}");
            Allowed::Only(Vec::new())
        });
    check(&allowed, &provider, model)
}
