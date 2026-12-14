//! `vizier.v1.AgentLinkTargets`: generated from the REST handlers of the same operations.

use tonic::{Request, Response, Status};

use super::{Api, input, pick, serve};
use crate::proto::{self, agent_link_targets_server::AgentLinkTargets};
use service::ResolveRequest;
use vizier_core::service::link_targets as service;
use vizier_http::api::v1::agents::link_targets::*;

pub struct AgentLinkTargetsRpcs(pub Api);

#[tonic::async_trait]
impl AgentLinkTargets for AgentLinkTargetsRpcs {
    async fn list_link_targets(
        &self,
        request: Request<proto::ListLinkTargetsRequest>,
    ) -> Result<Response<proto::ListLinkTargetsResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_link_targets").await?;
        let params: LinkTargetsQuery = pick(&message, &["kind", "q", "limit"])?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::link_targets::index_or_search(
                &self.0.svc,
                &user,
                &agent_id,
                params.kind.as_deref(),
                params.q.as_deref(),
                params.limit,
            )
            .await
        })
        .await
    }

    async fn resolve_link_targets(
        &self,
        request: Request<proto::ResolveLinkTargetsRequest>,
    ) -> Result<Response<proto::ResolveLinkTargetsResponse>, Status> {
        let (user, message) = self.0.caller(request, "resolve_link_targets").await?;
        let body: ResolveRequest = input(&message, &["agent_id"])?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::link_targets::resolve(&self.0.svc, &user, &agent_id, body).await
        })
        .await
    }
}
