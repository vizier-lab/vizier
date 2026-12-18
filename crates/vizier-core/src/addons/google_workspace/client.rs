//! The Google API client: bearer auth, refresh on 401, bounded error mapping.

use std::time::Duration;

use reqwest::StatusCode;
use serde_json::Value;

use crate::{
    addons::google_workspace,
    dependencies::VizierDependencies,
    integrations::{
        attention,
        kind::IntegrationKind,
        oauth::{self, OAuthError},
    },
    schema::{AttentionReason, Integration},
    storage::integration::IntegrationStorage,
};

const TIMEOUT: Duration = Duration::from_secs(30);
const REFRESH_SKEW_SECS: i64 = 60;
const DEFAULT_EXPIRES_IN_SECS: i64 = 300;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoogleError {
    NotFound,
    NoPermission,
    RateLimited { retry_after_secs: u64 },
    NeedsAttention,
    Transient,
    Unsupported,
    TooLarge,
}

impl std::fmt::Display for GoogleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let sentence = match self {
            Self::NotFound => "The requested item was not found.",
            Self::NoPermission => "The connected account does not have permission for this.",
            Self::RateLimited { .. } => "Google rate-limited the request; wait and try again.",
            Self::NeedsAttention => "The Google connection needs attention; connect it again.",
            Self::Transient => "Google could not be reached; try again later.",
            Self::Unsupported => "This item type is not supported.",
            Self::TooLarge => "The file is too large to read.",
        };
        f.write_str(sentence)
    }
}

impl std::error::Error for GoogleError {}

#[derive(Clone)]
pub struct GoogleClient {
    deps: VizierDependencies,
    integration: Integration,
    api_base: String,
}

fn parse_retry_after(headers: &reqwest::header::HeaderMap) -> u64 {
    headers
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|secs| *secs > 0)
        .unwrap_or(60)
}

fn is_rate_limit_body(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    [
        "ratelimitexceeded",
        "userratelimitexceeded",
        "quotaexceeded",
        "quota exceeded",
        "rate limit exceeded",
        "too many requests",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

impl GoogleClient {
    /// A client for one integration, against Google's Gmail API (or the test stub when
    /// `VIZIER_GOOGLE_STUB` is set).
    pub fn new(deps: VizierDependencies, integration: Integration) -> Self {
        let api_base = google_workspace::api_base();
        Self { deps, integration, api_base }
    }

    /// The same client against an explicit API base, for local stubs.
    pub fn with_api_base(
        deps: VizierDependencies,
        integration: Integration,
        api_base: impl Into<String>,
    ) -> Self {
        Self {
            deps,
            integration,
            api_base: api_base.into().trim_end_matches('/').to_string(),
        }
    }

    pub fn integration(&self) -> &Integration {
        &self.integration
    }

    pub fn stored_account(&self) -> Option<&str> {
        self.integration
            .settings
            .get("account")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|account| !account.is_empty())
    }

    /// The profile's mailbox address differs from the stored one: the grant belongs elsewhere.
    pub async fn check_profile_account(&self, profile: &Value) -> Result<(), GoogleError> {
        let Some(email) = profile
            .get("emailAddress")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|email| !email.is_empty())
        else {
            return Ok(());
        };
        let Some(stored) = self.stored_account() else {
            return Ok(());
        };
        if stored.eq_ignore_ascii_case(email) {
            return Ok(());
        }
        self.mark(AttentionReason::AccountMismatch).await;
        Err(GoogleError::NeedsAttention)
    }

    async fn check_refreshed_account(&self, access_token: &str) {
        let Some(stored) = self.stored_account() else {
            return;
        };
        let Ok(kind) = self.kind() else {
            return;
        };
        let Some(account_url) = kind.account_url() else {
            return;
        };
        let Ok(Some(email)) =
            oauth::fetch_account(&self.deps.http, account_url, access_token).await
        else {
            return;
        };
        if !stored.eq_ignore_ascii_case(email.trim()) {
            self.mark(AttentionReason::AccountMismatch).await;
        }
    }

    fn kind(&self) -> Result<std::sync::Arc<dyn IntegrationKind>, GoogleError> {
        self.deps
            .integration_kinds
            .get(&self.integration.kind)
            .ok_or(GoogleError::Unsupported)
    }

    /// A usable access token: from memory when still fresh, else refreshed from the stored
    /// refresh token. A refused grant marks the integration and returns `NeedsAttention`.
    pub async fn access_token(&self) -> Result<String, GoogleError> {
        let now = crate::time::now();
        if let Some(cached) = self.deps.token_cache.get(&self.integration.id)
            && cached.fresh(now, chrono::Duration::seconds(REFRESH_SKEW_SECS))
        {
            return Ok(cached.token);
        }
        let kind = self.kind()?;
        let spec = kind.oauth().ok_or(GoogleError::Unsupported)?;
        let Some(refresh_token) = self
            .integration
            .settings
            .get(spec.refresh_token_field)
            .and_then(Value::as_str)
            .filter(|token| !token.trim().is_empty())
        else {
            self.mark(AttentionReason::InvalidGrant).await;
            return Err(GoogleError::NeedsAttention);
        };
        match oauth::refresh(&self.deps.http, &spec, &self.integration.settings, refresh_token).await
        {
            Ok(grant) => {
                let Some(access_token) = grant.access_token else {
                    return Err(GoogleError::Transient);
                };
                let expires_in = grant.expires_in.unwrap_or(DEFAULT_EXPIRES_IN_SECS).max(1);
                self.deps.token_cache.put(
                    &self.integration.id,
                    access_token.clone(),
                    now + chrono::Duration::seconds(expires_in),
                );
                if let Some(scope) = grant.scope {
                    self.update_granted_scopes(&spec.granted_scopes_field, &scope).await;
                }
                self.check_refreshed_account(&access_token).await;
                if self.deps.token_cache.get(&self.integration.id).is_none() {
                    return Err(GoogleError::NeedsAttention);
                }
                Ok(access_token)
            }
            Err(OAuthError::InvalidGrant) => {
                self.mark(AttentionReason::InvalidGrant).await;
                Err(GoogleError::NeedsAttention)
            }
            Err(OAuthError::Rejected(code)) => {
                let reason = if code == "invalid_client" {
                    AttentionReason::ClientRejected
                } else {
                    AttentionReason::InvalidGrant
                };
                self.mark(reason).await;
                Err(GoogleError::NeedsAttention)
            }
            Err(OAuthError::Transient) => Err(GoogleError::Transient),
            Err(OAuthError::Unusable) => {
                self.mark(AttentionReason::InvalidGrant).await;
                Err(GoogleError::NeedsAttention)
            }
        }
    }

    async fn mark(&self, reason: AttentionReason) {
        self.deps.token_cache.drop(&self.integration.id);
        if let Err(e) = attention::set(&self.deps, &self.integration.id, reason).await {
            tracing::warn!("could not mark the integration as needing attention: {e}");
        }
    }

    async fn update_granted_scopes(&self, field: &str, scope: &str) {
        let granted: Vec<String> = scope.split_whitespace().map(str::to_string).collect();
        let Ok(Some(mut current)) = self.deps.storage.get_integration(&self.integration.id).await
        else {
            return;
        };
        let existing: Vec<String> = current
            .settings
            .get(field)
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        if existing != granted
            && let Some(map) = current.settings.as_object_mut()
        {
            map.insert(field.to_string(), serde_json::json!(granted));
            current.updated_at = crate::time::now();
            if let Err(e) = self.deps.storage.save_integration(&current, None, &[]).await {
                tracing::warn!("could not save refreshed granted scopes: {e}");
            }
        }
    }

    async fn send_once(
        &self,
        base: &str,
        method: reqwest::Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&Value>,
        token: &str,
    ) -> Result<reqwest::Response, GoogleError> {
        let url = format!("{}{}", base.trim_end_matches('/'), path);
        let mut request = self
            .deps
            .http
            .request(method, url)
            .timeout(TIMEOUT)
            .bearer_auth(token);
        if !query.is_empty() {
            request = request.query(query);
        }
        if let Some(body) = body {
            request = request.json(body);
        }
        request.send().await.map_err(|_| GoogleError::Transient)
    }

    fn map_error(status: StatusCode, retry_after: u64, body: &str) -> GoogleError {
        match status {
            StatusCode::NOT_FOUND | StatusCode::GONE => GoogleError::NotFound,
            StatusCode::UNAUTHORIZED => GoogleError::NeedsAttention,
            StatusCode::TOO_MANY_REQUESTS => {
                GoogleError::RateLimited { retry_after_secs: retry_after }
            }
            StatusCode::FORBIDDEN => {
                if is_rate_limit_body(body) {
                    GoogleError::RateLimited { retry_after_secs: retry_after }
                } else {
                    GoogleError::NoPermission
                }
            }
            other if other.is_server_error() => GoogleError::Transient,
            StatusCode::BAD_REQUEST => GoogleError::Unsupported,
            _ => GoogleError::NoPermission,
        }
    }

    async fn map_response(response: reqwest::Response) -> Result<Value, GoogleError> {
        let status = response.status();
        let retry_after = parse_retry_after(response.headers());
        let body = response.text().await.unwrap_or_default();
        if status.is_success() {
            if body.trim().is_empty() {
                return Ok(Value::Null);
            }
            return serde_json::from_str(&body).map_err(|_| GoogleError::Transient);
        }
        Err(Self::map_error(status, retry_after, &body))
    }

    async fn send_with_retry(
        &self,
        base: &str,
        method: reqwest::Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<reqwest::Response, GoogleError> {
        let token = self.access_token().await?;
        let response = self
            .send_once(base, method.clone(), path, query, body, &token)
            .await?;
        if response.status() != StatusCode::UNAUTHORIZED {
            return Ok(response);
        }
        // One refresh and one retry; a 401 after a successful refresh means the grant is gone.
        self.deps.token_cache.drop(&self.integration.id);
        let token = self.access_token().await?;
        let response = self
            .send_once(base, method, path, query, body, &token)
            .await?;
        if response.status() == StatusCode::UNAUTHORIZED {
            self.mark(AttentionReason::InvalidGrant).await;
            return Err(GoogleError::NeedsAttention);
        }
        Ok(response)
    }

    async fn request_at(
        &self,
        base: &str,
        method: reqwest::Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<Value, GoogleError> {
        let response = self
            .send_with_retry(base, method, path, query, body)
            .await?;
        Self::map_response(response).await
    }

    async fn request_bytes_at(
        &self,
        base: &str,
        path: &str,
        query: &[(&str, &str)],
        max_bytes: usize,
    ) -> Result<Vec<u8>, GoogleError> {
        let response = self
            .send_with_retry(base, reqwest::Method::GET, path, query, None)
            .await?;
        let status = response.status();
        if !status.is_success() {
            let retry_after = parse_retry_after(response.headers());
            let body = response.text().await.unwrap_or_default();
            return Err(Self::map_error(status, retry_after, &body));
        }
        if response
            .content_length()
            .is_some_and(|length| length > max_bytes as u64)
        {
            return Err(GoogleError::TooLarge);
        }
        let bytes = response.bytes().await.map_err(|_| GoogleError::Transient)?;
        if bytes.len() > max_bytes {
            return Err(GoogleError::TooLarge);
        }
        Ok(bytes.to_vec())
    }

    async fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<Value, GoogleError> {
        let base = self.api_base.clone();
        self.request_at(&base, method, path, query, body).await
    }

    pub async fn get_json(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<Value, GoogleError> {
        self.request(reqwest::Method::GET, path, query, None).await
    }

    pub async fn post_json(&self, path: &str, body: &Value) -> Result<Value, GoogleError> {
        self.request(reqwest::Method::POST, path, &[], Some(body)).await
    }

    /// JSON GET against one of Google's other API roots (Calendar, Drive, Sheets).
    pub async fn get_json_at(
        &self,
        base: &str,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<Value, GoogleError> {
        self.request_at(base, reqwest::Method::GET, path, query, None)
            .await
    }

    /// JSON POST against one of Google's other API roots.
    pub async fn post_json_at(
        &self,
        base: &str,
        path: &str,
        body: &Value,
    ) -> Result<Value, GoogleError> {
        self.request_at(base, reqwest::Method::POST, path, &[], Some(body))
            .await
    }

    /// Raw bytes GET (exports and downloads), bounded before the body is kept.
    pub async fn get_bytes_at(
        &self,
        base: &str,
        path: &str,
        query: &[(&str, &str)],
        max_bytes: usize,
    ) -> Result<Vec<u8>, GoogleError> {
        self.request_bytes_at(base, path, query, max_bytes).await
    }

    async fn pubsub_post(&self, path: &str, body: &Value) -> Result<Value, GoogleError> {
        let base = google_workspace::pubsub_base();
        self.request_at(&base, reqwest::Method::POST, path, &[], Some(body))
            .await
    }

    /// Pull up to ten Pub/Sub messages from a subscription.
    pub async fn pubsub_pull(&self, subscription: &str) -> Result<Value, GoogleError> {
        let subscription = subscription.trim().trim_start_matches('/');
        let path = format!("/{subscription}:pull");
        self.pubsub_post(&path, &serde_json::json!({ "maxMessages": 10 })).await
    }

    /// Acknowledge delivered messages after their admissions returned.
    pub async fn pubsub_acknowledge(
        &self,
        subscription: &str,
        ack_ids: &[String],
    ) -> Result<(), GoogleError> {
        if ack_ids.is_empty() {
            return Ok(());
        }
        let subscription = subscription.trim().trim_start_matches('/');
        let path = format!("/{subscription}:acknowledge");
        self.pubsub_post(&path, &serde_json::json!({ "ackIds": ack_ids }))
            .await
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::{
        Router,
        extract::State,
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        routing::{get, post},
    };
    use serde_json::json;

    use super::*;
    use crate::{
        config::VizierConfig,
        schema::{EventAction, EventDraft, IntegrationFamily, Requester},
        storage::agent::AgentStorage,
    };

    #[derive(Clone, Default)]
    struct Stub {
        refresh_fail: bool,
        api_calls: Arc<Mutex<Vec<Option<String>>>>,
        expire_immediately: bool,
    }

    async fn token(State(stub): State<Stub>) -> impl IntoResponse {
        if stub.refresh_fail {
            return (
                StatusCode::BAD_REQUEST,
                axum::Json(json!({"error": "invalid_grant"})),
            )
                .into_response();
        }
        axum::Json(json!({
            "access_token": "fresh-access-token",
            "expires_in": if stub.expire_immediately { 0 } else { 3600 },
            "scope": "https://www.googleapis.com/auth/gmail.readonly https://www.googleapis.com/auth/gmail.compose",
            "token_type": "Bearer",
        }))
        .into_response()
    }

    async fn api(State(stub): State<Stub>, headers: HeaderMap) -> impl IntoResponse {
        let auth = headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        stub.api_calls.lock().unwrap().push(auth.clone());
        if auth.as_deref() == Some("Bearer stale-token") {
            return (StatusCode::UNAUTHORIZED, "{}").into_response();
        }
        if auth.as_deref() == Some("Bearer rate-limited") {
            return (
                StatusCode::FORBIDDEN,
                axum::Json(json!({"error": {"message": "User rate limit exceeded"}})),
            )
                .into_response();
        }
        axum::Json(json!({"ok": true})).into_response()
    }

    async fn stub(refresh_fail: bool, expire_immediately: bool) -> (String, Stub) {
        let stub = Stub { refresh_fail, expire_immediately, ..Default::default() };
        let app = Router::new()
            .route("/token", post(token))
            .route("/gmail/v1/check", get(api))
            .with_state(stub.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (url, stub)
    }

    async fn setup(base: &str, refresh_token: Option<&str>) -> (VizierDependencies, Integration, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let config = VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        };
        let deps = VizierDependencies::new(config).await.unwrap();
        let mut settings = json!({
            "client_id": "cid",
            "client_secret": "csecret",
            "gmail": true,
            "calendar": false,
            "drive": false,
        });
        if let Some(token) = refresh_token {
            settings["refresh_token"] = json!(token);
        }
        let integration = Integration {
            id: "g1".into(),
            kind: "google_workspace".into(),
            family: IntegrationFamily::Addon,
            name: "Google Workspace".into(),
            settings,
            enabled: true,
            attention: None,
            creator: None,
            agents: vec![],
            created_at: crate::time::now(),
            updated_at: crate::time::now(),
        };
        deps.storage
            .save_integration(
                &integration,
                Some("a1"),
                &[EventDraft::new(Requester::User("p".into()), EventAction::Created)],
            )
            .await
            .unwrap();
        let _ = base;
        (deps, integration, dir)
    }

    #[tokio::test]
    async fn a_401_triggers_one_refresh_and_one_retry() {
        let _guard = crate::tests_support::env_lock();
        let (base, stub) = stub(false, false).await;
        unsafe { std::env::set_var(google_workspace::STUB_ENV, &base); }
        let (deps, integration, _dir) = setup(&base, Some("refresh-token-secret")).await;
        deps.token_cache.put("g1", "stale-token", crate::time::now() + chrono::Duration::seconds(300));
        let client = GoogleClient::with_api_base(deps.clone(), integration, format!("{base}/gmail/v1"));
        assert_eq!(client.get_json("/check", &[]).await.unwrap(), json!({"ok": true}));
        let calls = stub.api_calls.lock().unwrap().clone();
        assert_eq!(
            calls,
            vec![
                Some("Bearer stale-token".to_string()),
                Some("Bearer fresh-access-token".to_string())
            ]
        );
        unsafe { std::env::remove_var(google_workspace::STUB_ENV); }
    }

    #[tokio::test]
    async fn a_refused_grant_needs_attention_and_marks_the_integration() {
        let _guard = crate::tests_support::env_lock();
        let (base, _stub) = stub(true, false).await;
        unsafe { std::env::set_var(google_workspace::STUB_ENV, &base); }
        let (deps, integration, _dir) = setup(&base, Some("dead-refresh-token")).await;
        let client = GoogleClient::with_api_base(deps.clone(), integration, format!("{base}/gmail/v1"));
        assert_eq!(client.get_json("/check", &[]).await, Err(GoogleError::NeedsAttention));
        let stored = deps.storage.get_integration("g1").await.unwrap().unwrap();
        assert_eq!(stored.attention.as_deref(), Some("invalid_grant"));
        unsafe { std::env::remove_var(google_workspace::STUB_ENV); }
    }

    #[tokio::test]
    async fn a_403_quota_is_rate_limited_and_sets_no_attention() {
        let _guard = crate::tests_support::env_lock();
        let (base, _stub) = stub(false, false).await;
        unsafe { std::env::set_var(google_workspace::STUB_ENV, &base); }
        let (deps, integration, _dir) = setup(&base, Some("refresh-token-secret")).await;
        deps.token_cache.put("g1", "rate-limited", crate::time::now() + chrono::Duration::seconds(300));
        let client = GoogleClient::with_api_base(deps.clone(), integration, format!("{base}/gmail/v1"));
        assert_eq!(
            client.get_json("/check", &[]).await,
            Err(GoogleError::RateLimited { retry_after_secs: 60 })
        );
        let stored = deps.storage.get_integration("g1").await.unwrap().unwrap();
        assert!(stored.attention.is_none());
        unsafe { std::env::remove_var(google_workspace::STUB_ENV); }
    }

    #[derive(Clone, Default)]
    struct MatrixStub {
        status: Arc<Mutex<u16>>,
        body: Arc<Mutex<String>>,
        retry_after: Arc<Mutex<Option<String>>>,
        email: Arc<Mutex<Option<String>>>,
        token_error: Arc<Mutex<Option<String>>>,
    }

    async fn matrix_token(State(stub): State<MatrixStub>) -> impl IntoResponse {
        if let Some(code) = stub.token_error.lock().unwrap().clone() {
            return (
                StatusCode::BAD_REQUEST,
                axum::Json(json!({"error": code, "error_description": "provider text that must not be echoed"})),
            )
                .into_response();
        }
        axum::Json(json!({
            "access_token": "matrix-fresh-token",
            "expires_in": 3600,
            "token_type": "Bearer"
        }))
        .into_response()
    }

    async fn matrix_userinfo(State(stub): State<MatrixStub>) -> impl IntoResponse {
        match stub.email.lock().unwrap().clone() {
            Some(email) => axum::Json(json!({"email": email})).into_response(),
            None => StatusCode::NOT_FOUND.into_response(),
        }
    }

    async fn matrix_api(State(stub): State<MatrixStub>) -> axum::response::Response {
        let code = *stub.status.lock().unwrap();
        let body = stub.body.lock().unwrap().clone();
        let mut builder = axum::response::Response::builder()
            .status(StatusCode::from_u16(code).unwrap())
            .header("content-type", "application/json");
        if let Some(retry) = stub.retry_after.lock().unwrap().clone() {
            builder = builder.header("retry-after", retry);
        }
        builder.body(axum::body::Body::from(body)).unwrap()
    }

    async fn matrix_setup() -> (VizierDependencies, Integration, String, MatrixStub, tempfile::TempDir) {
        let stub = MatrixStub {
            status: Arc::new(Mutex::new(200)),
            body: Arc::new(Mutex::new("{}".into())),
            ..Default::default()
        };
        let app = Router::new()
            .route("/token", post(matrix_token))
            .route("/userinfo", get(matrix_userinfo))
            .route("/gmail/v1/status", get(matrix_api))
            .with_state(stub.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        unsafe { std::env::set_var(google_workspace::STUB_ENV, &base); }
        let dir = tempfile::tempdir().unwrap();
        let config = VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        };
        let deps = VizierDependencies::new(config).await.unwrap();
        deps.storage
            .create_agent("a1", &crate::tests_support::agent_config("a1"))
            .await
            .unwrap();
        let integration = Integration {
            id: "g1".into(),
            kind: "google_workspace".into(),
            family: IntegrationFamily::Addon,
            name: "Google Workspace".into(),
            settings: json!({
                "client_id": "cid",
                "client_secret": "csecret",
                "refresh_token": "refresh-secret",
                "account": "person@example.com",
                "gmail": true,
                "calendar": false,
                "drive": false
            }),
            enabled: true,
            attention: None,
            creator: None,
            agents: vec![],
            created_at: crate::time::now(),
            updated_at: crate::time::now(),
        };
        deps.storage
            .save_integration(&integration, Some("a1"), &[])
            .await
            .unwrap();
        deps.token_cache.put("g1", "tok", crate::time::now() + chrono::Duration::seconds(300));
        (deps, integration, base, stub, dir)
    }

    fn notification_summaries(deps: &VizierDependencies) -> Vec<String> {
        let conn = deps.sql.lock().unwrap();
        let mut stmt = conn.prepare("SELECT summary FROM notification ORDER BY id").unwrap();
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .map(|row| row.unwrap())
            .collect();
        rows
    }

    #[tokio::test]
    async fn the_failure_table_maps_each_status_and_body_without_attention() {
        let _guard = crate::tests_support::env_lock();
        let (deps, integration, base, stub, _dir) = matrix_setup().await;
        let client = GoogleClient::with_api_base(deps.clone(), integration, format!("{base}/gmail/v1"));
        let cases: Vec<(u16, &str, Option<u64>, GoogleError)> = vec![
            (403, r#"{"error":{"message":"User rate limit exceeded"}}"#, None, GoogleError::RateLimited { retry_after_secs: 60 }),
            (403, r#"{"error":{"message":"Quota exceeded for quota metric"}}"#, None, GoogleError::RateLimited { retry_after_secs: 60 }),
            (403, r#"{"error":{"message":"Forbidden"}}"#, None, GoogleError::NoPermission),
            (429, r#"{}"#, Some(42), GoogleError::RateLimited { retry_after_secs: 42 }),
            (500, r#"{}"#, None, GoogleError::Transient),
            (503, r#"{"error":"unavailable"}"#, None, GoogleError::Transient),
            (400, r#"{"error":"badRequest"}"#, None, GoogleError::Unsupported),
            (404, r#"{}"#, None, GoogleError::NotFound),
        ];
        for (status, body, retry, expected) in cases {
            *stub.status.lock().unwrap() = status;
            *stub.body.lock().unwrap() = body.to_string();
            *stub.retry_after.lock().unwrap() = retry.map(|n| n.to_string());
            assert_eq!(
                client.get_json("/status", &[]).await,
                Err(expected.clone()),
                "{status} {body}"
            );
            let stored = deps.storage.get_integration("g1").await.unwrap().unwrap();
            assert!(stored.attention.is_none(), "{status} {body} is transient, not attention");
        }
        // A refused connection/timeout maps to transient without attention.
        let offline = GoogleClient::with_api_base(
            deps.clone(),
            deps.storage.get_integration("g1").await.unwrap().unwrap(),
            "http://127.0.0.1:1/gmail/v1",
        );
        assert_eq!(offline.get_json("/status", &[]).await, Err(GoogleError::Transient));
        assert!(deps.storage.get_integration("g1").await.unwrap().unwrap().attention.is_none());
        unsafe { std::env::remove_var(google_workspace::STUB_ENV); }
    }

    #[tokio::test]
    async fn invalid_grant_and_401_after_refresh_set_attention_and_notify_once() {
        let _guard = crate::tests_support::env_lock();
        let (deps, integration, base, stub, _dir) = matrix_setup().await;
        let client = GoogleClient::with_api_base(deps.clone(), integration.clone(), format!("{base}/gmail/v1"));
        // A 401 after a successful refresh is a dead grant, not a blip.
        *stub.status.lock().unwrap() = 401;
        for _ in 0..2 {
            deps.token_cache.put("g1", "tok", crate::time::now() + chrono::Duration::seconds(300));
            assert_eq!(client.get_json("/status", &[]).await, Err(GoogleError::NeedsAttention));
        }
        let stored = deps.storage.get_integration("g1").await.unwrap().unwrap();
        assert_eq!(stored.attention.as_deref(), Some("invalid_grant"));
        let summaries = notification_summaries(&deps);
        assert_eq!(summaries.len(), 1, "{summaries:?}");
        assert!(summaries[0].contains("Google Workspace"), "{summaries:?}");
        assert!(summaries[0].contains("Sign in to Google again"), "{summaries:?}");

        // invalid_grant on refresh, called again: still one notification.
        crate::integrations::attention::clear(&deps, "g1").await.unwrap();
        let before_second = notification_summaries(&deps).len();
        *stub.status.lock().unwrap() = 200;
        *stub.token_error.lock().unwrap() = Some("invalid_grant".into());
        deps.token_cache.drop("g1");
        for _ in 0..2 {
            assert_eq!(client.get_json("/status", &[]).await, Err(GoogleError::NeedsAttention));
        }
        let stored = deps.storage.get_integration("g1").await.unwrap().unwrap();
        assert_eq!(stored.attention.as_deref(), Some("invalid_grant"));
        let summaries = notification_summaries(&deps);
        assert_eq!(summaries.len(), before_second + 1, "{summaries:?}");
        unsafe { std::env::remove_var(google_workspace::STUB_ENV); }
    }

    #[tokio::test]
    async fn a_bad_client_and_an_account_mismatch_map_to_their_reasons_with_fixed_text() {
        let _guard = crate::tests_support::env_lock();
        let (deps, integration, base, stub, _dir) = matrix_setup().await;
        let client = GoogleClient::with_api_base(deps.clone(), integration, format!("{base}/gmail/v1"));

        *stub.token_error.lock().unwrap() = Some("invalid_client".into());
        deps.token_cache.drop("g1");
        assert_eq!(client.get_json("/status", &[]).await, Err(GoogleError::NeedsAttention));
        let stored = deps.storage.get_integration("g1").await.unwrap().unwrap();
        assert_eq!(stored.attention.as_deref(), Some("client_rejected"));
        let summaries = notification_summaries(&deps);
        assert_eq!(summaries.len(), 1);
        assert!(summaries[0].contains("Google refused the OAuth client id or secret"), "{summaries:?}");
        assert!(!summaries[0].contains("invalid_client"), "{summaries:?}");
        assert!(!summaries[0].contains("provider text that must not be echoed"), "{summaries:?}");

        // Reconnect-like state, then a profile address that differs from the stored one.
        crate::integrations::attention::clear(&deps, "g1").await.unwrap();
        *stub.token_error.lock().unwrap() = None;
        *stub.email.lock().unwrap() = Some("other@example.com".into());
        deps.token_cache.drop("g1");
        assert_eq!(client.get_json("/status", &[]).await, Err(GoogleError::NeedsAttention));
        let stored = deps.storage.get_integration("g1").await.unwrap().unwrap();
        assert_eq!(stored.attention.as_deref(), Some("account_mismatch"));
        let summaries = notification_summaries(&deps);
        assert!(summaries.iter().any(|s| s.contains("The Google account no longer matches the connected account")), "{summaries:?}");
        assert!(summaries.iter().all(|s| !s.contains("other@example.com")), "{summaries:?}");
        unsafe { std::env::remove_var(google_workspace::STUB_ENV); }
    }
}
