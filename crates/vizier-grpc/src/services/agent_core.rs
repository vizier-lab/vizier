//! `vizier.v1.AgentCore`: an agent's core document and its history.

use tonic::{Request, Response, Status};
use vizier_core::service::core;

use super::{Api, answer, input};
use crate::proto::{self, agent_core_server::AgentCore};

pub struct AgentCoreRpcs(pub Api);

#[tonic::async_trait]
impl AgentCore for AgentCoreRpcs {
    async fn get_agent_core(
        &self,
        request: Request<proto::GetAgentCoreRequest>,
    ) -> Result<Response<proto::GetAgentCoreResponse>, Status> {
        let (who, req) = self.0.caller(request, "get_agent_core").await?;
        answer(core::get(&self.0.svc, &who, &req.agent_id).await)
    }

    async fn update_agent_core(
        &self,
        request: Request<proto::UpdateAgentCoreRequest>,
    ) -> Result<Response<proto::UpdateAgentCoreResponse>, Status> {
        let (who, req) = self.0.caller(request, "update_agent_core").await?;
        let body: core::UpdateCoreRequest = input(&req, &["agent_id"])?;
        answer(core::update(&self.0.svc, &who, &req.agent_id, body).await)
    }

    async fn list_agent_core_history(
        &self,
        request: Request<proto::ListAgentCoreHistoryRequest>,
    ) -> Result<Response<proto::ListAgentCoreHistoryResponse>, Status> {
        let (who, req) = self.0.caller(request, "list_agent_core_history").await?;
        let query: core::CoreHistoryQuery = input(&req, &["agent_id"])?;
        answer(core::history(&self.0.svc, &who, &req.agent_id, query).await)
    }

    async fn rollback_agent_core(
        &self,
        request: Request<proto::RollbackAgentCoreRequest>,
    ) -> Result<Response<proto::RollbackAgentCoreResponse>, Status> {
        let (who, req) = self.0.caller(request, "rollback_agent_core").await?;
        let body: core::RollbackRequest = input(&req, &["agent_id"])?;
        answer(core::rollback(&self.0.svc, &who, &req.agent_id, body).await)
    }
}
