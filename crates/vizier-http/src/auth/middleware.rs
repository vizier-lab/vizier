use axum::{
    extract::{Request, State},
    http::{HeaderMap, StatusCode, header::AUTHORIZATION, Uri},
    middleware::Next,
    response::Response,
};

use crate::{auth::{AuthMethod, AuthService, Principal}, state::{AuthMode, HTTPState}};
use vizier_core::{
    config::HTTPChannelConfig,
    storage::{VizierStorage, user::{Role, User, UserStorage}},
    utils::rate_limit::RateLimiter,
};

/// When the bearer token that authenticated a request expires, as Unix seconds. Present only
/// for a token (an API key or the desktop principal does not expire this way). A handler that
/// keeps a connection open ends it at this moment, so a signed-out session cannot keep
/// receiving.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenExpiry(pub u64);

impl TokenExpiry {
    /// A credential that does not expire this way (an API key, the desktop principal).
    pub const NEVER: Self = Self(u64::MAX);

    /// How long from `now_secs` until it expires; `None` when it never does.
    pub fn remaining(self, now_secs: u64) -> Option<std::time::Duration> {
        (self != Self::NEVER)
            .then(|| std::time::Duration::from_secs(self.0.saturating_sub(now_secs)))
    }
}

#[derive(Debug, Clone)]
pub enum AuthError {
    MissingCredentials,
    InvalidCredentials,
    InvalidToken,
    Forbidden,
    InternalError,
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthError::MissingCredentials => write!(f, "Missing authentication credentials"),
            AuthError::InvalidCredentials => write!(f, "Invalid authentication credentials"),
            AuthError::InvalidToken => write!(f, "Invalid or expired token"),
            AuthError::Forbidden => write!(f, "Forbidden: insufficient permissions"),
            AuthError::InternalError => write!(f, "Internal authentication error"),
        }
    }
}

impl std::error::Error for AuthError {}

impl axum::response::IntoResponse for AuthError {
    fn into_response(self) -> axum::response::Response {
        let (status, message) = match self {
            AuthError::MissingCredentials => (StatusCode::UNAUTHORIZED, "Missing authentication credentials"),
            AuthError::InvalidCredentials => (StatusCode::UNAUTHORIZED, "Invalid authentication credentials"),
            AuthError::InvalidToken => (StatusCode::UNAUTHORIZED, "Invalid or expired token"),
            AuthError::Forbidden => (StatusCode::FORBIDDEN, "Forbidden: insufficient permissions"),
            AuthError::InternalError => (StatusCode::INTERNAL_SERVER_ERROR, "Internal authentication error"),
        };

        let body = axum::Json(serde_json::json!({
            "status": status.as_u16(),
            "message": message,
            "data": null
        }));

        (status, body).into_response()
    }
}

/// Whether a **scoped** API key may make this request.
///
/// A scoped key acts as its owner, so every agent and permission check reads the owner's role
/// exactly as for an unscoped key. What the scope limits is *where* the key may go: a key scoped to
/// `live_voice` reaches the chat socket and nothing else, and once there it may send live voice
/// frames only (`TopicConnection::handle_inbound`). A key whose scope names nothing this release
/// knows reaches nothing. This is the one place the rule is decided.
pub fn scoped_key_may_reach(capabilities: &[String], path: &str) -> bool {
    capabilities
        .iter()
        .any(|c| c == vizier_core::service::api_keys::CAPABILITY_LIVE_VOICE)
        && is_chat_socket(path)
}

/// `/api/v1/agents/{agent}/channel/{channel}/topic/{topic}/chat`, the topic socket.
fn is_chat_socket(path: &str) -> bool {
    let parts: Vec<&str> = path.trim_end_matches('/').split('/').collect();
    matches!(
        parts.as_slice(),
        ["", "api", "v1", "agents", agent, "channel", channel, "topic", topic, "chat"]
            if [agent, channel, topic].iter().all(|part| !part.is_empty())
    )
}

async fn resolve_user(storage: &VizierStorage, user_id: &str) -> Result<(User, Role), AuthError> {
    let user = storage
        .get_user_by_id(user_id)
        .await
        .map_err(|_| AuthError::InternalError)?
        .ok_or(AuthError::InvalidCredentials)?;

    let role = storage
        .get_role(&user.role_id)
        .await
        .map_err(|_| AuthError::InternalError)?
        .ok_or(AuthError::InternalError)?;

    Ok((user, role))
}

/// The one person the desktop app signed in as, with role and permissions re-read.
async fn desktop_principal(state: &HTTPState, user_id: &str) -> Result<Principal, AuthError> {
    let (user, role) = resolve_user(&state.storage, user_id).await?;
    Ok(Principal {
        user_id: user.user_id,
        username: user.username,
        permissions: role.permissions.clone(),
        role,
        method: AuthMethod::Desktop,
    })
}

/// Establishes who a network request is from its credentials (the `Authorization` header, or
/// `?token=`). Shared by [`require_auth`], which rejects when this fails, and [`optional_auth`],
/// which treats a failure as "no session".
async fn principal_from_credentials(
    state: &HTTPState,
    headers: &HeaderMap,
    uri: &Uri,
    original_path: Option<&str>,
) -> Result<(Principal, TokenExpiry), AuthError> {
    // Try to get credentials from Authorization header first
    let credentials_from_header = headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|auth_header| {
            auth_header
                .split_once(' ')
                .map(|(auth_type, creds)| (auth_type.to_string(), creds.to_string()))
        });

    // Try to get token from query parameter if header is not present
    let credentials_from_query = if credentials_from_header.is_none() {
        extract_token_from_query(uri)
            .map(|token| ("bearer".to_string(), token))
    } else {
        None
    };

    // Use credentials from header or query parameter
    let (auth_type, credentials) = credentials_from_header
        .or(credentials_from_query)
        .ok_or(AuthError::MissingCredentials)?;

    let http_config = state
        .config
        .channels
        .http
        .as_ref()
        .ok_or(AuthError::InternalError)?;

    // The path is the full one: this middleware runs inside nested routers, which see a
    // shortened URI.
    let path = original_path.unwrap_or_else(|| uri.path());
    resolve_credential(
        &state.storage,
        http_config,
        Some(&state.visit_throttle),
        &auth_type,
        &credentials,
        |capabilities| scoped_key_may_reach(capabilities, path),
    )
    .await
}

/// The cookie the WebUI keeps its session token in for file addresses, with the path
/// `/api/v1/files`.
const FILES_COOKIE: &str = "vizier_files";

/// Goes around [`require_auth`] on the file route: with no other credential, the session in
/// [`FILES_COOKIE`] is the caller's. Only for a route that reads, as another site's page can
/// make a browser send cookies.
pub async fn files_cookie(mut request: Request, next: Next) -> Response {
    if !request.headers().contains_key(AUTHORIZATION)
        && extract_token_from_query(request.uri()).is_none()
        && let Some(bearer) = cookie(request.headers(), FILES_COOKIE)
            .and_then(|token| axum::http::HeaderValue::from_str(&format!("Bearer {token}")).ok())
    {
        request.headers_mut().insert(AUTHORIZATION, bearer);
    }
    next.run(request).await
}

fn cookie<'h>(headers: &'h HeaderMap, name: &str) -> Option<&'h str> {
    headers
        .get_all(axum::http::header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find_map(|(key, value)| (key == name && !value.is_empty()).then_some(value))
}

/// Who a credential belongs to: `Bearer <JWT>` or `ApiKey <key>`, with the role and its
/// permissions read now, so a changed role or a revoked key applies on the next request.
/// `may_reach` decides whether a **scoped** key may make this request (it gets the key's scope).
///
/// Shared by [`require_auth`] and other network transports (the gRPC gateway), so every
/// transport establishes identity the same way. `visits`, when given, throttles the "this person
/// is here" write a JWT caller makes.
pub async fn resolve_credential(
    storage: &VizierStorage,
    http_config: &HTTPChannelConfig,
    visits: Option<&RateLimiter>,
    auth_type: &str,
    credentials: &str,
    may_reach: impl FnOnce(&[String]) -> bool,
) -> Result<(Principal, TokenExpiry), AuthError> {
    let auth_service = AuthService::new(http_config);

    // When the credential expires, for a long-lived connection that must end with it.
    let mut token_expiry = TokenExpiry::NEVER;

    let user = match auth_type.to_lowercase().as_str() {
        "bearer" => {
            // JWT token authentication
            let claims = auth_service
                .validate_token(credentials)
                .map_err(|_| AuthError::InvalidToken)?;
            token_expiry = TokenExpiry(claims.exp as u64);

            let (_, role) = resolve_user(storage, &claims.sub).await?;

            // A person using the WebUI is "here"; a script with an API key is not. A failed write
            // is logged and never fails the request.
            if visits.is_some_and(|v| v.check(&claims.sub))
                && let Err(e) = storage.record_visit(&claims.sub, vizier_core::time::now()).await {
                    tracing::warn!("couldn't record a visit for {}: {e}", claims.sub);
                }

            Principal {
                user_id: claims.sub,
                username: claims.username,
                permissions: role.permissions.clone(),
                role,
                method: AuthMethod::Jwt,
            }
        }
        "apikey" => {
            // API key authentication
            let key_hash = auth_service.hash_api_key(credentials);
            let api_key = storage
                .get_api_key_by_hash(&key_hash)
                .await
                .map_err(|_| AuthError::InternalError)?
                .ok_or(AuthError::InvalidCredentials)?;

            // Update last used timestamp
            let _ = storage.update_api_key_last_used(&api_key.id).await;

            // Get the user associated with this API key
            let (owner, role) = resolve_user(storage, &api_key.user_id).await?;
            // A scoped key reaches only what its scope names.
            let scoped = api_key.capabilities.is_some();
            if let Some(capabilities) = &api_key.capabilities
                && !may_reach(capabilities)
            {
                return Err(AuthError::Forbidden);
            }

            Principal {
                user_id: api_key.user_id,
                // Conversations are keyed by this name, so it must be the owner's: a blank one
                // would put every key's conversations in one shared place.
                username: owner.username,
                permissions: role.permissions.clone(),
                role,
                method: AuthMethod::ApiKey {
                    scoped,
                    // The session this key opens must be findable when the key is revoked or
                    // lapses, and both facts are known here and nowhere cheaper.
                    key_id: Some(api_key.id),
                    expires_at: api_key.expires_at,
                },
            }
        }
        _ => return Err(AuthError::MissingCredentials),
    };
    Ok((user, token_expiry))
}

pub async fn require_auth(
    State(state): State<HTTPState>,
    headers: HeaderMap,
    mut request: Request,
    next: Next,
) -> Result<Response, AuthError> {
    if let AuthMode::Desktop { user_id } = &state.auth {
        let principal = desktop_principal(&state, user_id).await?;
        request.extensions_mut().insert(principal);
        request.extensions_mut().insert(TokenExpiry::NEVER);
        return Ok(next.run(request).await);
    }
    if request
        .extensions()
        .get::<Principal>()
        .is_some_and(|p| p.method == AuthMethod::Desktop)
    {
        return Err(AuthError::InvalidCredentials);
    }

    let original_path = request
        .extensions()
        .get::<axum::extract::OriginalUri>()
        .map(|uri| uri.0.path().to_string());
    let (user, token_expiry) = principal_from_credentials(&state, &headers, request.uri(), original_path.as_deref()).await?;

    // Add the authenticated user to request extensions
    request.extensions_mut().insert(user);
    request.extensions_mut().insert(token_expiry);

    Ok(next.run(request).await)
}

/// For a route anyone may open but whose answer depends on who asks:
/// inserts an `Option<Principal>` and never rejects. No credentials, a bad or expired token and
/// an unknown key are all "no session"; the desktop app is always its one person.
pub async fn optional_auth(
    State(state): State<HTTPState>,
    headers: HeaderMap,
    mut request: Request,
    next: Next,
) -> Response {
    let who = match &state.auth {
        AuthMode::Desktop { user_id } => desktop_principal(&state, user_id).await.ok(),
        AuthMode::Network => {
            let original_path = request
                .extensions()
                .get::<axum::extract::OriginalUri>()
                .map(|uri| uri.0.path().to_string());
            match principal_from_credentials(&state, &headers, request.uri(), original_path.as_deref()).await {
                Ok((principal, _)) => Some(principal),
                Err(AuthError::InternalError) => {
                    tracing::warn!("optional sign-in could not be checked; treated as no session");
                    None
                }
                Err(_) => None,
            }
        }
    };
    request.extensions_mut().insert(who);
    next.run(request).await
}

/// Middleware state for permission checking
#[derive(Clone)]
pub struct PermissionState {
    pub permission: String,
}

/// Middleware function that checks if the authenticated user has a specific permission
pub async fn require_permission(
    State(state): State<PermissionState>,
    request: Request,
    next: Next,
) -> Result<Response, AuthError> {
    let user = request
        .extensions()
        .get::<Principal>()
        .ok_or(AuthError::InvalidCredentials)?;

    vizier_core::access::require(user, &state.permission).map_err(|_| AuthError::Forbidden)?;
    Ok(next.run(request).await)
}

/// Extract token from query parameter
/// Supports: ?token=<jwt_token>
fn extract_token_from_query(uri: &Uri) -> Option<String> {
    uri.query()
        .and_then(|query| {
            query
                .split('&')
                .find_map(|param| {
                    let mut parts = param.split('=');
                    match (parts.next(), parts.next()) {
                        (Some("token"), Some(token)) => Some(token.to_string()),
                        _ => None,
                    }
                })
        })
}

#[cfg(test)]
mod optional_auth_tests {
    use crate::auth::{AuthService, Claims};
    use super::*;
    use axum::{Extension, Router, body::Body, routing::get};
    use tower::ServiceExt;
    use vizier_core::{
        config::VizierConfig,
        runtime::{RuntimeOptions, VizierRuntime},
        storage::user::UserStorage,
    };

    async fn who(Extension(who): Extension<Option<Principal>>) -> String {
        who.map_or("anonymous".to_string(), |p| format!("{}:{:?}", p.username, p.method))
    }

    struct Fixture {
        runtime: VizierRuntime,
        user_id: String,
        token: String,
        _dir: tempfile::TempDir,
    }

    async fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
        config.channels.http.as_mut().unwrap().jwt_secret = "optional-secret".into();
        config.catalogue.refresh = false;
        let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() })
            .await
            .unwrap();
        let storage = runtime.deps().storage.clone();
        let role = storage.create_role("r", vec![], false).await.unwrap();
        let user = storage.create_user("ann", "", &role.role_id).await.unwrap();
        let http = runtime.deps().config.channels.http.clone().unwrap();
        let token = AuthService::new(&http).generate_token(&user.user_id, "ann", vec![]).unwrap();
        Fixture { runtime, user_id: user.user_id, token, _dir: dir }
    }

    async fn ask(runtime: &VizierRuntime, auth: AuthMode, authorization: Option<String>, uri: &str) -> (u16, String) {
        let state = crate::new_state(runtime, auth);
        let app = Router::new()
            .route("/who", get(who))
            .layer(axum::middleware::from_fn_with_state(state.clone(), optional_auth))
            .with_state(state);
        let mut req = axum::http::Request::builder().uri(uri);
        if let Some(value) = authorization {
            req = req.header("authorization", value);
        }
        let res = app.oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
        let status = res.status().as_u16();
        let bytes = axum::body::to_bytes(res.into_body(), 1 << 16).await.unwrap();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn it_never_rejects_and_only_a_valid_credential_is_a_person() {
        let f = fixture().await;
        let rt = &f.runtime;
        let anonymous = (200, "anonymous".to_string());
        // No header.
        assert_eq!(ask(rt, AuthMode::Network, None, "/who").await, anonymous);
        // A bad token, a malformed header, an unknown scheme.
        for bad in ["Bearer not-a-token", "Bearer", "Basic abc", "ApiKey nope"] {
            assert_eq!(ask(rt, AuthMode::Network, Some(bad.into()), "/who").await, anonymous, "{bad}");
        }
        // An expired token is anonymous too, not an error.
        let http = rt.deps().config.channels.http.clone().unwrap();
        let past = chrono::Utc::now().timestamp() as usize - 3600;
        let claims = Claims {
            sub: f.user_id.clone(),
            username: "ann".into(),
            permissions: vec![],
            iat: past - 60,
            exp: past,
        };
        let expired = jsonwebtoken::encode(
            &jsonwebtoken::Header::default(),
            &claims,
            &jsonwebtoken::EncodingKey::from_secret(http.jwt_secret.as_bytes()),
        )
        .unwrap();
        assert_eq!(ask(rt, AuthMode::Network, Some(format!("Bearer {expired}")), "/who").await, anonymous);
        // A valid token is the person.
        let valid = ask(rt, AuthMode::Network, Some(format!("Bearer {}", f.token)), "/who").await;
        assert_eq!(valid, (200, "ann:Jwt".to_string()));
        // So is `?token=`, as for `require_auth`.
        let by_query = ask(rt, AuthMode::Network, None, &format!("/who?token={}", f.token)).await;
        assert_eq!(by_query, (200, "ann:Jwt".to_string()));
    }

    #[tokio::test]
    async fn the_desktop_is_always_its_one_person() {
        let f = fixture().await;
        let mode = AuthMode::Desktop { user_id: f.user_id.clone() };
        assert_eq!(ask(&f.runtime, mode.clone(), None, "/who").await, (200, "ann:Desktop".to_string()));
        // Credentials on the request make no difference.
        let with_bad = ask(&f.runtime, mode, Some("Bearer junk".into()), "/who").await;
        assert_eq!(with_bad, (200, "ann:Desktop".to_string()));
        // A desktop person that no longer exists is no session rather than a failure.
        let gone = AuthMode::Desktop { user_id: "missing".into() };
        assert_eq!(ask(&f.runtime, gone, None, "/who").await, (200, "anonymous".to_string()));
    }
}

mod tests {
    //! T109/FR-062 - where a scoped key may go.

    use super::scoped_key_may_reach;

    const SOCKET: &str = "/api/v1/agents/helper/channel/web/topic/t1/chat";

    fn caps(list: &[&str]) -> Vec<String> {
        list.iter().map(|c| c.to_string()).collect()
    }

    #[test]
    fn a_live_voice_key_reaches_the_chat_socket() {
        assert!(scoped_key_may_reach(&caps(&["live_voice"]), SOCKET));
        assert!(scoped_key_may_reach(&caps(&["live_voice"]), &format!("{SOCKET}/")));
    }

    #[test]
    fn and_nothing_else() {
        for path in [
            "/api/v1/agents",
            "/api/v1/agents/helper",
            "/api/v1/agents/helper/channel/web/topics",
            "/api/v1/agents/helper/channel/web/topic/t1/subagents",
            "/api/v1/agents/helper/channel/web/topic/t1/chat/extra",
            "/api/v1/agents//channel/web/topic/t1/chat",
            "/api/v1/auth/api-keys",
            "/api/v1/users",
            "/api/v1/inbox/stream",
        ] {
            assert!(!scoped_key_may_reach(&caps(&["live_voice"]), path), "{path}");
        }
    }

    #[test]
    fn a_scope_that_names_nothing_known_reaches_nothing() {
        assert!(!scoped_key_may_reach(&caps(&[]), SOCKET));
        assert!(!scoped_key_may_reach(&caps(&["users:manage"]), SOCKET));
    }
}
