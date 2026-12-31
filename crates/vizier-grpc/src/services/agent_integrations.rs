//! `vizier.v1.AgentIntegrations`: generated from the REST handlers of the same operations.

use tonic::{Request, Response, Status};

use tonic::codegen::http::StatusCode;

use super::{Api, input, pick, refusal, serve};
use crate::proto::{self, agent_integrations_server::AgentIntegrations};
use service::SetGrants;
use vizier_core::service::integrations as service;
use vizier_http::api::v1::agents::integrations::*;
use vizier_http::api::v1::integrations::FamilyQuery;

pub struct AgentIntegrationsRpcs(pub Api);

#[tonic::async_trait]
impl AgentIntegrations for AgentIntegrationsRpcs {
    async fn create_agent_integration(
        &self,
        request: Request<proto::CreateAgentIntegrationRequest>,
    ) -> Result<Response<proto::CreateAgentIntegrationResponse>, Status> {
        let (user, message) = self.0.caller(request, "create_agent_integration").await?;
        let body: CreateIntegration = input(&message, &["agent_id"])?;
        let agent_id = message.agent_id;
        serve(async {
            let input = vizier_core::service::integrations::CreateIntegration {
                kind: body.kind,
                name: body.name,
                settings: body.settings,
                enabled: body.enabled,
            };
            vizier_core::service::integrations::create(&self.0.svc, &user, &agent_id, input).await
        })
        .await
    }

    async fn get_agent_integration_grants(
        &self,
        request: Request<proto::GetAgentIntegrationGrantsRequest>,
    ) -> Result<Response<proto::GetAgentIntegrationGrantsResponse>, Status> {
        let (user, message) = self
            .0
            .caller(request, "get_agent_integration_grants")
            .await?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::integrations::grants(&self.0.svc, &user, &agent_id).await
        })
        .await
    }

    async fn list_agent_integration_events(
        &self,
        request: Request<proto::ListAgentIntegrationEventsRequest>,
    ) -> Result<Response<proto::ListAgentIntegrationEventsResponse>, Status> {
        let (user, message) = self
            .0
            .caller(request, "list_agent_integration_events")
            .await?;
        let query: EventsQuery = pick(&message, &["integration_id", "before", "limit"])?;
        let agent_id = message.agent_id;
        serve(async {
            match vizier_core::service::integrations::events(
                &self.0.svc,
                &user,
                &agent_id,
                query.integration_id.as_deref(),
                query.before.as_deref(),
                query.limit,
            )
            .await
            {
                Ok(page) => Ok(page),
                Err(e) => Err(e),
            }
        })
        .await
    }

    async fn list_agent_integrations(
        &self,
        request: Request<proto::ListAgentIntegrationsRequest>,
    ) -> Result<Response<proto::ListAgentIntegrationsResponse>, Status> {
        let (user, msg_in) = self.0.caller(request, "list_agent_integrations").await?;
        let query: FamilyQuery = pick(
            &msg_in,
            &["family", "q", "filter", "sort", "order", "offset", "limit"],
        )?;
        let paging: vizier_core::service::page::ListQuery = pick(
            &msg_in,
            &["family", "q", "filter", "sort", "order", "offset", "limit"],
        )?;
        let agent_id = msg_in.agent_id;
        serve(async {
            let listing = match vizier_core::service::integrations::list(
                &self.0.svc,
                &user,
                &agent_id,
                query.family,
            )
            .await
            {
                Ok(listing) => listing,
                Err(e) => return Err(e),
            };
            let (can_manage, items) = (listing.can_manage, listing.items);
            if paging.is_paged()
                && query.family == Some(vizier_core::schema::IntegrationFamily::Mcp)
            {
                return match vizier_core::service::page::paginate(
                    items,
                    &vizier_core::service::integrations::McpListing,
                    &paging,
                ) {
                    Ok(page) => Ok(IntegrationList {
                        family: query.family,
                        can_manage,
                        items: page.items,
                        total: Some(page.total),
                        counts: Some(page.counts),
                    }),
                    Err(e) => Err(refusal(StatusCode::BAD_REQUEST, e.message().to_string())),
                };
            }
            Ok(IntegrationList {
                family: query.family,
                can_manage,
                items,
                total: None,
                counts: None,
            })
        })
        .await
    }

    async fn list_agent_global_servers(
        &self,
        request: Request<proto::ListAgentGlobalServersRequest>,
    ) -> Result<Response<proto::ListAgentGlobalServersResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_agent_global_servers").await?;
        serve(service::list_global_servers(
            &self.0.svc,
            &user,
            &message.agent_id,
        ))
        .await
    }

    async fn set_agent_global_server(
        &self,
        request: Request<proto::SetAgentGlobalServerRequest>,
    ) -> Result<Response<proto::SetAgentGlobalServerResponse>, Status> {
        let (user, message) = self.0.caller(request, "set_agent_global_server").await?;
        serve(service::set_global_server(
            &self.0.svc,
            &user,
            &message.agent_id,
            &message.server_id,
            message.connected,
        ))
        .await
    }

    async fn set_agent_default_addon(
        &self,
        request: Request<proto::SetAgentDefaultAddonRequest>,
    ) -> Result<Response<proto::SetAgentDefaultAddonResponse>, Status> {
        let (user, message) = self.0.caller(request, "set_agent_default_addon").await?;
        serve(service::set_default_addon(
            &self.0.svc,
            &user,
            &message.agent_id,
            &message.kind,
            message.on,
        ))
        .await
    }

    async fn remove_agent_integration(
        &self,
        request: Request<proto::RemoveAgentIntegrationRequest>,
    ) -> Result<Response<proto::RemoveAgentIntegrationResponse>, Status> {
        let (user, message) = self.0.caller(request, "remove_agent_integration").await?;
        let agent_id = message.agent_id;
        let integration_id = message.integration_id;
        serve(async {
            vizier_core::service::integrations::remove(
                &self.0.svc,
                &user,
                &agent_id,
                &integration_id,
            )
            .await
        })
        .await
    }

    async fn set_agent_integration_attachment(
        &self,
        request: Request<proto::SetAgentIntegrationAttachmentRequest>,
    ) -> Result<Response<proto::SetAgentIntegrationAttachmentResponse>, Status> {
        let (user, message) = self
            .0
            .caller(request, "set_agent_integration_attachment")
            .await?;
        let body: AttachmentBody = input(&message, &["agent_id", "integration_id"])?;
        let agent_id = message.agent_id;
        let integration_id = message.integration_id;
        serve(async {
            vizier_core::service::integrations::set_attachment(
                &self.0.svc,
                &user,
                &agent_id,
                &integration_id,
                body.attached,
            )
            .await
        })
        .await
    }

    async fn set_agent_integration_grants(
        &self,
        request: Request<proto::SetAgentIntegrationGrantsRequest>,
    ) -> Result<Response<proto::SetAgentIntegrationGrantsResponse>, Status> {
        let (user, message) = self
            .0
            .caller(request, "set_agent_integration_grants")
            .await?;
        let body: SetGrants = input(&message, &["agent_id"])?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::integrations::set_grants(
                &self.0.svc,
                &user,
                &agent_id,
                &body.changes(),
            )
            .await
        })
        .await
    }
}
