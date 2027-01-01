use axum::{
    Router, middleware,
    routing::{delete, get, post, put},
};
use reqwest::StatusCode;

use crate::{
    api::v1::agents::agents,
    auth::middleware::{PermissionState, files_cookie, optional_auth, require_auth, require_permission},
    models::{
        self,
        response::{APIResponse, api_response},
    },
    state::HTTPState,
};

pub mod agents;
pub mod auth;
pub mod catalogue;
pub mod agent_changes;
pub mod collections;
pub mod connections;
pub mod people;
pub mod rail;
pub mod search;
pub mod embedding;
pub mod files;
pub mod hooks;
pub mod global_secrets;
pub mod install_integrations;
pub mod cleanup;
pub mod integrations;
pub mod notifications;
pub mod overview;
pub mod providers;
pub mod range;
pub mod shares;
pub mod skill_support;
pub mod skills;
pub mod utils;

pub fn v1(state: HTTPState) -> Router<HTTPState> {
    Router::new()
        .route("/ping", get(ping))
        .route("/status", get(status))
        // Public: what this build can do, read before sign-in too.
        .route("/utils/capabilities", get(utils::capabilities))
        // Auth routes (some public, some protected)
        .route("/auth/login", post(auth::login))
        .route(
            "/auth/users/me",
            get(auth::get_current_user)
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/auth/users/me/profile",
            get(auth::get_my_profile)
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/auth/users/me/profile",
            put(auth::update_my_profile)
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/agent-changes",
            get(agent_changes::list)
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        // Connected Discord and Telegram accounts, the caller's own only.
        .route(
            "/auth/users/me/connections",
            get(connections::list)
                .post(connections::redeem)
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/auth/users/me/connections/preview",
            post(connections::preview)
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/auth/users/me/connections/{platform}",
            delete(connections::unlink)
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/auth/users/me/connections/{platform}/unverified",
            delete(connections::clear_unverified)
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        // The caller's own rail arrangement.
        .route(
            "/auth/users/me/rail",
            get(rail::get)
                .put(rail::put)
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        // People as anyone signed in sees them.
        .route(
            "/people",
            get(people::list)
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/people/{user_id}/card",
            get(people::card)
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        // Setup routes (public - only works when no users exist)
        .route("/auth/setup-status", get(auth::setup_status))
        .route("/auth/setup", post(auth::setup_first_user))
        .route(
            "/auth/change-password",
            post(auth::change_password)
                .layer(middleware::from_fn_with_state(
                    PermissionState {
                        permission: "settings:password".to_string(),
                    },
                    require_permission,
                ))
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/auth/api-keys",
            post(auth::create_api_key)
                .layer(middleware::from_fn_with_state(
                    PermissionState {
                        permission: "settings:api_keys".to_string(),
                    },
                    require_permission,
                ))
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/auth/api-keys",
            get(auth::list_api_keys)
                .layer(middleware::from_fn_with_state(
                    PermissionState {
                        permission: "settings:api_keys".to_string(),
                    },
                    require_permission,
                ))
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/auth/api-keys/{key_id}",
            delete(auth::delete_api_key)
                .layer(middleware::from_fn_with_state(
                    PermissionState {
                        permission: "settings:api_keys".to_string(),
                    },
                    require_permission,
                ))
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        // Role management routes (require roles:manage permission)
        .route(
            "/auth/roles",
            get(auth::list_roles)
                .layer(middleware::from_fn_with_state(
                    PermissionState {
                        permission: "roles:manage".to_string(),
                    },
                    require_permission,
                ))
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/auth/roles",
            post(auth::create_role)
                .layer(middleware::from_fn_with_state(
                    PermissionState {
                        permission: "roles:manage".to_string(),
                    },
                    require_permission,
                ))
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/auth/roles/available-permissions",
            get(auth::available_permissions)
                .layer(middleware::from_fn_with_state(
                    PermissionState {
                        permission: "roles:manage".to_string(),
                    },
                    require_permission,
                ))
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/auth/roles/{role_id}",
            get(auth::get_role)
                .layer(middleware::from_fn_with_state(
                    PermissionState {
                        permission: "roles:manage".to_string(),
                    },
                    require_permission,
                ))
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/auth/roles/{role_id}",
            put(auth::update_role)
                .layer(middleware::from_fn_with_state(
                    PermissionState {
                        permission: "roles:manage".to_string(),
                    },
                    require_permission,
                ))
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/auth/roles/{role_id}/model-check",
            post(auth::role_model_check)
                .layer(middleware::from_fn_with_state(
                    PermissionState {
                        permission: "roles:manage".to_string(),
                    },
                    require_permission,
                ))
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/auth/roles/{role_id}",
            delete(auth::delete_role)
                .layer(middleware::from_fn_with_state(
                    PermissionState {
                        permission: "roles:manage".to_string(),
                    },
                    require_permission,
                ))
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        // User management routes (require users:manage permission)
        .route(
            "/auth/users",
            get(auth::list_users)
                .layer(middleware::from_fn_with_state(
                    PermissionState {
                        permission: "users:manage".to_string(),
                    },
                    require_permission,
                ))
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/auth/users",
            post(auth::create_user)
                .layer(middleware::from_fn_with_state(
                    PermissionState {
                        permission: "users:manage".to_string(),
                    },
                    require_permission,
                ))
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/auth/users/{user_id}",
            put(auth::update_user)
                .layer(middleware::from_fn_with_state(
                    PermissionState {
                        permission: "users:manage".to_string(),
                    },
                    require_permission,
                ))
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/auth/users/{user_id}",
            delete(auth::delete_user)
                .layer(middleware::from_fn_with_state(
                    PermissionState {
                        permission: "users:manage".to_string(),
                    },
                    require_permission,
                ))
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        // Files routes
        .route(
            "/files/upload",
            post(files::upload_file)
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        // The one route that also takes the session from a cookie: a page's pictures and players
        // load it themselves and can send no header.
        .route(
            "/files/{file_id}",
            get(files::download_file)
                .layer(middleware::from_fn_with_state(state.clone(), require_auth))
                .layer(middleware::from_fn(files_cookie)),
        )
        // Webhook triggers: public, the trigger's own secret is the proof. The body
        // limit is above the kind's own cap, so size is refused only after authentication.
        .route(
            "/hooks/{trigger_id}",
            post(hooks::receive).layer(axum::extract::DefaultBodyLimit::max(hooks::READ_LIMIT)),
        )
        .route(
            "/hooks/{trigger_id}/{secret}",
            post(hooks::receive_with_secret).layer(axum::extract::DefaultBodyLimit::max(hooks::READ_LIMIT)),
        )
        .route(
            "/trigger-kinds",
            get(agents::triggers::kinds)
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        // A page frame: public, its ticket is the proof.
        .route("/ui-frames/{ticket}", get(agents::ui_pages::ui_frame))
        // An app's frame: its document under a folder, and the files beside it.
        .route("/ui-frames/{ticket}/", get(agents::ui_pages::ui_frame))
        .route("/ui-frames/{ticket}/{*path}", get(agents::ui_pages::ui_frame_asset))
        // Shared chat snapshots. Creating needs a session and is capped at 5 MiB
        // here, the innermost body limit, which beats the router-wide `disable()`; reading is
        // open to anyone, with a session only when there is one.
        .route(
            "/shares/people",
            get(shares::search_people)
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/shares",
            post(shares::create)
                .layer(axum::extract::DefaultBodyLimit::max(
                    vizier_core::service::shares::MAX_BODY_BYTES,
                ))
                .get(shares::list)
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .route(
            "/shares/{share_id}",
            get(shares::read)
                .layer(middleware::from_fn_with_state(state.clone(), optional_auth))
                .merge(
                    delete(shares::revoke)
                        .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
                ),
        )
        // The catalogue: readable by any signed-in user; logos are public.
        .nest("/catalogue", catalogue::catalogue(state.clone()))
        // Protected routes
        .nest(
            "/agents",
            agents().layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .nest("/integrations", integrations::integrations(state.clone()))
        .nest("/install-integrations", install_integrations::install_integrations(state.clone()))
        .merge(global_secrets::global_secrets(state.clone()))
        .nest("/cleanup", cleanup::cleanup(state.clone()))
        .nest(
            "/notifications",
            notifications::notifications()
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .nest(
            "/inbox",
            notifications::inbox()
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .nest(
            "/search",
            search::search().layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .nest(
            "/overview",
            overview::overview().layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .nest(
            "/providers",
            providers::providers()
                .layer(middleware::from_fn_with_state(
                    PermissionState {
                        permission: "settings:providers".to_string(),
                    },
                    require_permission,
                ))
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .nest(
            "/collections",
            collections::collections()
                .layer(middleware::from_fn_with_state(
                    PermissionState {
                        permission: "settings:providers".to_string(),
                    },
                    require_permission,
                ))
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .nest(
            "/skills",
            skills::skills().layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .nest(
            "/embedding-models",
            embedding::embedding()
                .layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
        .nest(
            "/utils",
            utils::utils().layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
}

pub use vizier_core::service::setup::ServerStatus;

#[utoipa::path(
    get,
    tag = "server",
    operation_id = "get_status",
    path = "/status",
    responses(
        (status = 200, description = "Public. Whether vizier is up, its version, and whether first-run setup is still needed", body = APIResponse<ServerStatus>)
    )
)]
async fn status(
    axum::extract::State(state): axum::extract::State<HTTPState>,
) -> models::response::Response<ServerStatus> {
    match vizier_core::service::setup::status(&crate::api::v1::auth::services(&state)).await {
        Ok(status) => api_response(StatusCode::OK, status),
        Err(e) => models::response::err_response(StatusCode::INTERNAL_SERVER_ERROR, e.message().to_string()),
    }
}

#[utoipa::path(
    get,
    tag = "server",
    operation_id = "ping",
    path = "/ping",
    responses(
        (status = 200, description = "pong", body = APIResponse<String>)
    )
)]
async fn ping() -> models::response::Response<String> {
    api_response(StatusCode::OK, "pong".into())
}
