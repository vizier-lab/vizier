#![allow(unused)]

use anyhow::Result;
use axum::{Router, extract::DefaultBodyLimit, routing::get};
use reqwest::{
    Method,
    header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE},
};
use std::future::{Future, IntoFuture};
use tower_http::cors::{Any, CorsLayer};
use tower_http::normalize_path::NormalizePathLayer;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

use crate::state::HTTPState;
use vizier_core::{config::HTTPChannelConfig, error::VizierError, runtime::VizierRuntime};

pub mod models;

pub mod api;
pub mod api_version;
pub mod auth;
mod closing;
pub mod embedded;
pub mod error;
pub mod health;
pub mod inbox;
mod state;

/// The rate limits REST keeps per process, for another gateway (gRPC) to keep its own of the same size.
pub use state::{connect_attempts_limiter, share_creates_limiter, share_misses_limiter, share_searches_limiter};

#[cfg(test)]
mod test_support;
pub mod topic;
mod ui_frame;

/// The document a frame shows for `html`: the page kit inlined, and `boot` as what its runtime
/// starts with. The desktop app draws its apps with it.
pub fn frame_document(html: &str, boot: &serde_json::Value) -> String {
    api::v1::agents::ui_pages::frame_document(&vizier_core::ui_pages::frame_source::Frame {
        html: html.to_string(),
        boot: boot.clone(),
        assets: false,
    })
}
mod webui;

pub use api_version::ApiVersion;

/// The API version this build serves, reported in `/utils/capabilities`. Raise `minor` in the
/// same change that adds to the API, and refresh `api.lock.json` with `just api-lock`;
/// `tests/api_lock.rs` refuses anything else (`docs/architecture/desktop.md`).
pub const API_VERSION: ApiVersion = ApiVersion { major: 1, minor: 19 };

/// The whole HTTP surface (REST API, WebSocket, OpenAPI and Swagger UI, the embedded WebUI)
/// over a running engine, for a host that serves it itself.
pub fn router(runtime: &VizierRuntime, config: &HTTPChannelConfig) -> Router {
    let health = health::HealthHandle::new();
    health.mark_started();
    router_with_health(runtime, config, health)
}

fn router_with_health(
    runtime: &VizierRuntime,
    config: &HTTPChannelConfig,
    health: health::HealthHandle,
) -> Router {
    let state = new_state(runtime, state::AuthMode::Network);
    let cors = cors_layer(config.cors_origins.as_deref());

    let app = Router::new()
        .merge(health::routes(health))
        .nest("/api", api::api(state.clone()))
        // webui
        .route("/", get(webui::index))
        .route("/{*path}", get(webui::assets))
        .layer(NormalizePathLayer::trim_trailing_slash())
        .layer(cors)
        .layer(DefaultBodyLimit::disable())
        .with_state(state);

    app.merge(SwaggerUi::new("/swagger").url("/openapi.json", openapi()))
}

/// The OpenAPI document of the REST API, as served at `/openapi.json`. Other transports
/// generate their typed surface from it (one service per tag, one call per operation id).
pub fn openapi() -> utoipa::openapi::OpenApi {
    ApiDoc::openapi()
}

pub(crate) fn new_state(runtime: &VizierRuntime, auth: state::AuthMode) -> HTTPState {
    let deps = runtime.deps().clone();
    let client = crate::api::v1::agents::channel::ClientLimits::standard();
    HTTPState {
        config: deps.config.clone(),
        storage: deps.storage.clone(),
        transport: deps.transport.clone(),
        auth,
        catalogue: deps.catalogue.clone(),
        deps,
        client_events: client.events,
        client_state_saves: client.state_saves,
        visit_throttle: std::sync::Arc::new(vizier_core::utils::rate_limit::RateLimiter::new(
            1,
            std::time::Duration::from_secs(60),
        )),
        share_creates: crate::state::share_creates_limiter(),
        share_misses: crate::state::share_misses_limiter(),
        share_searches: crate::state::share_searches_limiter(),
        connect_attempts_user: crate::state::connect_attempts_limiter(),
        connect_attempts_addr: crate::state::connect_attempts_limiter(),
        share_idempotency: std::sync::Arc::new(parking_lot::Mutex::new(
            std::collections::HashMap::new(),
        )),
    }
}

fn cors_layer(origins: Option<&[String]>) -> CorsLayer {
    let layer = CorsLayer::new()
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([AUTHORIZATION, ACCEPT, CONTENT_TYPE]);
    match origins {
        None => layer.allow_origin(Any),
        Some(list) => layer.allow_origin(tower_http::cors::AllowOrigin::list(
            list.iter().filter_map(|o| o.parse().ok()),
        )),
    }
}

/// Binds `0.0.0.0:{config.port}` and serves [`router`]. The future owns what it needs, so it
/// can be spawned; it resolves only if the listener can't be bound or the server stops.
pub fn serve(
    runtime: &VizierRuntime,
    config: HTTPChannelConfig,
) -> impl Future<Output = vizier_core::Result<()>> + Send + 'static {
    serve_with_shutdown(
        runtime,
        config,
        health::HealthHandle::new(),
        std::future::pending(),
    )
}

/// Serves HTTP until `shutdown` resolves, then stops accepting new connections and drains
/// accepted requests. [`health::HealthHandle::begin_shutdown`] must be called before resolving
/// `shutdown` so readiness changes before admission closes.
pub fn serve_with_shutdown<F>(
    runtime: &VizierRuntime,
    config: HTTPChannelConfig,
    health: health::HealthHandle,
    shutdown: F,
) -> impl Future<Output = vizier_core::Result<()>> + Send + 'static
where
    F: Future<Output = ()> + Send + 'static,
{
    let app = router_with_health(runtime, &config, health.clone());
    async move {
        let listener = tokio::net::TcpListener::bind(format!(
            "{}:{}",
            config.host.as_deref().unwrap_or("0.0.0.0"),
            config.port
        ))
        .await
        .map_err(|e| VizierError(e.to_string()))?;

        health.mark_started();
        tracing::info!("http listening on port {}", config.port);

        // The peer address is what the share-miss limiter keys on (not a header the caller sets).
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
            .with_graceful_shutdown(shutdown)
            .await
            .map_err(|e| VizierError(e.to_string()))
    }
}

/// Serves [`router`] until `closed` resolves, then ends every open connection, WebSockets and
/// unfinished requests included. For a host where a person switches serving off; a server that
/// restarts drains instead, with [`serve_with_shutdown`].
pub fn serve_until_closed<F>(
    runtime: &VizierRuntime,
    config: HTTPChannelConfig,
    closed: F,
) -> impl Future<Output = vizier_core::Result<()>> + Send + 'static
where
    F: Future<Output = ()> + Send + 'static,
{
    use axum::serve::ListenerExt;

    let app = router(runtime, &config);
    async move {
        let listener = tokio::net::TcpListener::bind(format!(
            "{}:{}",
            config.host.as_deref().unwrap_or("0.0.0.0"),
            config.port
        ))
        .await
        .map_err(|e| VizierError(e.to_string()))?;
        tracing::info!("http listening on port {}", config.port);

        let token = tokio_util::sync::CancellationToken::new();
        // Also when this future is dropped before `closed` resolves.
        let _close = token.clone().drop_guard();
        // `tap_io` is what lets a listener of our own keep giving handlers the peer's address.
        let listener = closing::Closing { listener, closed: token }.tap_io(|_| {});
        let serving = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        );
        tokio::select! {
            served = serving.into_future() => served.map_err(|e| VizierError(e.to_string())),
            _ = closed => Ok(()),
        }
    }
}

#[derive(OpenApi)]
#[openapi(
    paths(
        api::v1::ping,
        api::v1::status,
        api::v1::search::run,
        api::v1::overview::overview_counts,
        api::v1::overview::activity,
        api::v1::overview::waiting,
        api::v1::overview::recent,
        api::v1::agents::conversations::list,
        api::v1::agents::conversations::pin,
        api::v1::auth::login,
        api::v1::auth::change_password,
        api::v1::auth::create_api_key,
        api::v1::auth::list_api_keys,
        api::v1::auth::delete_api_key,
        api::v1::agent_changes::list,
        api::v1::connections::list,
        api::v1::connections::preview,
        api::v1::connections::redeem,
        api::v1::connections::unlink,
        api::v1::connections::clear_unverified,
        api::v1::auth::get_my_profile,
        api::v1::auth::update_my_profile,
        api::v1::people::list,
        api::v1::people::card,
        api::v1::rail::get,
        api::v1::rail::put,
        api::v1::agents::list_agents,
        api::v1::agents::create_agent,
        api::v1::agents::agent_detail,
        api::v1::agents::update_agent,
        api::v1::agents::update_profile,
        api::v1::agents::delete_agent,
        api::v1::agents::restart_agent,
        api::v1::agents::dream::dream_nights,
        api::v1::agents::dream::dream_cycles,
        api::v1::agents::memory::list_bundles,
        api::v1::agents::agent_file::export,
        api::v1::agents::agent_file::export_selected,
        api::v1::agents::agent_file::export_summary,
        api::v1::agents::agent_file::import_inspect,
        api::v1::agents::agent_file::import,
        api::v1::agents::agent_usage,
        api::v1::agents::agent_usage_conversation,
        api::v1::agents::agent_usage_calls,
        api::v1::agents::channel::list_topics,
        api::v1::agents::channel::get_topic_history,
        api::v1::agents::channel::get_topic_prompts,
        api::v1::agents::channel::list_topic_files,
        api::v1::agents::channel::promote_topic_file,
        api::v1::agents::channel::delete_topic,
        api::v1::agents::channel::rename_topic,
        api::v1::agents::channel::clear_topic_files,
        api::v1::agents::channel::get_topic_detail,
        api::v1::agents::dream::trigger_dream,
        api::v1::agents::dream::dream_status,
        api::v1::agents::dream::get_dream_journal,
        api::v1::agents::dream::get_dream_entry,
        api::v1::agents::learning::get_learning,
        api::v1::agents::learning::get_learning_entry,
        api::v1::agents::get_sharing,
        api::v1::agents::update_sharing,
        api::v1::agents::health_check,
        api::v1::agents::ping_agent,
        api::v1::embedding::list_local_embedding_models,
        api::v1::agents::artifacts::list_artifacts,
        api::v1::agents::artifacts::activity,
        api::v1::agents::artifacts::artifact_detail,
        api::v1::agents::artifacts::artifact_content,
        api::v1::agents::artifacts::delete_artifact,
        api::v1::agents::link_targets::index_or_search,
        api::v1::agents::link_targets::resolve,
        api::v1::agents::channel::chat,
        api::v1::agents::detached::list_detached_scripts,
        api::v1::agents::detached::get_detached_script,
        api::v1::agents::ui_pages::get_ui_page,
        api::v1::agents::ui_pages::get_ui_page_version,
        api::v1::agents::ui_pages::get_ui_frame_ticket,
        api::v1::agents::ui_pages::ui_frame,
        api::v1::agents::ui_pages::ui_frame_asset,
        api::v1::utils::capabilities,
        api::v1::agents::subagents::list_subagents,
        api::v1::agents::subagents::get_subagent,
        api::v1::agents::subagents::subagent_history,
        api::v1::agents::integrations::list,
        api::v1::agents::integrations::create,
        api::v1::agents::integrations::set_attachment,
        api::v1::agents::integrations::remove,
        api::v1::agents::integrations::get_grants,
        api::v1::agents::integrations::set_grants,
        api::v1::agents::integrations::list_events,
        api::v1::agents::global_servers::list,
        api::v1::agents::global_servers::set,
        api::v1::integrations::get_integration,
        api::v1::integrations::update_integration,
        api::v1::integrations::delete_integration,
        api::v1::integrations::list_kinds,
        api::v1::integrations::kind_icon,
        api::v1::install_integrations::list_kinds,
        api::v1::cleanup::get_cleanup,
        api::v1::cleanup::put_cleanup,
        api::v1::cleanup::preview_cleanup,
        api::v1::cleanup::run_cleanup,
        api::v1::install_integrations::set_kind,
        api::v1::install_integrations::list_servers,
        api::v1::install_integrations::create_server,
        api::v1::install_integrations::update_server,
        api::v1::install_integrations::delete_server,
        api::v1::install_integrations::list_events,
        api::v1::global_secrets::list,
        api::v1::global_secrets::events,
        api::v1::global_secrets::set,
        api::v1::global_secrets::remove,
        api::v1::agents::agent_chat,
        api::v1::agents::agent_btw,
        api::v1::agents::review_action,
        api::v1::agents::core::get_core,
        api::v1::agents::core::update_core,
        api::v1::agents::core::get_core_history,
        api::v1::agents::core::rollback_core,
        api::v1::agents::memory::get_all_memories,
        api::v1::agents::memory::create_memory,
        api::v1::agents::memory::get_memory_detail,
        api::v1::agents::memory::update_memory,
        api::v1::agents::memory::delete_memory,
        api::v1::agents::memory::query_memories,
        api::v1::agents::memory::get_memory_history,
        api::v1::agents::memory::rollback_memory,
        api::v1::agents::secrets::list,
        api::v1::agents::secrets::events,
        api::v1::agents::secrets::set,
        api::v1::agents::secrets::remove,
        api::v1::agents::custom_tools::list,
        api::v1::agents::custom_tools::events,
        api::v1::agents::custom_tools::detail,
        api::v1::agents::custom_tools::edit,
        api::v1::agents::custom_tools::remove,
        api::v1::agents::custom_tools::set_enabled,
        api::v1::agents::custom_tools::versions,
        api::v1::agents::custom_tools::diff,
        api::v1::agents::custom_tools::rollback,
        api::v1::agents::custom_tools::update_category,
        api::v1::agents::task::get_tasks,
        api::v1::agents::task::get_task,
        api::v1::agents::task::create_task,
        api::v1::agents::task::update_task,
        api::v1::agents::task::delete_task,
        api::v1::agents::task::list_runs,
        api::v1::agents::task::get_run_history,
        api::v1::agents::triggers::kinds,
        api::v1::agents::triggers::summary,
        api::v1::agents::triggers::list,
        api::v1::agents::triggers::create,
        api::v1::agents::triggers::read,
        api::v1::agents::triggers::update,
        api::v1::agents::triggers::remove,
        api::v1::agents::triggers::approve,
        api::v1::agents::triggers::replace_secret,
        api::v1::agents::triggers::test,
        api::v1::agents::triggers::events,
        api::v1::agents::triggers::runs,
        api::v1::agents::triggers::run_detail,
        api::v1::hooks::receive,
        api::v1::files::upload_file,
        api::v1::files::download_file,
        api::v1::providers::list_providers,
        api::v1::providers::get_provider,
        api::v1::providers::upsert_provider,
        api::v1::providers::delete_provider,
        api::v1::providers::test_provider,
        api::v1::providers::list_entries,
        api::v1::providers::add_entry,
        api::v1::providers::update_entry,
        api::v1::providers::remove_entry,
        api::v1::providers::sso_sign_in,
        api::v1::providers::sso_accounts,
        api::v1::providers::sso_roles,
        api::v1::providers::sso_sign_out,
        api::v1::providers::custom::list,
        api::v1::providers::custom::create,
        api::v1::providers::custom::update,
        api::v1::providers::custom::remove,
        api::v1::providers::custom::fetch_models,
        api::v1::providers::custom::test,
        api::v1::collections::list,
        api::v1::collections::create,
        api::v1::collections::get_collection,
        api::v1::collections::update,
        api::v1::collections::remove,
        api::v1::catalogue::catalogue_status,
        api::v1::catalogue::list_providers,
        api::v1::catalogue::list_models,
        api::v1::catalogue::get_model,
        api::v1::catalogue::logo,
        api::v1::catalogue::refresh,
        api::v1::catalogue::media_models,
        api::v1::catalogue::refresh_media,
        api::v1::utils::setup_state,
        api::v1::utils::timezone,
        api::v1::notifications::list,
        api::v1::notifications::count,
        api::v1::notifications::set_read,
        api::v1::notifications::read_all,
        api::v1::notifications::chats,
        api::v1::notifications::read_chat,
        api::v1::notifications::stream,
        api::v1::shares::create,
        api::v1::shares::read,
        api::v1::shares::search_people,
        api::v1::shares::list,
        api::v1::shares::revoke,
    ),
    components(
        schemas(
            // What the sockets write: `…/topics/{topic}/ws` and `inbox/stream`.
            vizier_core::transport::frames::TopicFrame,
            vizier_core::service::inbox::InboxFrame,
            crate::models::page::SortOrder,
            vizier_core::storage::share::Audience,
            vizier_core::service::shares::CreateShareRequest,
            vizier_core::service::shares::CreatedShare,
            vizier_core::service::shares::ShareView,
            vizier_core::service::shares::PersonMatch,
            vizier_core::service::shares::ShareListItem,
            vizier_core::catalogue::media::MediaCapability,
            vizier_core::catalogue::media::MediaModelSummary,
            api::v1::catalogue::MediaModels,
            api::v1::collections::CollectionResponse,
            api::v1::collections::CollectionDetailResponse,
            api::v1::collections::CollectionBody,
            vizier_core::service::collections::UsedByAgent,
            vizier_core::service::collections::UsedModel,
            vizier_core::service::collections::RoleRef,
            vizier_core::schema::CollectionModel,
            vizier_core::schema::CollectionKind,
            vizier_core::schema::RealModel,
            vizier_core::schema::Rule,
            vizier_core::schema::RuleWhen,
            api::v1::ServerStatus,
            api::v1::search::SearchAgent,
            api::v1::search::SearchGroup,
            api::v1::search::SearchKind,
            api::v1::search::SearchResponse,
            api::v1::search::SearchResult,
            api::v1::search::SearchTarget,
            api::v1::overview::Overview,
            api::v1::overview::Rank,
            api::v1::overview::ActivityRow,
            api::v1::overview::TodayByKind,
            api::v1::overview::AgentCounts,
            api::v1::overview::WaitingItem,
            api::v1::overview::WaitingKind,
            api::v1::overview::RecentConversation,
            api::v1::agents::conversations::ConversationKind,
            api::v1::agents::conversations::ConversationItem,
            api::v1::agents::conversations::ConversationCounts,
            api::v1::overview::Activity,
            api::v1::agents::conversations::ConversationPage,
            api::v1::agents::conversations::PinRequest,
            api::v1::auth::RoleItem,
            api::v1::agents::AgentListItem,
            api::v1::agents::dream::DreamCycles,
            api::v1::agents::learning::LearningPage,
            api::v1::agents::learning::LearningItem,
            vizier_core::service::learning::ReflectionItem,
            vizier_core::service::learning::DreamItem,
            vizier_core::service::learning::LearningChat,
            vizier_core::service::learning::LearningReview,
            vizier_core::service::learning::LearningItemChange,
            vizier_core::schema::learning::LearningChange,
            vizier_core::schema::learning::ChangeKind,
            vizier_core::schema::learning::ChangeAction,
            api::v1::auth::LoginRequest,
            api::v1::auth::LoginResponse,
            api::v1::auth::ChangePasswordRequest,
            vizier_core::service::platform_links::ConnectCodeRequest,
            vizier_core::service::platform_links::ConnectedAccount,
            vizier_core::service::platform_links::UnverifiedAccount,
            vizier_core::service::platform_links::ConnectionChange,
            vizier_core::service::platform_links::Connections,
            api::v1::auth::UserProfileResponse,
            api::v1::auth::UpdateUserProfileRequest,
            vizier_core::storage::user::Look,
            vizier_core::service::profile::AvatarKind,
            vizier_core::service::people::Person,
            vizier_core::service::people::PersonCard,
            vizier_core::service::people::SharedAgents,
            vizier_core::service::people::SharedAgent,
            vizier_core::service::rail::RailArrangement,
            vizier_core::storage::rail::RailEntry,
            vizier_core::service::rail::RailResponse,
            vizier_core::service::rail::RailUpdate,
            vizier_core::service::platform_links::ConnectPreview,
            vizier_core::service::platform_links::ConnectResult,
            vizier_core::storage::platform_link::LinkAction,
            api::v1::auth::CreateApiKeyRequest,
            api::v1::auth::CreateApiKeyResponse,
            api::v1::auth::ApiKeyResponse,
            vizier_core::schema::AgentSummary,
            api::v1::agents::AgentDetail,
            api::v1::agents::CreateAgentRequest,
            api::v1::agents::CreateAgentTools,
            api::v1::agents::DeleteAgentQuery,
            api::v1::providers::ProviderResponse,
            api::v1::providers::ProfileEntryResponse,
            api::v1::providers::UpsertProviderRequest,
            api::v1::providers::InUse,
            api::v1::providers::usage::UsedBy,
            api::v1::providers::usage::AffectedAgent,
            api::v1::providers::usage::TestResult,
            api::v1::providers::custom::CustomProviderResponse,
            api::v1::providers::custom::CustomProviderBody,
            api::v1::agents::channel::HistoryQuery,
            api::v1::agents::channel::TopicEntry,
            api::v1::agents::channel::PromptMark,
            api::v1::agents::channel::RenameTopicRequest,
            api::v1::agents::ChatRequest,
            api::v1::agents::ChatResponse,
            api::v1::agents::BtwRequest,
            api::v1::agents::BtwResponse,
            vizier_core::service::action_review::ActionReviewRequest,
            vizier_core::service::action_review::ActionReviewResponse,
            api::v1::agents::core::UpdateCoreRequest,
            api::v1::agents::core::CoreContentResponse,
            api::v1::agents::core::CoreUpdateResponse,
            api::v1::agents::core::RollbackRequest,
            api::v1::agents::core::CoreHistoryResponse,
            api::v1::agents::memory::MemoryRollbackRequest,
            api::v1::agents::memory::MemoryHistoryResponse,
            vizier_core::schema::RevisionActor,
            vizier_core::schema::RevisionTrigger,
            vizier_core::schema::RevisionDiff,
            vizier_core::schema::DiffHunk,
            vizier_core::schema::DiffLine,
            vizier_core::schema::RollbackResponse,
            vizier_core::schema::CoreRevisionSummary,
            vizier_core::schema::CoreRevision,
            vizier_core::schema::PaginatedCoreRevisions,
            vizier_core::schema::MemoryRevisionSummary,
            vizier_core::schema::MemoryRevision,
            vizier_core::schema::PaginatedMemoryRevisions,
            api::v1::agents::memory::CreateMemoryRequest,
            api::v1::agents::memory::UpdateMemoryRequest,
            api::v1::agents::memory::QueryMemoryRequest,
            api::v1::agents::memory::MemorySummary,
            api::v1::agents::memory::MemoryDetail,
            vizier_core::schema::Artifact,
            vizier_core::schema::ArtifactKind,
            vizier_core::schema::ArtifactOrigin,
            vizier_core::schema::ArtifactEventAction,
            vizier_core::schema::ArtifactDeleteResult,
            api::v1::agents::artifacts::ArtifactItemView,
            api::v1::agents::artifacts::ArtifactListView,
            api::v1::agents::link_targets::LinkTargets,
            api::v1::agents::link_targets::TaskTarget,
            api::v1::agents::link_targets::SkillTarget,
            api::v1::agents::link_targets::MemoryTargets,
            api::v1::agents::link_targets::DocTarget,
            api::v1::agents::link_targets::ResolveRequest,
            api::v1::agents::link_targets::ResolveLink,
            api::v1::agents::artifacts::ArtifactDetailView,
            api::v1::agents::artifacts::ArtifactActivityView,
            api::v1::agents::artifacts::ArtifactEventView,
            api::v1::agents::artifacts::ArtifactReferenceView,
            api::v1::agents::channel::PromoteFileRequest,
            api::v1::agents::memory::CreateMemoryResponse,
            api::v1::agents::memory::UpdateMemoryResponse,
            api::v1::agents::secrets::SecretItem,
            api::v1::agents::secrets::SecretUse,
            api::v1::agents::secrets::SecretList,
            api::v1::agents::secrets::SecretWriteResponse,
            api::v1::agents::secrets::SetSecretRequest,
            api::v1::agents::secrets::SecretDeleted,
            api::v1::agents::secrets::SecretEventItem,
            api::v1::agents::secrets::SecretEventList,
            api::v1::agents::custom_tools::EditCustomToolRequest,
            api::v1::agents::custom_tools::SetCustomToolEnabledRequest,
            api::v1::agents::custom_tools::RollbackCustomToolRequest,
            api::v1::agents::custom_tools::UpdateCustomToolCategoryRequest,
            api::v1::agents::task::GetTasksQuery,
            api::v1::agents::task::CreateTaskRequest,
            api::v1::agents::task::ScheduleRequest,
            api::v1::agents::task::TaskResponse,
            api::v1::agents::task::RunsQuery,
            api::v1::agents::task::TaskRunResponse,
            api::v1::agents::task::TaskRunsResponse,
            api::v1::agents::triggers::ApproveRequest,
            api::v1::hooks::Accepted,
            vizier_core::service::triggers::TriggerInput,
            vizier_core::service::triggers::TriggerResponse,
            vizier_core::service::triggers::CreatedTrigger,
            vizier_core::service::triggers::KindResponse,
            vizier_core::service::triggers::RunDetail,
            vizier_core::service::triggers::MonitorHealth,
            vizier_core::service::triggers::TriggerSummary,
            vizier_core::schema::Trigger,
            vizier_core::schema::TriggerEvent,
            vizier_core::schema::TriggerRun,
            vizier_core::schema::TriggerRunState,
            vizier_core::schema::EventStatus,
            vizier_core::schema::OverlapPolicy,
            vizier_core::schema::TriageConfig,
            vizier_core::schema::AdmitOutcome,
            crate::models::response::APIResponse<String>,
            crate::models::response::APIResponse<api::v1::auth::LoginResponse>,
            crate::models::response::APIResponse<vizier_core::service::platform_links::Connections>,
            crate::models::response::APIResponse<vizier_core::service::rail::RailResponse>,
            crate::models::response::APIResponse<api::v1::auth::UserProfileResponse>,
            crate::models::response::APIResponse<Vec<vizier_core::service::people::Person>>,
            crate::models::response::APIResponse<vizier_core::service::people::PersonCard>,
            crate::models::response::APIResponse<vizier_core::service::platform_links::ConnectPreview>,
            crate::models::response::APIResponse<vizier_core::service::platform_links::ConnectResult>,
            crate::models::response::APIResponse<api::v1::auth::CreateApiKeyResponse>,
            crate::models::response::APIResponse<Vec<api::v1::auth::ApiKeyResponse>>,
            crate::models::response::APIResponse<Vec<vizier_core::schema::AgentSummary>>,
            crate::models::response::APIResponse<vizier_core::schema::AgentSummary>,
            crate::models::response::APIResponse<api::v1::agents::AgentDetail>,
            crate::models::response::APIResponse<Vec<api::v1::agents::channel::TopicEntry>>,
            crate::models::response::APIResponse<Vec<api::v1::agents::channel::PromptMark>>,
            crate::models::response::APIResponse<api::v1::agents::ChatResponse>,
            crate::models::response::APIResponse<api::v1::agents::core::CoreContentResponse>,
            crate::models::response::APIResponse<api::v1::agents::core::CoreUpdateResponse>,
            crate::models::response::APIResponse<api::v1::agents::core::CoreHistoryResponse>,
            crate::models::response::APIResponse<api::v1::agents::memory::MemoryHistoryResponse>,
            crate::models::response::APIResponse<vizier_core::schema::RollbackResponse>,
            crate::models::response::APIResponse<Vec<api::v1::agents::memory::MemorySummary>>,
            crate::models::response::APIResponse<api::v1::agents::memory::MemoryDetail>,
            crate::models::response::APIResponse<Vec<api::v1::agents::memory::MemoryDetail>>,
            crate::models::response::APIResponse<api::v1::agents::memory::CreateMemoryResponse>,
            crate::models::response::APIResponse<api::v1::agents::memory::UpdateMemoryResponse>,
            crate::models::response::APIResponse<api::v1::agents::task::TaskResponse>,
            crate::models::response::APIResponse<Vec<api::v1::agents::task::TaskResponse>>,
            crate::models::response::APIResponse<api::v1::agents::task::TaskRunsResponse>,
            crate::models::response::APIResponse<api::v1::files::UploadResponse>,
            vizier_core::schema::usage::UsageReport,
            vizier_core::schema::usage::UsageRange,
            vizier_core::schema::usage::UsageSummary,
            vizier_core::schema::usage::FailedTotals,
            vizier_core::schema::usage::PeriodTotals,
            vizier_core::schema::usage::DailyUsage,
            vizier_core::schema::usage::DayActivity,
            vizier_core::schema::usage::BreakdownRow,
            vizier_core::schema::usage::ModelRow,
            vizier_core::schema::usage::ConversationRow,
            vizier_core::schema::usage::UnpricedNote,
            vizier_core::schema::usage::PriceAlternative,
            vizier_core::schema::usage::SourceSummary,
            vizier_core::schema::usage::UsageActivity,
            vizier_core::schema::usage::ConversationUsage,
            vizier_core::schema::usage::CallRow,
            vizier_core::schema::usage::UsageLink,
            vizier_core::schema::usage::UsageLinkKind,
            vizier_core::schema::usage::NoLinkReason,
            vizier_core::schema::SessionHistory,
            api::v1::utils::Capabilities,
            crate::ApiVersion,
            vizier_core::build::Flavour,
            vizier_core::setup::SetupStates,
            vizier_core::setup::SetupState,
            vizier_core::setup::SetupPhase,
            vizier_core::setup::DownloadStatus,
            vizier_core::setup::DownloadKind,
            vizier_core::schema::NotificationCategory,
            vizier_core::schema::NotificationTone,
            vizier_core::schema::NotificationFilter,
            vizier_core::schema::NotificationItem,
            vizier_core::schema::NotificationCounts,
            vizier_core::schema::NotificationPage,
            api::v1::notifications::NotificationReadRequest,
            api::v1::notifications::ChatReadRequest,
            vizier_core::schema::ChatUnread,
            crate::models::response::APIResponse<Vec<vizier_core::schema::ChatUnread>>,
            crate::models::response::APIResponse<vizier_core::schema::NotificationPage>,
            crate::models::response::APIResponse<vizier_core::schema::NotificationCounts>,
            crate::models::response::APIResponse<vizier_core::setup::SetupStates>,
        )
    ),
    info(
        title = "Vizier API",
        version = "1.0.0",
        description = "The REST API of a Vizier server"
    )
)]
struct ApiDoc;

/// Writes the OpenAPI document the server serves at `/openapi.json` to `$VIZIER_OPENAPI_OUT`, so
/// the WebUI's `openapi.json` (and `npm run gen:api`) can be refreshed without running a server:
/// `VIZIER_OPENAPI_OUT=../../webui/openapi.json cargo test -p vizier-http write_openapi -- --ignored`.
#[cfg(test)]
mod openapi_out {
    use utoipa::OpenApi;

    #[test]
    #[ignore = "writes a file; run on demand"]
    fn write_openapi() {
        let path = std::env::var("VIZIER_OPENAPI_OUT").expect("set VIZIER_OPENAPI_OUT");
        let json = super::ApiDoc::openapi().to_pretty_json().unwrap();
        std::fs::write(path, json).unwrap();
    }
}
