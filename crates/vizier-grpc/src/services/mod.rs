//! One handler per rpc, one file per service. Each resolves the caller, converts the request
//! into the core input, calls the same `vizier_core::service` function as its REST handler and
//! converts the result.

use serde::{Serialize, de::DeserializeOwned};
use tonic::{Request, Response, Status};
use vizier_core::auth::Principal;
use vizier_core::dependencies::VizierDependencies;
use vizier_core::service::{ServiceError, Services};

mod agent_artifacts;
mod agent_core;
mod agent_custom_tools;
mod agent_dream;
mod agent_integrations;
mod agent_learning;
mod agent_link_targets;
mod agent_memory;
mod agent_secrets;
mod agent_tasks;
mod agents;
mod apps;
mod auth;
mod blob;
mod catalogue;
mod chat;
mod cleanup;
mod custom_providers;
mod files;
mod inbox;
mod install_integrations;
mod integrations;
mod live;
mod notifications;
mod overview;
mod providers;
mod search;
mod server;
mod shares;
mod topics;
mod triggers;

use vizier_core::utils::rate_limit::RateLimiter;

use crate::auth::Authenticator;
use crate::convert;

/// What every handler shares. Cheap to clone.
#[derive(Clone)]
pub struct Api {
    pub(crate) svc: std::sync::Arc<Services>,
    pub(crate) auth: Authenticator,
    pub(crate) deps: VizierDependencies,
    pub(crate) limits: std::sync::Arc<Limits>,
}

/// The rate limits REST keeps per process, kept apart for this gateway with the same sizes.
pub(crate) struct Limits {
    pub share_creates: std::sync::Arc<RateLimiter>,
    /// Refused share reads and webhook misses, per address (one bucket, as over REST).
    pub misses: std::sync::Arc<RateLimiter>,
    pub share_searches: std::sync::Arc<RateLimiter>,
    pub connect_user: std::sync::Arc<RateLimiter>,
    pub connect_address: std::sync::Arc<RateLimiter>,
    /// What a chat stream's client may send, shared by every stream of this gateway.
    pub client: vizier_http::api::v1::agents::channel::ClientLimits,
}

impl Limits {
    fn new() -> Self {
        Self {
            share_creates: vizier_http::share_creates_limiter(),
            misses: vizier_http::share_misses_limiter(),
            share_searches: vizier_http::share_searches_limiter(),
            connect_user: vizier_http::connect_attempts_limiter(),
            connect_address: vizier_http::connect_attempts_limiter(),
            client: vizier_http::api::v1::agents::channel::ClientLimits::standard(),
        }
    }
}

/// `RESOURCE_EXHAUSTED` with the wait in a `retry-after` entry, as REST's `Retry-After`.
pub(crate) fn too_many(limiter: &RateLimiter, key: &str, message: &str) -> Status {
    let wait = limiter.retry_after(key).map_or(60, |d| d.as_secs().max(1));
    let envelope = serde_json::json!({
        "status": 429,
        "message": message,
        "data": { "error": "rate_limited", "retry_after_secs": wait },
    });
    let mut status =
        crate::status::with_envelope(tonic::Code::ResourceExhausted, message, &envelope);
    if let Ok(value) = wait.to_string().parse() {
        status.metadata_mut().insert("retry-after", value);
    }
    status
}

impl Api {
    pub fn new(deps: VizierDependencies) -> Result<Self, String> {
        let auth = Authenticator::new(&deps)?;
        Ok(Self::with_auth(deps, auth))
    }

    pub fn with_auth(deps: VizierDependencies, auth: Authenticator) -> Self {
        Self {
            svc: std::sync::Arc::new(Services::new(deps.clone())),
            auth,
            deps,
            limits: std::sync::Arc::new(Limits::new()),
        }
    }

    /// The address a call came from: the peer, or what a trusted proxy says in
    /// `x-forwarded-for`, as REST decides it.
    pub(crate) fn address<T>(&self, request: &Request<T>) -> String {
        let headers = request.metadata().clone().into_headers();
        vizier_http::api::v1::shares::client_address(
            request.remote_addr().map(|a| a.ip()),
            &headers,
            &self.deps.config.trusted_proxies,
        )
    }

    /// The HTTP channel's settings, which sign tokens; refused when the channel is off, as over REST.
    pub(crate) fn http_config(
        &self,
    ) -> Result<vizier_core::config::HTTPChannelConfig, ServiceError> {
        self.deps
            .config
            .channels
            .http
            .clone()
            .ok_or_else(|| ServiceError::Internal("HTTP channel not configured".into()))
    }

    /// One connect-code attempt by `who` from `address`; refused past 10 per 10 minutes for either.
    pub(crate) fn connect_attempt(&self, who: &Principal, address: &str) -> Result<(), Status> {
        for (limiter, key) in [
            (&self.limits.connect_user, who.user_id.as_str()),
            (&self.limits.connect_address, address),
        ] {
            if !limiter.check(key) {
                return Err(too_many(
                    limiter,
                    key,
                    "Too many attempts. Try again later.",
                ));
            }
        }
        Ok(())
    }

    /// Refuses every app call where apps are off, before asking who calls, as REST's app routes do.
    pub(crate) fn apps_on(&self) -> Result<(), Status> {
        match vizier_core::apps::enabled(&self.deps) {
            true => Ok(()),
            false => Err(crate::status::status(&ServiceError::NotFound(
                "not found".into(),
            ))),
        }
    }

    /// The caller of an operation that needs one, and the request's message.
    pub(crate) async fn caller<T>(
        &self,
        request: Request<T>,
        operation_id: &str,
    ) -> Result<(Principal, T), Status> {
        let caller = self.auth.require(request.metadata(), operation_id).await?;
        Ok((caller.principal, request.into_inner()))
    }

    /// The caller of an operation open to anyone, when there is one.
    pub(crate) async fn maybe_caller<T>(
        &self,
        request: Request<T>,
        operation_id: &str,
    ) -> Result<(Option<Principal>, T), Status> {
        let caller = self.auth.caller(request.metadata(), operation_id).await?;
        Ok((caller.map(|c| c.principal), request.into_inner()))
    }
}

/// A service result as the reply: `{ "data": value }` converted into the message, or the error's
/// status with its REST envelope.
pub(crate) fn answer<C: Serialize, P: DeserializeOwned + prost::Message + prost::Name + Default>(
    result: Result<C, ServiceError>,
) -> Result<Response<P>, Status> {
    match result {
        Ok(value) => match convert::reply(&value) {
            Ok(reply) => Ok(Response::new(reply)),
            // A list operation answers one page (`items`, `total`, `counts`) when asked for a
            // `limit`; where its reply holds a plain list, the page's items are the answer.
            Err(e) => match serde_json::to_value(&value)
                .ok()
                .and_then(|v| v.get("items").cloned())
            {
                Some(items) => Ok(Response::new(convert::reply(&items)?)),
                None => Err(e.into()),
            },
        },
        Err(e) => Err(crate::status::status(&e)),
    }
}

/// [`refusal`] from a bare HTTP status code.
pub(crate) fn refusal_status(status: u16, message: &str) -> ServiceError {
    match tonic::codegen::http::StatusCode::from_u16(status) {
        Ok(status) => refusal(status, message),
        Err(_) => ServiceError::Internal(message.into()),
    }
}

/// A refusal REST builds from a bare status and message, as a service error of that status.
pub(crate) fn refusal(
    status: tonic::codegen::http::StatusCode,
    message: impl Into<String>,
) -> ServiceError {
    let message = message.into();
    match status.as_u16() {
        401 => ServiceError::Unauthorized(message),
        403 => ServiceError::Forbidden(message),
        404 => ServiceError::NotFound(message),
        413 => ServiceError::TooLarge(message),
        429 => ServiceError::RateLimited(message),
        503 => ServiceError::Unavailable(message),
        s if s >= 500 => ServiceError::Internal(message),
        s => ServiceError::Invalid {
            status: s,
            message,
            code: None,
        },
    }
}

/// [`answer`] for a handler written as one block whose `?` gives service errors.
pub(crate) async fn serve<C: Serialize, P: DeserializeOwned + prost::Message + prost::Name + Default>(
    work: impl Future<Output = Result<C, ServiceError>>,
) -> Result<Response<P>, Status> {
    answer(work.await)
}

/// Only the `names` fields of a request message, as a core input type: a REST query string
/// read from the request beside its body fields.
pub(crate) fn pick<P, C>(message: &P, names: &[&str]) -> Result<C, Status>
where
    P: prost::Name + Serialize,
    C: DeserializeOwned,
{
    let mut value = convert::request_json(message).map_err(convert::ConvertError::Request)?;
    if let serde_json::Value::Object(map) = &mut value {
        map.retain(|k, _| names.contains(&k.as_str()));
    }
    Ok(serde_json::from_value(value).map_err(|e| convert::ConvertError::Request(e.to_string()))?)
}

/// A request message's fields, `params` left out, as the raw JSON body REST would read; empty
/// when no field is set, as an absent REST body.
pub(crate) fn body_bytes<P>(message: &P, params: &[&str]) -> Result<Vec<u8>, Status>
where
    P: prost::Name + Serialize,
{
    let mut value = convert::request_json(message).map_err(convert::ConvertError::Request)?;
    if let serde_json::Value::Object(map) = &mut value {
        map.retain(|k, v| !params.contains(&k.as_str()) && !v.is_null());
        if map.is_empty() {
            return Ok(vec![]);
        }
    }
    serde_json::to_vec(&value).map_err(|e| Status::internal(e.to_string()))
}

/// The request message's `body` field (a REST body that is not an object) as a core type.
pub(crate) fn body_field<P, C>(message: &P) -> Result<C, Status>
where
    P: prost::Name + Serialize,
    C: DeserializeOwned,
{
    let value = convert::request_json(message).map_err(convert::ConvertError::Request)?;
    let body = value
        .get("body")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    Ok(serde_json::from_value(body).map_err(|e| convert::ConvertError::Request(e.to_string()))?)
}

/// A request message's fields as a core input type (path parameters left out by name).
pub(crate) fn input<P, C>(message: &P, params: &[&str]) -> Result<C, Status>
where
    P: prost::Name + Serialize,
    C: DeserializeOwned,
{
    Ok(convert::body_to_core(message, params)?)
}

/// A list answer as REST gives it: the plain array without a `limit`, one page (items, total
/// and counts) with one. A bad filter is refused with its code as the message.
pub(crate) fn listed<T, L>(
    items: Vec<T>,
    listing: &L,
    query: &vizier_core::service::page::ListQuery,
) -> Result<serde_json::Value, ServiceError>
where
    T: Serialize,
    L: vizier_core::service::page::Listing<T>,
{
    use vizier_core::service::page::{Listed, list};
    let listed =
        list(items, listing, query).map_err(|e| ServiceError::invalid(e.message().to_string()))?;
    let value = match listed {
        Listed::All(items) => serde_json::to_value(items),
        Listed::Page(page) => serde_json::to_value(page),
    };
    value.map_err(|e| ServiceError::Internal(e.to_string()))
}

/// The largest message a call may carry: uploads travel inline, as over REST.
const MAX_MESSAGE: usize = 64 * 1024 * 1024;

/// A generated server with the message size limits every service shares.
macro_rules! limited {
    ($server:expr) => {
        $server
            .max_decoding_message_size(MAX_MESSAGE)
            .max_encoding_message_size(MAX_MESSAGE)
    };
}

/// Every service, added to `router`.
pub fn add_all(
    router: tonic::transport::server::Router,
    api: &Api,
) -> tonic::transport::server::Router {
    use crate::proto::*;
    router
        .add_service(limited!(agent_artifacts_server::AgentArtifactsServer::new(
            agent_artifacts::AgentArtifactsRpcs(api.clone())
        )))
        .add_service(limited!(agent_core_server::AgentCoreServer::new(
            agent_core::AgentCoreRpcs(api.clone())
        )))
        .add_service(limited!(
            agent_custom_tools_server::AgentCustomToolsServer::new(
                agent_custom_tools::AgentCustomToolsRpcs(api.clone())
            )
        ))
        .add_service(limited!(agent_dream_server::AgentDreamServer::new(
            agent_dream::AgentDreamRpcs(api.clone())
        )))
        .add_service(limited!(agent_learning_server::AgentLearningServer::new(
            agent_learning::AgentLearningRpcs(api.clone())
        )))
        .add_service(limited!(
            agent_integrations_server::AgentIntegrationsServer::new(
                agent_integrations::AgentIntegrationsRpcs(api.clone())
            )
        ))
        .add_service(limited!(
            agent_link_targets_server::AgentLinkTargetsServer::new(
                agent_link_targets::AgentLinkTargetsRpcs(api.clone())
            )
        ))
        .add_service(limited!(agent_memory_server::AgentMemoryServer::new(
            agent_memory::AgentMemoryRpcs(api.clone())
        )))
        .add_service(limited!(agent_secrets_server::AgentSecretsServer::new(
            agent_secrets::AgentSecretsRpcs(api.clone())
        )))
        .add_service(limited!(agent_tasks_server::AgentTasksServer::new(
            agent_tasks::AgentTasksRpcs(api.clone())
        )))
        .add_service(limited!(agents_server::AgentsServer::new(
            agents::AgentsRpcs(api.clone())
        )))
        .add_service(limited!(apps_server::AppsServer::new(apps::AppsRpcs(
            api.clone()
        ))))
        .add_service(limited!(auth_server::AuthServer::new(auth::AuthRpcs(
            api.clone()
        ))))
        .add_service(limited!(catalogue_server::CatalogueServer::new(
            catalogue::CatalogueRpcs(api.clone())
        )))
        .add_service(limited!(chat_server::ChatServer::new(chat::ChatRpcs(
            api.clone()
        ))))
        .add_service(limited!(cleanup_server::CleanupServer::new(
            cleanup::CleanupRpcs(api.clone())
        )))
        .add_service(limited!(
            custom_providers_server::CustomProvidersServer::new(
                custom_providers::CustomProvidersRpcs(api.clone())
            )
        ))
        .add_service(limited!(files_server::FilesServer::new(files::FilesRpcs(
            api.clone()
        ))))
        .add_service(limited!(inbox_server::InboxServer::new(inbox::InboxRpcs(
            api.clone()
        ))))
        .add_service(limited!(
            install_integrations_server::InstallIntegrationsServer::new(
                install_integrations::InstallIntegrationsRpcs(api.clone())
            )
        ))
        .add_service(limited!(integrations_server::IntegrationsServer::new(
            integrations::IntegrationsRpcs(api.clone())
        )))
        .add_service(limited!(notifications_server::NotificationsServer::new(
            notifications::NotificationsRpcs(api.clone())
        )))
        .add_service(limited!(overview_server::OverviewServer::new(
            overview::OverviewRpcs(api.clone())
        )))
        .add_service(limited!(providers_server::ProvidersServer::new(
            providers::ProvidersRpcs(api.clone())
        )))
        .add_service(limited!(search_server::SearchServer::new(
            search::SearchRpcs(api.clone())
        )))
        .add_service(limited!(server_server::ServerServer::new(
            server::ServerRpcs(api.clone())
        )))
        .add_service(limited!(shares_server::SharesServer::new(
            shares::SharesRpcs(api.clone())
        )))
        .add_service(limited!(topics_server::TopicsServer::new(
            topics::TopicsRpcs(api.clone())
        )))
        .add_service(limited!(triggers_server::TriggersServer::new(
            triggers::TriggersRpcs(api.clone())
        )))
}
