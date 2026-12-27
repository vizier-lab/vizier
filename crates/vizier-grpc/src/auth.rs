//! Who a gRPC call is from.
//!
//! With `fleet.grpc.auth: required` every call carries `authorization: Bearer <JWT or API key>`
//! (`ApiKey <key>` works too, as over REST) and is resolved by the same function the REST
//! middleware uses, re-reading the person's role on every call, so a revoked key or a changed role
//! applies on the next call. With `auth: none` every call runs as `fleet.grpc.act_as`. A desktop
//! principal is never accepted: only the desktop app's in-process dispatcher may produce one.
//!
//! What a caller may *do* is decided in `vizier_core::service`, as for REST; this only says who
//! is asking.

use std::sync::Arc;

use tonic::{Code, Status, metadata::MetadataMap};
use vizier_core::{
    auth::{AuthMethod, Principal},
    config::{HTTPChannelConfig, fleet::GrpcAuth},
    dependencies::VizierDependencies,
    storage::{VizierStorage, user::UserStorage},
    utils::rate_limit::RateLimiter,
};
use vizier_http::auth::middleware::{AuthError, TokenExpiry, resolve_credential};

/// Operations anyone may call, as over REST: their own argument (a ticket, a secret, a file id)
/// or nothing at all is the proof.
pub const PUBLIC_OPERATIONS: &[&str] = &[
    "ping",
    "get_status",
    "login",
    "get_capabilities",
    "download_file",
    "receive_trigger_hook",
    "get_ui_frame",
    "get_ui_frame_asset",
    "get_catalogue_logo",
];

/// Operations anyone may call whose answer depends on who asks, when they say.
pub const OPTIONAL_OPERATIONS: &[&str] = &["get_share"];

/// The one operation a key scoped to live voice reaches (the chat stream; over REST, the chat
/// socket).
const LIVE_VOICE_OPERATIONS: &[&str] = &["stream_topic_chat"];

/// Operations REST serves behind a permission layer, with the permission. The service checks it
/// too; checking here first refuses the call before its request is read, as REST does.
const GUARDED_OPERATIONS: &[(&str, &str)] = &[
    ("add_provider_profile", "settings:providers"),
    ("approve_plugin_install", "settings:plugins"),
    ("cancel_plugin_install", "settings:plugins"),
    ("change_password", "settings:password"),
    ("check_connection_policy", "settings:integrations"),
    ("check_plugin_install", "settings:plugins"),
    ("create_api_key", "settings:api_keys"),
    ("create_custom_provider", "settings:providers"),
    ("create_global_server", "settings:integrations"),
    ("delete_api_key", "settings:api_keys"),
    ("delete_custom_provider", "settings:providers"),
    ("delete_global_secret", "settings:secrets"),
    ("delete_global_server", "settings:integrations"),
    ("delete_provider", "settings:providers"),
    ("delete_provider_profile", "settings:providers"),
    ("fetch_custom_provider_models", "settings:providers"),
    ("get_cleanup", "settings:cleanup"),
    ("get_connection_policy", "settings:integrations"),
    ("get_plugin", "settings:plugins"),
    ("get_plugin_install", "settings:plugins"),
    ("get_plugin_install_output", "settings:plugins"),
    ("get_plugin_output", "settings:plugins"),
    ("get_provider", "settings:providers"),
    ("go_back_plugin", "settings:plugins"),
    ("list_api_keys", "settings:api_keys"),
    ("list_custom_providers", "settings:providers"),
    ("list_global_secret_events", "settings:secrets"),
    ("list_global_secrets", "settings:secrets"),
    ("list_global_servers", "settings:integrations"),
    ("list_install_integration_events", "settings:integrations"),
    ("list_install_kinds", "settings:integrations"),
    ("list_plugin_installs", "settings:plugins"),
    ("list_plugins", "settings:plugins"),
    ("list_provider_profiles", "settings:providers"),
    ("list_provider_sso_accounts", "settings:providers"),
    ("list_provider_sso_roles", "settings:providers"),
    ("list_providers", "settings:providers"),
    ("preview_cleanup", "settings:cleanup"),
    ("put_cleanup", "settings:cleanup"),
    ("refresh_catalogue", "settings:providers"),
    ("refresh_media_models", "settings:providers"),
    ("remove_plugin", "settings:plugins"),
    ("restart_plugin", "settings:plugins"),
    ("retry_plugin_install", "settings:plugins"),
    ("run_cleanup", "settings:cleanup"),
    ("set_connection_policy", "settings:integrations"),
    ("set_global_secret", "settings:secrets"),
    ("set_install_kind", "settings:integrations"),
    ("sign_in_provider_sso", "settings:providers"),
    ("sign_out_provider_sso", "settings:providers"),
    ("start_plugin_install", "settings:plugins"),
    ("test_custom_provider", "settings:providers"),
    ("test_provider", "settings:providers"),
    ("update_custom_provider", "settings:providers"),
    ("update_global_server", "settings:integrations"),
    ("update_plugin", "settings:plugins"),
    ("update_provider_profile", "settings:providers"),
    ("upsert_provider", "settings:providers"),
];

/// How much identity an operation needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Public,
    Optional,
    Required,
}

pub fn access(operation_id: &str) -> Access {
    if PUBLIC_OPERATIONS.contains(&operation_id) {
        Access::Public
    } else if OPTIONAL_OPERATIONS.contains(&operation_id) {
        Access::Optional
    } else {
        Access::Required
    }
}

/// Whether a scoped API key may make this call: the gRPC form of the REST middleware's
/// `scoped_key_may_reach`.
pub fn scoped_key_may_call(capabilities: &[String], operation_id: &str) -> bool {
    capabilities
        .iter()
        .any(|c| c == vizier_core::service::api_keys::CAPABILITY_LIVE_VOICE)
        && LIVE_VOICE_OPERATIONS.contains(&operation_id)
}

/// The authenticated caller of one call.
#[derive(Debug, Clone)]
pub struct Caller {
    pub principal: Principal,
    /// When the credential lapses; a stream ends then.
    pub expiry: TokenExpiry,
}

#[derive(Debug, Clone)]
enum Mode {
    Required { http: HTTPChannelConfig },
    ActAs { username: String },
}

/// Resolves callers for the gRPC server. Cheap to clone.
#[derive(Clone)]
pub struct Authenticator {
    storage: Arc<VizierStorage>,
    mode: Mode,
    /// One "this person is here" write a minute per person, as over REST.
    visits: Arc<RateLimiter>,
}

impl Authenticator {
    /// From the node's configuration: `fleet.grpc.auth`, `act_as`, and the JWT settings REST uses.
    pub fn new(deps: &VizierDependencies) -> Result<Self, String> {
        let grpc = deps
            .config
            .fleet
            .as_ref()
            .map(|f| f.grpc.clone())
            .unwrap_or_default();
        match grpc.auth {
            GrpcAuth::Required => {
                let http =
                    deps.config.channels.http.clone().ok_or(
                        "fleet.grpc.auth: required needs the JWT settings of channels.http",
                    )?;
                Ok(Self::required(deps.storage.clone(), http))
            }
            GrpcAuth::None => {
                let username = grpc
                    .act_as
                    .ok_or("fleet.grpc.act_as: required when fleet.grpc.auth is none")?;
                Ok(Self::act_as(deps.storage.clone(), username))
            }
        }
    }

    pub fn required(storage: Arc<VizierStorage>, http: HTTPChannelConfig) -> Self {
        Self {
            storage,
            mode: Mode::Required { http },
            visits: visit_throttle(),
        }
    }

    pub fn act_as(storage: Arc<VizierStorage>, username: String) -> Self {
        Self {
            storage,
            mode: Mode::ActAs { username },
            visits: visit_throttle(),
        }
    }

    /// The caller of `operation_id`: `None` for a public operation, or an optional one called
    /// without (valid) credentials; `UNAUTHENTICATED` when a required one has none that hold.
    pub async fn caller(
        &self,
        metadata: &MetadataMap,
        operation_id: &str,
    ) -> Result<Option<Caller>, Status> {
        let access = access(operation_id);
        if access == Access::Public {
            return Ok(None);
        }
        let resolved = match &self.mode {
            Mode::ActAs { username } => self.act_as_caller(username).await,
            Mode::Required { http } => self.credential_caller(http, metadata, operation_id).await,
        };
        match (resolved, access) {
            (Ok(caller), _) if caller.principal.method == AuthMethod::Desktop => {
                Err(auth_status(&AuthError::InvalidCredentials))
            }
            (Ok(caller), _) => Ok(Some(caller)),
            (Err(AuthError::InternalError), Access::Optional) => {
                tracing::warn!("optional sign-in could not be checked; treated as no session");
                Ok(None)
            }
            (Err(_), Access::Optional) => Ok(None),
            (Err(e), _) => Err(auth_status(&e)),
        }
    }

    /// Like [`Self::caller`] for an operation that needs one.
    pub async fn require(
        &self,
        metadata: &MetadataMap,
        operation_id: &str,
    ) -> Result<Caller, Status> {
        let caller = self
            .caller(metadata, operation_id)
            .await?
            .ok_or_else(|| auth_status(&AuthError::MissingCredentials))?;
        if let Some((_, permission)) = GUARDED_OPERATIONS
            .iter()
            .find(|(op, _)| *op == operation_id)
            && vizier_core::access::require(&caller.principal, permission).is_err()
        {
            return Err(auth_status(&AuthError::Forbidden));
        }
        Ok(caller)
    }

    async fn credential_caller(
        &self,
        http: &HTTPChannelConfig,
        metadata: &MetadataMap,
        operation_id: &str,
    ) -> Result<Caller, AuthError> {
        let header = metadata
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .ok_or(AuthError::MissingCredentials)?;
        let (scheme, credential) = header
            .trim()
            .split_once(' ')
            .ok_or(AuthError::MissingCredentials)?;
        let credential = credential.trim();
        // `Bearer` carries either kind here: a JWT has three dot-separated parts, an API key none.
        let scheme = if scheme.eq_ignore_ascii_case("bearer") && credential.split('.').count() != 3
        {
            "apikey"
        } else {
            scheme
        };
        let (principal, expiry) = resolve_credential(
            &self.storage,
            http,
            Some(&self.visits),
            scheme,
            credential,
            |capabilities| scoped_key_may_call(capabilities, operation_id),
        )
        .await?;
        Ok(Caller { principal, expiry })
    }

    async fn act_as_caller(&self, username: &str) -> Result<Caller, AuthError> {
        let user = self
            .storage
            .get_user(username)
            .await
            .map_err(|_| AuthError::InternalError)?
            .ok_or(AuthError::InvalidCredentials)?;
        let role = self
            .storage
            .get_role(&user.role_id)
            .await
            .map_err(|_| AuthError::InternalError)?
            .ok_or(AuthError::InternalError)?;
        Ok(Caller {
            principal: Principal {
                user_id: user.user_id,
                username: user.username,
                permissions: role.permissions.clone(),
                role,
                // A programmatic caller with its owner's full access, as an unscoped key has.
                method: AuthMethod::ApiKey {
                    scoped: false,
                    key_id: None,
                    expires_at: None,
                },
            },
            expiry: TokenExpiry::NEVER,
        })
    }
}

fn visit_throttle() -> Arc<RateLimiter> {
    Arc::new(RateLimiter::new(1, std::time::Duration::from_secs(60)))
}

/// An authentication failure as a status, with the body REST answers with.
pub fn auth_status(e: &AuthError) -> Status {
    let (code, http) = match e {
        AuthError::MissingCredentials | AuthError::InvalidCredentials | AuthError::InvalidToken => {
            (Code::Unauthenticated, 401)
        }
        AuthError::Forbidden => (Code::PermissionDenied, 403),
        AuthError::InternalError => (Code::Internal, 500),
    };
    let message = e.to_string();
    let envelope = serde_json::json!({ "status": http, "message": message, "data": null });
    crate::status::with_envelope(code, &message, &envelope)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tonic::metadata::MetadataValue;
    use vizier_core::{
        config::VizierConfig,
        runtime::{RuntimeOptions, VizierRuntime},
    };
    use vizier_http::auth::AuthService;

    struct Fixture {
        runtime: VizierRuntime,
        token: String,
        key: String,
        voice_key: String,
        role_id: String,
        _dir: tempfile::TempDir,
    }

    async fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
        config.channels.http.as_mut().unwrap().jwt_secret = "grpc-secret".into();
        config.catalogue.refresh = false;
        let runtime = VizierRuntime::start(RuntimeOptions {
            config,
            ..Default::default()
        })
        .await
        .unwrap();
        let storage = runtime.deps().storage.clone();
        let role = storage
            .create_role("r", vec!["agents:read".into()], false)
            .await
            .unwrap();
        let user = storage.create_user("ann", "", &role.role_id).await.unwrap();
        let http = runtime.deps().config.channels.http.clone().unwrap();
        let auth = AuthService::new(&http);
        let token = auth.generate_token(&user.user_id, "ann", vec![]).unwrap();
        let (key, hash) = auth.generate_api_key();
        storage
            .create_api_key(&user.user_id, "k", &hash, "vk_", None, None)
            .await
            .unwrap();
        let (voice_key, voice_hash) = auth.generate_api_key();
        storage
            .create_api_key(
                &user.user_id,
                "v",
                &voice_hash,
                "vk_",
                None,
                Some(vec!["live_voice".into()]),
            )
            .await
            .unwrap();
        Fixture {
            runtime,
            token,
            key,
            voice_key,
            role_id: role.role_id,
            _dir: dir,
        }
    }

    fn with_auth(value: &str) -> MetadataMap {
        let mut m = MetadataMap::new();
        m.insert("authorization", MetadataValue::try_from(value).unwrap());
        m
    }

    fn required(f: &Fixture) -> Authenticator {
        Authenticator::new(f.runtime.deps()).unwrap()
    }

    #[tokio::test]
    async fn a_jwt_or_an_api_key_is_the_person() {
        let f = fixture().await;
        let auth = required(&f);
        let by_jwt = auth
            .require(&with_auth(&format!("Bearer {}", f.token)), "list_agents")
            .await
            .unwrap();
        assert_eq!(
            (by_jwt.principal.username.as_str(), by_jwt.principal.method),
            ("ann", AuthMethod::Jwt)
        );
        assert_ne!(by_jwt.expiry, TokenExpiry::NEVER);

        for header in [format!("Bearer {}", f.key), format!("ApiKey {}", f.key)] {
            let by_key = auth
                .require(&with_auth(&header), "list_agents")
                .await
                .unwrap();
            assert_eq!(by_key.principal.username, "ann");
            assert!(matches!(
                by_key.principal.method,
                AuthMethod::ApiKey {
                    scoped: false,
                    key_id: Some(_),
                    ..
                }
            ));
            assert_eq!(
                by_key.principal.permissions,
                vec!["agents:read".to_string()]
            );
        }
    }

    #[tokio::test]
    async fn no_or_bad_credentials_are_unauthenticated() {
        let f = fixture().await;
        let auth = required(&f);
        let none = auth
            .caller(&MetadataMap::new(), "list_agents")
            .await
            .unwrap_err();
        assert_eq!(none.code(), Code::Unauthenticated);
        assert_eq!(
            crate::status::envelope(&none).unwrap()["status"],
            serde_json::json!(401)
        );
        for bad in [
            "Bearer not.a.token",
            "Bearer vk_unknown",
            "Basic abc",
            "Bearer",
        ] {
            let err = auth
                .caller(&with_auth(bad), "list_agents")
                .await
                .unwrap_err();
            assert_eq!(err.code(), Code::Unauthenticated, "{bad}");
        }
    }

    #[tokio::test]
    async fn the_role_is_read_on_every_call() {
        let f = fixture().await;
        let auth = required(&f);
        let header = with_auth(&format!("Bearer {}", f.key));
        let storage = f.runtime.deps().storage.clone();
        storage
            .update_role(&f.role_id, "r", vec!["agents:write".into()])
            .await
            .unwrap();
        let caller = auth.require(&header, "list_agents").await.unwrap();
        assert_eq!(
            caller.principal.permissions,
            vec!["agents:write".to_string()]
        );
    }

    #[tokio::test]
    async fn a_live_voice_key_reaches_the_chat_stream_only() {
        let f = fixture().await;
        let auth = required(&f);
        let header = with_auth(&format!("Bearer {}", f.voice_key));
        let caller = auth.require(&header, "stream_topic_chat").await.unwrap();
        assert!(matches!(
            caller.principal.method,
            AuthMethod::ApiKey { scoped: true, .. }
        ));
        let refused = auth.caller(&header, "list_agents").await.unwrap_err();
        assert_eq!(refused.code(), Code::PermissionDenied);
    }

    #[tokio::test]
    async fn public_operations_need_nothing_and_optional_ones_never_refuse() {
        let f = fixture().await;
        let auth = required(&f);
        assert!(
            auth.caller(&MetadataMap::new(), "login")
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            auth.caller(&with_auth("Bearer junk"), "ping")
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            auth.caller(&with_auth("Bearer junk"), "get_share")
                .await
                .unwrap()
                .is_none()
        );
        let known = auth
            .caller(&with_auth(&format!("Bearer {}", f.token)), "get_share")
            .await
            .unwrap();
        assert_eq!(known.unwrap().principal.username, "ann");
    }

    #[tokio::test]
    async fn auth_none_acts_as_the_configured_person() {
        let f = fixture().await;
        let auth = Authenticator::act_as(f.runtime.deps().storage.clone(), "ann".into());
        let caller = auth
            .require(&MetadataMap::new(), "list_agents")
            .await
            .unwrap();
        assert_eq!(caller.principal.username, "ann");
        assert_ne!(caller.principal.method, AuthMethod::Desktop);
        let nobody = Authenticator::act_as(f.runtime.deps().storage.clone(), "nobody".into());
        assert_eq!(
            nobody
                .caller(&MetadataMap::new(), "list_agents")
                .await
                .unwrap_err()
                .code(),
            Code::Unauthenticated
        );
    }
}
