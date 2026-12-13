//! `vizier.v1.AgentCustomTools`: generated from the REST handlers of the same operations.

use tonic::{Request, Response, Status};

use super::{Api, input, pick, serve};
use crate::proto::{self, agent_custom_tools_server::AgentCustomTools};
use service::EditCustomToolRequest;
use service::RollbackCustomToolRequest;
use service::SetCustomToolEnabledRequest;
use service::UpdateCustomToolCategoryRequest;
use vizier_core::service::custom_tools as service;
use vizier_http::api::v1::agents::custom_tools::*;

pub struct AgentCustomToolsRpcs(pub Api);

#[tonic::async_trait]
impl AgentCustomTools for AgentCustomToolsRpcs {
    async fn delete_custom_tool(
        &self,
        request: Request<proto::DeleteCustomToolRequest>,
    ) -> Result<Response<proto::DeleteCustomToolResponse>, Status> {
        let (user, message) = self.0.caller(request, "delete_custom_tool").await?;
        let agent_id = message.agent_id;
        let tool = message.tool;
        serve(async {
            match vizier_core::service::custom_tools::delete(&self.0.svc, &user, &agent_id, &tool)
                .await
            {
                Ok(()) => Ok(()),
                Err(e) => Err(e),
            }
        })
        .await
    }

    async fn get_custom_tool(
        &self,
        request: Request<proto::GetCustomToolRequest>,
    ) -> Result<Response<proto::GetCustomToolResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_custom_tool").await?;
        let query: VersionQuery = pick(&message, &["version"])?;
        let agent_id = message.agent_id;
        let tool = message.tool;
        serve(async {
            vizier_core::service::custom_tools::detail(
                &self.0.svc,
                &user,
                &agent_id,
                &tool,
                query.version,
            )
            .await
        })
        .await
    }

    async fn get_custom_tool_diff(
        &self,
        request: Request<proto::GetCustomToolDiffRequest>,
    ) -> Result<Response<proto::GetCustomToolDiffResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_custom_tool_diff").await?;
        let query: DiffQuery = pick(&message, &["from", "to"])?;
        let agent_id = message.agent_id;
        let tool = message.tool;
        serve(async {
            vizier_core::service::custom_tools::diff(
                &self.0.svc,
                &user,
                &agent_id,
                &tool,
                query.from,
                query.to,
            )
            .await
        })
        .await
    }

    async fn list_custom_tool_events(
        &self,
        request: Request<proto::ListCustomToolEventsRequest>,
    ) -> Result<Response<proto::ListCustomToolEventsResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_custom_tool_events").await?;
        let page: PageQuery = pick(&message, &["before", "limit"])?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::custom_tools::events(
                &self.0.svc,
                &user,
                &agent_id,
                page.before,
                page.limit,
            )
            .await
        })
        .await
    }

    async fn list_custom_tool_versions(
        &self,
        request: Request<proto::ListCustomToolVersionsRequest>,
    ) -> Result<Response<proto::ListCustomToolVersionsResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_custom_tool_versions").await?;
        let page: PageQuery = pick(&message, &["before", "limit"])?;
        let agent_id = message.agent_id;
        let tool = message.tool;
        serve(async {
            vizier_core::service::custom_tools::versions(
                &self.0.svc,
                &user,
                &agent_id,
                &tool,
                page.before,
                page.limit,
            )
            .await
        })
        .await
    }

    async fn list_custom_tools(
        &self,
        request: Request<proto::ListCustomToolsRequest>,
    ) -> Result<Response<proto::ListCustomToolsResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_custom_tools").await?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::custom_tools::list(&self.0.svc, &user, &agent_id).await
        })
        .await
    }

    async fn rollback_custom_tool(
        &self,
        request: Request<proto::RollbackCustomToolRequest>,
    ) -> Result<Response<proto::RollbackCustomToolResponse>, Status> {
        let (user, message) = self.0.caller(request, "rollback_custom_tool").await?;
        let body: RollbackCustomToolRequest = input(&message, &["agent_id", "tool"])?;
        let agent_id = message.agent_id;
        let tool = message.tool;
        serve(async {
            vizier_core::service::custom_tools::rollback(&self.0.svc, &user, &agent_id, &tool, body)
                .await
        })
        .await
    }

    async fn set_custom_tool_enabled(
        &self,
        request: Request<proto::SetCustomToolEnabledRequest>,
    ) -> Result<Response<proto::SetCustomToolEnabledResponse>, Status> {
        let (user, message) = self.0.caller(request, "set_custom_tool_enabled").await?;
        let body: SetCustomToolEnabledRequest = input(&message, &["agent_id", "tool"])?;
        let agent_id = message.agent_id;
        let tool = message.tool;
        serve(async {
            vizier_core::service::custom_tools::set_enabled(
                &self.0.svc,
                &user,
                &agent_id,
                &tool,
                body.enabled,
            )
            .await
        })
        .await
    }

    async fn update_custom_tool(
        &self,
        request: Request<proto::UpdateCustomToolRequest>,
    ) -> Result<Response<proto::UpdateCustomToolResponse>, Status> {
        let (user, message) = self.0.caller(request, "update_custom_tool").await?;
        let body: EditCustomToolRequest = input(&message, &["agent_id", "tool"])?;
        let agent_id = message.agent_id;
        let tool = message.tool;
        serve(async {
            vizier_core::service::custom_tools::edit(&self.0.svc, &user, &agent_id, &tool, body)
                .await
        })
        .await
    }

    async fn update_custom_tool_category(
        &self,
        request: Request<proto::UpdateCustomToolCategoryRequest>,
    ) -> Result<Response<proto::UpdateCustomToolCategoryResponse>, Status> {
        let (user, message) = self
            .0
            .caller(request, "update_custom_tool_category")
            .await?;
        let body: UpdateCustomToolCategoryRequest = input(&message, &["agent_id", "name"])?;
        let agent_id = message.agent_id;
        let name = message.name;
        serve(async {
            vizier_core::service::custom_tools::update_category(
                &self.0.svc,
                &user,
                &agent_id,
                &name,
                body,
            )
            .await
        })
        .await
    }
}
