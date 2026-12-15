//! OAuth start and callback over HTTP: state single use, expiry, provider refusal, loopback and
//! caller permission all answer the contract's bodies and pages.

use std::sync::Arc;

use axum::{Router, body::Body, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;
use vizier_core::{
    config::VizierConfig,
    integrations::{
        kind::{
            AgentToolContext, Contribution, FieldType, IntegrationKind, KindField, KindListing,
            OAuthSpec,
        },
        oauth::{OAuthError, OAuthGrant},
    },
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{
        AgentConfig, EventAction, EventDraft, Integration, IntegrationFamily, Requester,
        oauth::OAuthPending,
    },
    storage::{agent::AgentStorage, integration::IntegrationStorage, oauth::OAuthStorage, user::UserStorage},
};

struct TestKind;

impl IntegrationKind for TestKind {
    fn id(&self) -> &'static str {
        "test_oauth"
    }

    fn family(&self) -> IntegrationFamily {
        IntegrationFamily::Addon
    }

    fn listing(&self) -> KindListing {
        KindListing {
            oauth: true,
            name: "Test OAuth",
            description: "Test",
            icon: "http",
            fields: vec![
                KindField::new("client_id", "Client id", FieldType::String).required(),
                KindField::new("client_secret", "Secret", FieldType::Secret).required(),
                KindField::new("refresh_token", "Refresh token", FieldType::Secret).generated(),
            ],
        }
    }

    fn validate(&self, _name: &str, _settings: &Value) -> Result<(), String> {
        Ok(())
    }

    fn oauth(&self) -> Option<OAuthSpec> {
        Some(OAuthSpec {
            authorize_url: "https://provider.example/authorize",
            token_url: "https://provider.example/token",
            client_id_field: "client_id",
            client_secret_field: "client_secret",
            refresh_token_field: "refresh_token",
            account_field: "account",
            granted_scopes_field: "granted_scopes",
            authorize_params: &[("access_type", "offline")],
        })
    }

    fn scopes(&self, _settings: &Value) -> Vec<&'static str> {
        vec!["scope.a"]
    }

    fn connected(&self, settings: &Value) -> bool {
        settings
            .get("refresh_token")
            .and_then(Value::as_str)
            .is_some_and(|t| !t.is_empty())
    }

    fn merge_oauth_grant(&self, settings: &Value, _grant: &OAuthGrant) -> Result<Value, OAuthError> {
        let _ = settings;
        Err(OAuthError::Unusable)
    }

    fn contribute(&self, _integration: &Integration, _ctx: &AgentToolContext) -> Contribution {
        Contribution::default()
    }
}

struct Env {
    router: Router,
    runtime: VizierRuntime,
    ana: String,
    bo: String,
    integration_id: String,
    _dir: tempfile::TempDir,
}

async fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.base_url = Some("https://vizier.example.com".into());
    config.channels.http.as_mut().unwrap().jwt_secret = "oauth-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions {
        config,
        addons: vec![Arc::new(TestKind)],
        ..Default::default()
    })
    .await
    .unwrap();
    let deps = runtime.deps().clone();
    let http = deps.config.channels.http.clone().unwrap();

    let owner_role = deps
        .storage
        .create_role(
            "owner",
            vec![
                "agents:view_all".into(),
                "agents:integrations".into(),
                "agents:share_conversations".into(),
            ],
            false,
        )
        .await
        .unwrap();
    let viewer_role = deps
        .storage
        .create_role("viewer", vec!["agents:view_all".into()], false)
        .await
        .unwrap();
    let ana = deps.storage.create_user("ana", "", &owner_role.role_id).await.unwrap();
    let bo = deps.storage.create_user("bo", "", &viewer_role.role_id).await.unwrap();

    let agent: AgentConfig = serde_json::from_value(json!({
        "name": "Helper", "owner_id": ana.user_id, "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
        "prompt_timeout": "1s", "heartbeat_interval": "1m"
    }))
    .unwrap();
    deps.storage.create_agent("helper", &agent).await.unwrap();

    let integration = Integration {
        id: "int-1".into(),
        kind: "test_oauth".into(),
        family: IntegrationFamily::Addon,
        name: "Test OAuth".into(),
        settings: json!({"client_id": "cid", "client_secret": "sec"}),
        enabled: true,
        attention: None,
        creator: None,
        agents: vec![],
        created_at: vizier_core::time::now(),
        updated_at: vizier_core::time::now(),
    };
    deps.storage
        .save_integration(
            &integration,
            Some("helper"),
            &[EventDraft::new(Requester::User("ana".into()), EventAction::Created)],
        )
        .await
        .unwrap();

    let ana_token = vizier_http::auth::AuthService::new(&http)
        .generate_token(&ana.user_id, "ana", owner_role.permissions.clone())
        .unwrap();
    let bo_token = vizier_http::auth::AuthService::new(&http)
        .generate_token(&bo.user_id, "bo", viewer_role.permissions.clone())
        .unwrap();
    Env {
        router: vizier_http::router(&runtime, &http),
        runtime,
        ana: format!("Bearer {ana_token}"),
        bo: format!("Bearer {bo_token}"),
        integration_id: "int-1".into(),
        _dir: dir,
    }
}

impl Env {
    async fn start(&self, auth: &str, body: Value) -> (u16, Value) {
        let request = Request::builder()
            .method("POST")
            .uri(format!(
                "/api/v1/agents/helper/integrations/{}/oauth/start",
                self.integration_id
            ))
            .header("authorization", auth)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let reply = self.router.clone().oneshot(request).await.unwrap();
        let status = reply.status().as_u16();
        let bytes = axum::body::to_bytes(reply.into_body(), 1 << 20).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    async fn callback(&self, query: &str) -> (u16, String, Option<String>) {
        let request = Request::builder()
            .method("GET")
            .uri(format!("/api/v1/integrations/oauth/callback?{query}"))
            .body(Body::empty())
            .unwrap();
        let reply = self.router.clone().oneshot(request).await.unwrap();
        let status = reply.status().as_u16();
        let cache = reply
            .headers()
            .get("cache-control")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let bytes = axum::body::to_bytes(reply.into_body(), 1 << 20).await.unwrap();
        (status, String::from_utf8_lossy(&bytes).into_owned(), cache)
    }
}

fn state_of(authorize_url: &str) -> String {
    url::Url::parse(authorize_url)
        .unwrap()
        .query_pairs()
        .find(|(k, _)| k == "state")
        .map(|(_, v)| v.into_owned())
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn start_builds_the_url_and_a_second_start_invalidates_the_first() {
    let e = env().await;
    let (status, first) = e.start(&e.ana, json!({"redirect": "server"})).await;
    assert_eq!(status, 200, "{first}");
    let first_url = first["data"]["authorize_url"].as_str().unwrap();
    let parsed = url::Url::parse(first_url).unwrap();
    let pairs: std::collections::HashMap<_, _> = parsed.query_pairs().into_owned().collect();
    assert_eq!(pairs["client_id"], "cid");
    assert_eq!(pairs["redirect_uri"], "https://vizier.example.com/api/v1/integrations/oauth/callback");
    assert_eq!(pairs["response_type"], "code");
    assert_eq!(pairs["scope"], "scope.a");
    assert_eq!(pairs["code_challenge_method"], "S256");
    assert_eq!(pairs["access_type"], "offline");
    let first_state = state_of(first_url);

    let (status, second) = e.start(&e.ana, json!({})).await;
    assert_eq!(status, 200, "{second}");
    let second_url = second["data"]["authorize_url"].as_str().unwrap();
    assert_ne!(state_of(second_url), first_state);

    let (status, page, cache) = e.callback(&format!("code=c&state={first_state}")).await;
    assert_eq!(status, 400);
    assert!(page.contains("This sign-in link is no longer valid."));
    assert_eq!(cache.as_deref(), Some("no-store"));
}

#[tokio::test(flavor = "multi_thread")]
async fn unknown_expired_and_refused_callbacks_share_the_same_page() {
    let e = env().await;
    let (status, unknown, _) = e.callback("code=c&state=not-a-real-state").await;
    assert_eq!(status, 400);
    assert!(unknown.contains("This sign-in link is no longer valid."));
    assert!(!unknown.contains("not-a-real-state"));

    // An expired pending row.
    let state = "expired-state-secret";
    e.runtime
        .deps()
        .storage
        .insert(&OAuthPending {
            state_hash: vizier_core::integrations::oauth::hash_state(state),
            integration_id: e.integration_id.clone(),
            agent_id: "helper".into(),
            person: "ana".into(),
            redirect_uri: "https://vizier.example.com/api/v1/integrations/oauth/callback".into(),
            code_verifier: "verifier".into(),
            created_at: 1,
            expires_at: 2,
            used_at: None,
        })
        .await
        .unwrap();
    let (status, expired, _) = e.callback(&format!("code=c&state={state}")).await;
    assert_eq!(status, 400);
    assert_eq!(expired, unknown);

    // access_denied consumes the row, sets no attention and stores nothing.
    let (status, started) = e.start(&e.ana, json!({"redirect": "server"})).await;
    assert_eq!(status, 200);
    let state = state_of(started["data"]["authorize_url"].as_str().unwrap());
    let (status, refused, _) = e.callback(&format!("error=access_denied&state={state}")).await;
    assert_eq!(status, 400);
    assert_eq!(refused, unknown);
    let (status, again, _) = e.callback(&format!("code=c&state={state}")).await;
    assert_eq!(status, 400);
    assert_eq!(again, unknown);
    let stored = e
        .runtime
        .deps()
        .storage
        .get_integration(&e.integration_id)
        .await
        .unwrap()
        .unwrap();
    assert!(stored.attention.is_none());
    assert!(stored.settings.get("refresh_token").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn permission_and_loopback_are_refused_as_contract_says() {
    let e = env().await;
    let (status, body) = e.start(&e.bo, json!({})).await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(body["data"]["error"], "forbidden");

    let (status, body) = e.start(&e.ana, json!({"redirect": "loopback"})).await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["data"]["error"], "loopback_not_allowed");

    let (status, body) = e.start(&e.ana, json!({"redirect": "server"})).await;
    assert_eq!(status, 200, "{body}");
}
