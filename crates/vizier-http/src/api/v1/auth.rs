use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use crate::{
    auth::{AuthService, Principal},
    models::{
        self,
        page::{self, ListQuery},
        response::{APIResponse, api_response},
    },
    state::HTTPState,
};
pub use vizier_core::service::{
    api_keys::ApiKeyResponse,
    roles::{RoleItem, RoleResponse},
    users::UserResponse,
};
use vizier_core::{
    service::{ServiceError, Services, api_keys, people, profile, roles, setup, users},
    storage::user::{Look, UserProfile},
};

pub(crate) fn services(state: &HTTPState) -> Services {
    Services::new(state.deps.clone())
}

/// A service error in the API's envelope.
pub(crate) fn err<T: Serialize + Clone>(e: ServiceError) -> models::response::Response<T> {
    models::response::err_response(
        StatusCode::from_u16(e.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
        e.message().to_string(),
    )
}

/// A stored profile as its own person gets it.
pub fn profile_response(p: UserProfile) -> UserProfileResponse {
    UserProfileResponse {
        user_id: p.user_id,
        discord_id: p.discord_id,
        discord_username: p.discord_username,
        telegram_id: p.telegram_id,
        telegram_username: p.telegram_username,
        alias: p.alias,
        display_name: p.display_name,
        bio: p.bio,
        notes: p.notes,
        look: p.look,
        photo: p.photo.as_deref().map(people::photo_url),
        welcome: p.welcome,
    }
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Serialize, Clone, utoipa::ToSchema)]
pub struct LoginResponse {
    pub token: String,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct SetupRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Serialize, Clone, utoipa::ToSchema)]
pub struct SetupStatusResponse {
    pub needs_setup: bool,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct CreateRoleRequest {
    pub name: String,
    pub permissions: Vec<String>,
    #[serde(default)]
    #[schema(value_type = Option<Vec<String>>)]
    pub models: Option<Vec<vizier_core::config::provider::ProviderId>>,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct UpdateRoleRequest {
    pub name: String,
    pub permissions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "vizier_core::schema::agent::given")]
    #[schema(value_type = Option<Vec<String>>)]
    pub models: Option<Option<Vec<vizier_core::config::provider::ProviderId>>>,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct RoleModelCheckRequest {
    #[serde(default)]
    #[schema(value_type = Option<Vec<String>>)]
    pub models: Option<Vec<vizier_core::config::provider::ProviderId>>,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct CreateUserRequest {
    pub username: String,
    pub password: String,
    pub role_id: Option<String>,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct UpdateUserRequest {
    pub username: Option<String>,
    pub role_id: Option<String>,
    pub password: Option<String>,
}

#[derive(Debug, Serialize, Clone, utoipa::ToSchema)]
pub struct AvailablePermissionsResponse {
    pub permissions: Vec<String>,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct CreateApiKeyRequest {
    pub name: String,
    pub expires_in_days: Option<i64>,
    /// Where the key may go. Absent, the default and what the API keys page sends,
    /// makes a key that reaches everything its owner can, as every key did before scopes existed.
    /// `["live_voice"]` makes a key that acts as its owner but reaches only the chat socket, for
    /// live voice frames: the key a third-party voice client is handed. Unknown names are refused.
    pub capabilities: Option<Vec<String>>,
}

#[derive(Debug, Serialize, Clone, utoipa::ToSchema)]
pub struct CreateApiKeyResponse {
    pub id: String,
    pub name: String,
    pub key: String,
    pub expires_at: Option<DateTime<Local>>,
    pub created_at: DateTime<Local>,
}

#[derive(Debug, Serialize, Clone, utoipa::ToSchema)]
pub struct CurrentUserResponse {
    pub user_id: String,
    pub username: String,
    pub role_name: String,
    pub permissions: Vec<String>,
    /// Whether the user has a password (the desktop owner may not).
    pub has_password: bool,
    /// The display name, or the username without one.
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
    /// The address of the photo shown instead of the drawn face.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub photo: Option<String>,
    /// The new account has not answered "This is you" yet.
    pub welcome: bool,
}

#[derive(Debug, Serialize, Clone, utoipa::ToSchema)]
pub struct UserProfileResponse {
    pub user_id: String,
    pub discord_id: Option<String>,
    pub discord_username: Option<String>,
    pub telegram_id: Option<String>,
    pub telegram_username: Option<String>,
    pub alias: Vec<String>,
    pub display_name: Option<String>,
    pub bio: Option<String>,
    /// What the agents this person talks to are told. Nobody else sees it.
    pub notes: Option<String>,
    /// The saved drawn face. Absent means the one drawn from the id.
    pub look: Option<Look>,
    /// The address of the photo shown instead of the drawn face.
    pub photo: Option<String>,
    /// The new account has not answered "This is you" yet.
    pub welcome: bool,
}

/// What to change; an absent field keeps what is stored.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct UpdateUserProfileRequest {
    pub discord_id: Option<String>,
    pub discord_username: Option<String>,
    pub telegram_id: Option<String>,
    pub telegram_username: Option<String>,
    pub alias: Option<Vec<String>>,
    /// At most 60 characters. Empty clears it, and the username is shown.
    pub display_name: Option<String>,
    /// At most 120 characters. Empty clears it.
    pub bio: Option<String>,
    /// What the agents this person talks to are told, at most 2,000 characters. Empty clears it.
    pub notes: Option<String>,
    /// The drawn face to keep. Kept too while a photo is shown.
    pub look: Option<Look>,
    /// Which face is shown. `drawn` deletes the photo.
    pub avatar: Option<profile::AvatarKind>,
    /// The id of a picture the caller uploaded, for a new photo: square, 64 to 1,024 px, a PNG,
    /// JPEG or WebP of at most 2 MB.
    pub photo_upload: Option<String>,
    /// `true` ends the new account's first step for good.
    pub welcome_done: Option<bool>,
}

impl From<UpdateUserProfileRequest> for profile::ProfileChanges {
    fn from(req: UpdateUserProfileRequest) -> Self {
        Self {
            discord_id: req.discord_id,
            discord_username: req.discord_username,
            telegram_id: req.telegram_id,
            telegram_username: req.telegram_username,
            alias: req.alias,
            display_name: req.display_name,
            bio: req.bio,
            notes: req.notes,
            look: req.look,
            avatar: req.avatar,
            photo_upload: req.photo_upload,
            welcome_done: req.welcome_done.unwrap_or_default(),
        }
    }
}

#[utoipa::path(
    post,
    tag = "auth",
    operation_id = "login",
    path = "/auth/login",
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Login successful", body = APIResponse<LoginResponse>),
        (status = 401, description = "Invalid credentials", body = APIResponse<String>),
        (status = 500, description = "Internal server error", body = APIResponse<String>)
    )
)]
pub async fn login(
    State(state): State<HTTPState>,
    Json(req): Json<LoginRequest>,
) -> models::response::Response<LoginResponse> {
    let http_config = match &state.config.channels.http {
        Some(cfg) => cfg,
        None => return err(ServiceError::Internal("HTTP channel not configured".into())),
    };
    let auth_service = AuthService::new(http_config);

    let (user, role) = match users::verify_credentials(&services(&state), &req.username, &req.password).await {
        Ok(found) => found,
        Err(e) => return err(e),
    };

    // Generate JWT token with permissions
    match auth_service.generate_token(&user.user_id, &user.username, role.permissions) {
        Ok(token) => api_response(StatusCode::OK, LoginResponse { token }),
        Err(e) => {
            tracing::error!("Failed to generate token: {}", e);
            models::response::err_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to generate token".to_string(),
            )
        }
    }
}

pub async fn get_current_user(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> models::response::Response<CurrentUserResponse> {
    let current = users::current(&services(&state), &user).await;
    api_response(
        StatusCode::OK,
        CurrentUserResponse {
            user_id: user.user_id.clone(),
            username: user.username.clone(),
            role_name: current.role_name,
            permissions: user.permissions.clone(),
            has_password: current.has_password,
            name: current.profile.display_name.unwrap_or_else(|| user.username.clone()),
            look: current.profile.look,
            photo: current.profile.photo.as_deref().map(people::photo_url),
            welcome: current.profile.welcome,
        },
    )
}

#[utoipa::path(
    post,
    tag = "auth",
    operation_id = "change_password",
    path = "/auth/change-password",
    request_body = ChangePasswordRequest,
    responses(
        (status = 204, description = "Password changed successfully"),
        (status = 401, description = "Current password is incorrect", body = APIResponse<String>),
        (status = 500, description = "Internal server error", body = APIResponse<String>)
    )
)]
pub async fn change_password(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Json(req): Json<ChangePasswordRequest>,
) -> models::response::Response<String> {
    if state.config.channels.http.is_none() {
        return err(ServiceError::Internal("HTTP channel not configured".into()));
    }
    match users::change_password(&services(&state), &user, &req.current_password, &req.new_password).await {
        Ok(()) => api_response(StatusCode::NO_CONTENT, String::new()),
        Err(e) => err(e),
    }
}

#[utoipa::path(
    post,
    tag = "auth",
    operation_id = "create_api_key",
    path = "/auth/api-keys",
    request_body = CreateApiKeyRequest,
    responses(
        (status = 201, description = "API key created successfully", body = APIResponse<CreateApiKeyResponse>),
        (status = 500, description = "Internal server error", body = APIResponse<String>)
    )
)]
pub async fn create_api_key(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Json(req): Json<CreateApiKeyRequest>,
) -> models::response::Response<CreateApiKeyResponse> {
    if state.config.channels.http.is_none() {
        return err(ServiceError::Internal("HTTP channel not configured".into()));
    }
    match api_keys::create_scoped(
        &services(&state),
        &user,
        &req.name,
        req.expires_in_days,
        req.capabilities,
    )
    .await
    {
        Ok((api_key, raw_key)) => api_response(
            StatusCode::CREATED,
            CreateApiKeyResponse {
                id: api_key.id,
                name: api_key.name,
                key: raw_key, // Only time this is shown
                expires_at: api_key.expires_at,
                created_at: api_key.created_at,
            },
        ),
        Err(e) => err(e),
    }
}

#[utoipa::path(
    get,
    tag = "auth",
    operation_id = "list_api_keys",
    path = "/auth/api-keys",
    params(ListQuery),
    responses(
        (status = 200, description = "List of API keys, or one page of them with `limit`", body = APIResponse<Vec<ApiKeyResponse>>),
        (status = 500, description = "Internal server error", body = APIResponse<String>)
    )
)]
pub async fn list_api_keys(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Query(query): Query<ListQuery>,
) -> models::response::Response<serde_json::Value> {
    let keys = match api_keys::list(&services(&state), &user).await {
        Ok(keys) => keys,
        Err(e) => return err(e),
    };

    let response: Vec<ApiKeyResponse> = keys.into_iter().map(ApiKeyResponse::from).collect();
    page::respond(response, &api_keys::ApiKeyListing, &query)
}

#[utoipa::path(
    delete,
    tag = "auth",
    operation_id = "delete_api_key",
    path = "/auth/api-keys/{key_id}",
    params(
        ("key_id" = String, Path, description = "API key ID to delete")
    ),
    responses(
        (status = 204, description = "API key deleted successfully"),
        (status = 404, description = "API key not found", body = APIResponse<String>),
        (status = 500, description = "Internal server error", body = APIResponse<String>)
    )
)]
pub async fn delete_api_key(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(key_id): Path<String>,
) -> models::response::Response<String> {
    match api_keys::delete(&services(&state), &user, &key_id).await {
        Ok(()) => api_response(StatusCode::NO_CONTENT, String::new()),
        Err(e) => err(e),
    }
}

// ============================================================================
// SETUP ENDPOINTS (Public - no auth required)
// ============================================================================

pub async fn setup_status(
    State(state): State<HTTPState>,
) -> models::response::Response<SetupStatusResponse> {
    match setup::needs_setup(&services(&state)).await {
        Ok(needs_setup) => api_response(StatusCode::OK, SetupStatusResponse { needs_setup }),
        Err(e) => err(e),
    }
}

pub async fn setup_first_user(
    State(state): State<HTTPState>,
    Json(req): Json<SetupRequest>,
) -> models::response::Response<LoginResponse> {
    let services = services(&state);
    let http_config = match &state.config.channels.http {
        Some(cfg) => cfg,
        None => return err(ServiceError::Internal("HTTP channel not configured".into())),
    };
    let auth_service = AuthService::new(http_config);
    let (user, role) = match setup::first_user(&services, &req.username, &req.password).await {
        Ok(created) => created,
        Err(e) => return err(e),
    };

    // Generate JWT token
    match auth_service.generate_token(&user.user_id, &user.username, role.permissions) {
        Ok(token) => api_response(StatusCode::CREATED, LoginResponse { token }),
        Err(e) => {
            tracing::error!("Failed to generate token: {}", e);
            models::response::err_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to generate token".to_string(),
            )
        }
    }
}

// ============================================================================
// ROLE MANAGEMENT ENDPOINTS
// ============================================================================

pub async fn list_roles(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Query(query): Query<ListQuery>,
) -> models::response::Response<serde_json::Value> {
    let roles = match roles::list(&services(&state), &user).await {
        Ok(roles) => roles,
        Err(e) => return err(e),
    };
    let response: Vec<RoleItem> = roles.into_iter().map(RoleItem::from).collect();
    page::respond(response, &roles::RoleListing, &query)
}

/// One role with how many people hold it: what the Roles page opens when the role is not on the
/// page of the list it is showing.
pub async fn get_role(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(role_id): Path<String>,
) -> models::response::Response<RoleItem> {
    match roles::get(&services(&state), &user, &role_id).await {
        Ok((role, people)) => api_response(StatusCode::OK, RoleItem::from((role, people))),
        Err(e) => err(e),
    }
}

pub async fn create_role(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Json(req): Json<CreateRoleRequest>,
) -> models::response::Response<RoleResponse> {
    match roles::create(&services(&state), &user, &req.name, req.permissions, req.models).await {
        Ok(role) => api_response(StatusCode::CREATED, RoleResponse::from(role)),
        Err(e) => err(e),
    }
}

pub async fn update_role(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(role_id): Path<String>,
    Json(req): Json<UpdateRoleRequest>,
) -> models::response::Response<()> {
    match roles::update(&services(&state), &user, &role_id, &req.name, req.permissions, req.models).await {
        Ok(()) => api_response(StatusCode::OK, ()),
        Err(e) => err(e),
    }
}

pub async fn role_model_check(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(role_id): Path<String>,
    Json(req): Json<RoleModelCheckRequest>,
) -> models::response::Response<roles::RoleModelCheck> {
    match roles::model_check(&services(&state), &user, &role_id, req.models).await {
        Ok(response) => api_response(StatusCode::OK, response),
        Err(e) => err(e),
    }
}

pub async fn delete_role(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(role_id): Path<String>,
) -> models::response::Response<()> {
    match roles::delete(&services(&state), &user, &role_id).await {
        Ok(()) => api_response(StatusCode::NO_CONTENT, ()),
        Err(e) => err(e),
    }
}

pub async fn available_permissions(
    Extension(user): Extension<Principal>,
) -> models::response::Response<AvailablePermissionsResponse> {
    match roles::available_permissions(&user) {
        Ok(permissions) => api_response(StatusCode::OK, AvailablePermissionsResponse { permissions }),
        Err(e) => err(e),
    }
}

// ============================================================================
// USER MANAGEMENT ENDPOINTS
// ============================================================================

pub async fn list_users(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Query(query): Query<ListQuery>,
) -> models::response::Response<serde_json::Value> {
    let found = match users::list(&services(&state), &user).await {
        Ok(found) => found,
        Err(e) => return err(e),
    };
    page::respond(found, &users::UserListing, &query)
}

pub async fn create_user(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Json(req): Json<CreateUserRequest>,
) -> models::response::Response<UserResponse> {
    if state.config.channels.http.is_none() {
        return err(ServiceError::Internal("HTTP channel not configured".into()));
    }
    match users::create(&services(&state), &user, &req.username, &req.password, req.role_id).await {
        Ok((created, role_name)) => api_response(StatusCode::CREATED, UserResponse::new(created, role_name, None)),
        Err(e) => err(e),
    }
}

pub async fn update_user(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(user_id): Path<String>,
    Json(req): Json<UpdateUserRequest>,
) -> models::response::Response<()> {
    if state.config.channels.http.is_none() {
        return err(ServiceError::Internal("HTTP channel not configured".into()));
    }
    match users::update(
        &services(&state),
        &user,
        &user_id,
        req.username.as_deref(),
        req.role_id.as_deref(),
        req.password.as_deref(),
    )
    .await
    {
        Ok(()) => api_response(StatusCode::OK, ()),
        Err(e) => err(e),
    }
}

pub async fn delete_user(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(user_id): Path<String>,
) -> models::response::Response<()> {
    match users::delete(&services(&state), &user, &user_id).await {
        Ok(()) => api_response(StatusCode::NO_CONTENT, ()),
        Err(e) => err(e),
    }
}

#[utoipa::path(
    get,
    tag = "auth",
    operation_id = "get_my_profile",
    path = "/auth/users/me/profile",
    responses((status = 200, description = "The caller's own profile", body = APIResponse<UserProfileResponse>))
)]
pub async fn get_my_profile(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> models::response::Response<UserProfileResponse> {
    match profile::get(&services(&state), &user).await {
        Ok(profile) => api_response(StatusCode::OK, profile_response(profile)),
        Err(e) => err(e),
    }
}

#[utoipa::path(
    put,
    tag = "auth",
    operation_id = "update_my_profile",
    path = "/auth/users/me/profile",
    request_body = UpdateUserProfileRequest,
    responses(
        (status = 200, description = "The profile as now stored", body = APIResponse<UserProfileResponse>),
        (status = 413, description = "`photo_too_large`"),
        (status = 422, description = "`too_long`, `bad_look`, `bad_photo`, `photo_not_found` or `connect_required`; nothing was changed")
    )
)]
pub async fn update_my_profile(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Json(req): Json<UpdateUserProfileRequest>,
) -> axum::response::Response {
    match profile::update(&services(&state), &user, req.into()).await {
        Ok(updated) => api_response(StatusCode::OK, profile_response(updated)).into_response(),
        Err(e) => crate::error::ApiError(e).into_response(),
    }
}
