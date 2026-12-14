//! `vizier.v1.AgentSecrets`: generated from the REST handlers of the same operations.

use tonic::{Request, Response, Status};

use tonic::codegen::http::StatusCode;

use super::{Api, input, pick, refusal, serve};
use crate::proto::{self, agent_secrets_server::AgentSecrets};
use service::SetSecretRequest;
use vizier_core::service::secrets as service;
use vizier_http::api::v1::agents::secrets::*;

pub struct AgentSecretsRpcs(pub Api);

#[tonic::async_trait]
impl AgentSecrets for AgentSecretsRpcs {
    async fn delete_agent_secret(
        &self,
        request: Request<proto::DeleteAgentSecretRequest>,
    ) -> Result<Response<proto::DeleteAgentSecretResponse>, Status> {
        let (user, message) = self.0.caller(request, "delete_agent_secret").await?;
        let agent_id = message.agent_id;
        let name = message.name;
        serve(async {
            vizier_core::service::secrets::delete(&self.0.svc, &user, &agent_id, &name).await
        })
        .await
    }

    async fn list_agent_secret_events(
        &self,
        request: Request<proto::ListAgentSecretEventsRequest>,
    ) -> Result<Response<proto::ListAgentSecretEventsResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_agent_secret_events").await?;
        let query: EventsQuery = pick(&message, &["limit"])?;
        let agent_id = message.agent_id;
        serve(async {
            match vizier_core::service::secrets::events(&self.0.svc, &user, &agent_id, query.limit)
                .await
            {
                Ok(items) => Ok(SecretEventList { items }),
                Err(e) => Err(e),
            }
        })
        .await
    }

    async fn list_agent_secrets(
        &self,
        request: Request<proto::ListAgentSecretsRequest>,
    ) -> Result<Response<proto::ListAgentSecretsResponse>, Status> {
        let (user, msg_in) = self.0.caller(request, "list_agent_secrets").await?;
        let paging: vizier_core::service::page::ListQuery = pick(
            &msg_in,
            &["q", "filter", "sort", "order", "offset", "limit"],
        )?;
        let agent_id = msg_in.agent_id;
        serve(async {
            let items =
                match vizier_core::service::secrets::list(&self.0.svc, &user, &agent_id).await {
                    Ok(items) => items,
                    Err(e) => return Err(e),
                };
            if !paging.is_paged() {
                return Ok(SecretList {
                    items,
                    total: None,
                    counts: None,
                });
            }
            match vizier_core::service::page::paginate(
                items,
                &vizier_core::service::secrets::SecretListing,
                &paging,
            ) {
                Ok(page) => Ok(SecretList {
                    items: page.items,
                    total: Some(page.total),
                    counts: Some(page.counts),
                }),
                Err(e) => Err(refusal(StatusCode::BAD_REQUEST, e.message().to_string())),
            }
        })
        .await
    }

    async fn set_agent_secret(
        &self,
        request: Request<proto::SetAgentSecretRequest>,
    ) -> Result<Response<proto::SetAgentSecretResponse>, Status> {
        let (user, message) = self.0.caller(request, "set_agent_secret").await?;
        let req: SetSecretRequest = input(&message, &["agent_id", "name"])?;
        let agent_id = message.agent_id;
        let name = message.name;
        serve(async {
            vizier_core::service::secrets::set(&self.0.svc, &user, &agent_id, &name, &req.value)
                .await
        })
        .await
    }
}
