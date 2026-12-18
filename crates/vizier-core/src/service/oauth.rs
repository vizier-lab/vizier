//! The OAuth flow service: start a connection from a kind's declaration and complete the
//! provider's callback. No provider is named here.

use std::collections::HashMap;

use chrono::{DateTime, Local, TimeZone};

use crate::{
    dependencies::VizierDependencies,
    integrations::{
        access::{self, Caller},
        attention,
        oauth::{self, OAuthError},
    },
    schema::{
        AttentionReason, EventAction, EventDraft, Integration, Requester,
        oauth::OAuthPending,
    },
    service::ServiceError,
    storage::{
        agent::AgentStorage,
        integration::IntegrationStorage,
        oauth::OAuthStorage,
    },
};

/// How long a started sign-in stays valid.
pub const STATE_LIFETIME_SECS: i64 = 10 * 60;
pub const CALLBACK_PATH: &str = "/api/v1/integrations/oauth/callback";

#[derive(Debug, Clone)]
pub struct StartedOAuth {
    pub authorize_url: String,
    pub expires_at: DateTime<Local>,
}

/// What the public callback page should say. Never carries provider text or the query string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OAuthOutcome {
    Done { agent_id: String },
    Retry,
}

fn invalid(code: &'static str, message: &'static str) -> ServiceError {
    ServiceError::Invalid { status: 400, message: message.into(), code: Some(code.into()) }
}

fn is_loopback(base: &str) -> bool {
    url::Url::parse(base)
        .ok()
        .and_then(|url| url.host_str().map(str::to_string))
        .is_some_and(|host| host == "127.0.0.1" || host == "localhost")
}

/// Start a sign-in for one integration. The caller must be allowed to edit that integration.
pub async fn start(
    deps: &VizierDependencies,
    caller: Caller<'_>,
    agent_id: &str,
    integration_id: &str,
    redirect: Option<&str>,
    base_url: Option<&str>,
) -> Result<StartedOAuth, ServiceError> {
    let agent = deps
        .storage
        .get_agent(agent_id)
        .await
        .map_err(ServiceError::from)?
        .ok_or_else(|| ServiceError::NotFound("agent not found".into()))?;
    let integration = deps
        .storage
        .get_integration(integration_id)
        .await
        .map_err(ServiceError::from)?
        .ok_or_else(|| ServiceError::NotFound("integration not found".into()))?;
    if !integration.agents.iter().any(|a| a == agent_id) {
        return Err(ServiceError::NotFound("integration not found".into()));
    }
    let agents = HashMap::from([(agent_id.to_string(), agent)]);
    let access = access::integration_access(caller, &integration, &agents, |_| true);
    if !access.see {
        return Err(ServiceError::NotFound("integration not found".into()));
    }
    if !access.edit {
        return Err(ServiceError::Forbidden("you may not edit this integration".into()));
    }

    let kind = deps
        .integration_kinds
        .get(&integration.kind)
        .ok_or_else(|| invalid("oauth_not_declared", "this integration kind does not use OAuth"))?;
    let spec = kind
        .oauth()
        .ok_or_else(|| invalid("oauth_not_declared", "this integration kind does not use OAuth"))?;

    let redirect = redirect.unwrap_or("server");
    let base = match base_url.map(str::trim).filter(|b| !b.is_empty()) {
        Some(base) => {
            if redirect == "loopback" && !is_loopback(base) {
                return Err(invalid(
                    "loopback_not_allowed",
                    "loopback sign-in is only allowed when the base address is 127.0.0.1 or localhost",
                ));
            }
            base.trim_end_matches('/').to_string()
        }
        None => {
            return Err(invalid("base_url_required", "a public base URL is required"));
        }
    };
    if redirect != "server" && redirect != "loopback" {
        return Err(invalid("loopback_not_allowed", "unsupported redirect mode"));
    }

    let scopes = kind.scopes(&integration.settings);
    if scopes.is_empty() {
        return Err(invalid("no_scopes", "turn on at least one service first"));
    }

    let state = oauth::generate_state().map_err(|_| ServiceError::Internal("entropy failure".into()))?;
    let verifier =
        oauth::generate_pkce_verifier().map_err(|_| ServiceError::Internal("entropy failure".into()))?;
    let challenge = oauth::pkce_challenge(&verifier);
    let redirect_uri = format!("{base}{CALLBACK_PATH}");
    let authorize_url = oauth::authorize_url(
        &spec,
        &integration.settings,
        &redirect_uri,
        &state,
        &challenge,
        &scopes,
    )
    .map_err(|_| invalid("oauth_not_declared", "this integration kind does not use OAuth"))?;

    let now = crate::time::now();
    let created_at = now.timestamp_millis();
    let expires_ms = created_at + STATE_LIFETIME_SECS * 1000;
    let pending = OAuthPending {
        state_hash: oauth::hash_state(&state),
        integration_id: integration.id.clone(),
        agent_id: agent_id.to_string(),
        person: caller.user_id.to_string(),
        redirect_uri,
        code_verifier: verifier,
        created_at,
        expires_at: expires_ms,
        used_at: None,
    };
    deps.storage.insert(&pending).await.map_err(ServiceError::from)?;
    let expires_at = Local
        .timestamp_millis_opt(expires_ms)
        .single()
        .unwrap_or(now);
    Ok(StartedOAuth { authorize_url, expires_at })
}

/// Complete a callback. Unknown, used, expired or provider-refused signs all answer `Retry`
/// with the same page; nothing in the failure distinguishes them.
pub async fn complete(
    deps: &VizierDependencies,
    state: Option<&str>,
    code: Option<&str>,
    provider_error: Option<&str>,
) -> OAuthOutcome {
    let Some(state) = state.filter(|s| !s.is_empty()) else {
        return OAuthOutcome::Retry;
    };
    let now_ms = crate::time::now().timestamp_millis();
    let pending = match deps.storage.take(&oauth::hash_state(state), now_ms).await {
        Ok(Some(pending)) => pending,
        Ok(None) => return OAuthOutcome::Retry,
        Err(e) => {
            tracing::warn!("could not take the pending OAuth row: {e}");
            return OAuthOutcome::Retry;
        }
    };
    if provider_error.is_some() {
        tracing::debug!("OAuth provider refused sign-in");
        return OAuthOutcome::Retry;
    }
    let Some(code) = code.filter(|c| !c.is_empty()) else {
        return OAuthOutcome::Retry;
    };

    let Some(integration) = load_integration(deps, &pending.integration_id).await else {
        return OAuthOutcome::Retry;
    };
    let Some(kind) = deps.integration_kinds.get(&integration.kind) else {
        return OAuthOutcome::Retry;
    };
    let Some(spec) = kind.oauth() else {
        return OAuthOutcome::Retry;
    };

    let client = oauth::OAuthClient::new(deps.http.clone());
    let mut grant = match client
        .exchange(
            &spec,
            &integration.settings,
            &pending.redirect_uri,
            code,
            &pending.code_verifier,
        )
        .await
    {
        Ok(grant) => grant,
        Err(err) => {
            if matches!(&err, OAuthError::Rejected(code) if code == "invalid_client") {
                let _ = attention::set(deps, &integration.id, AttentionReason::ClientRejected).await;
            }
            tracing::debug!("OAuth code exchange refused: {err}");
            return OAuthOutcome::Retry;
        }
    };
    if let (Some(account_url), Some(access_token)) = (kind.account_url(), grant.access_token.as_deref())
        && let Ok(account) = client.fetch_account(account_url, access_token).await
    {
        grant.account = account;
    }
    if let (Some(stored), Some(fresh)) = (
        integration
            .settings
            .get("account")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|account| !account.is_empty()),
        grant.account.as_deref().map(str::trim).filter(|account| !account.is_empty()),
    )
        && !stored.eq_ignore_ascii_case(fresh)
    {
        let _ = attention::set(deps, &integration.id, AttentionReason::AccountMismatch).await;
        return OAuthOutcome::Retry;
    }
    let settings = match kind.merge_oauth_grant(&integration.settings, &grant) {
        Ok(settings) => settings,
        Err(OAuthError::Unusable) => return OAuthOutcome::Retry,
        Err(err) => {
            tracing::debug!("OAuth grant unusable: {err}");
            return OAuthOutcome::Retry;
        },
    };

    let mut updated = integration.clone();
    updated.settings = settings;
    updated.updated_at = crate::time::now();
    let draft = EventDraft::new(
        Requester::User(pending.person.clone()),
        EventAction::Edited,
    );
    if let Err(e) = deps.storage.save_integration(&updated, None, &[draft]).await {
        tracing::warn!("could not save the OAuth grant: {e}");
        return OAuthOutcome::Retry;
    }
    let _ = attention::clear(deps, &updated.id).await;
    if let (Some(token), Some(expires_in)) = (grant.access_token.as_deref(), grant.expires_in) {
        let fallback = if expires_in > 0 { expires_in } else { 300 };
        deps.token_cache.put(
            &updated.id,
            token,
            crate::time::now() + chrono::Duration::seconds(fallback),
        );
    } else if let Some(token) = grant.access_token.as_deref() {
        deps.token_cache.put(
            &updated.id,
            token,
            crate::time::now() + chrono::Duration::seconds(300),
        );
    }
    deps.notifications
        .integration_connected(
            &updated.id,
            &updated.name,
            updated.family,
            &updated.agents,
            crate::time::now(),
        )
        .await;
    crate::integrations::service::publish(&deps.transport, &updated, updated.agents.clone());
    OAuthOutcome::Done { agent_id: pending.agent_id }
}

async fn load_integration(deps: &VizierDependencies, id: &str) -> Option<Integration> {
    match deps.storage.get_integration(id).await {
        Ok(integration) => integration,
        Err(e) => {
            tracing::warn!("could not load an integration for the OAuth callback: {e}");
            None
        }
    }
}

/// After a settings save, a connected kind whose switches now ask for scopes outside the
/// granted set gets the durable `consent_required` mark.
pub async fn check_scope_escalation(
    deps: &VizierDependencies,
    integration: &Integration,
) -> Result<(), ServiceError> {
    let Some(kind) = deps.integration_kinds.get(&integration.kind) else {
        return Ok(());
    };
    if kind.oauth().is_none() || !kind.connected(&integration.settings) {
        return Ok(());
    }
    let granted: Vec<String> = integration
        .settings
        .get("granted_scopes")
        .and_then(serde_json::Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let needed = kind.scopes(&integration.settings);
    let missing = needed
        .iter()
        .any(|scope| !granted.iter().any(|have| have == scope));
    if missing {
        attention::set(deps, &integration.id, AttentionReason::ConsentRequired)
            .await
            .map_err(ServiceError::from)?;
    } else if integration.attention.as_deref() == Some(AttentionReason::ConsentRequired.as_str()) {
        attention::clear(deps, &integration.id)
            .await
            .map_err(ServiceError::from)?;
    }
    Ok(())
}
