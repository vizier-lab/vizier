//! `vizier.v1.Agents`: generated from the REST handlers of the same operations.

use tonic::{Request, Response, Status};

use super::{Api, body_field, input, listed, pick, serve};
use crate::proto::{self, agents_server::Agents};
use vizier_core::service::agents::UpdateProfileRequest;
use vizier_core::service::agents::UpdateSharingRequest;
use vizier_http::api::v1::agent_changes::*;
use vizier_http::api::v1::agents::conversations::*;
use vizier_http::api::v1::agents::*;

pub struct AgentsRpcs(pub Api);

/// An uploaded file, written to a temp file the import reads and removes when done. An empty
/// one is refused as REST refuses a form without a file.
fn spooled(bytes: &[u8]) -> Result<tempfile::NamedTempFile, vizier_core::service::ServiceError> {
    use std::io::Write;
    if bytes.is_empty() {
        return Err(vizier_core::service::ServiceError::invalid("the upload needs a 'file' part"));
    }
    let internal = |e: std::io::Error| vizier_core::service::ServiceError::Internal(e.to_string());
    let mut file = tempfile::NamedTempFile::new().map_err(internal)?;
    file.write_all(bytes).map_err(internal)?;
    file.flush().map_err(internal)?;
    Ok(file)
}

impl AgentsRpcs {
    /// Both exports: the file made from `choice`, as one stream.
    async fn export(
        &self,
        user: &vizier_core::auth::Principal,
        agent_id: &str,
        choice: Result<vizier_core::agent_file::ExportChoice, vizier_core::service::ServiceError>,
    ) -> Result<Response<tonic::codegen::BoxStream<proto::BlobChunk>>, Status> {
        let exported = async { vizier_core::service::agent_file::export(&self.0.svc, user, agent_id, &choice?).await }
            .await
            .map_err(|e| crate::status::status(&e))?;
        // The archive is built whole before it is sent, so it is read into memory; a range isn't
        // offered, as REST offers none.
        let data = tokio::fs::read(exported.file.path()).await.map_err(|e| Status::internal(e.to_string()))?;
        Ok(Response::new(super::blob::bytes(exported.content_type, Some(exported.file_name.clone()), data)))
    }
}

#[tonic::async_trait]
impl Agents for AgentsRpcs {
    async fn agent_export(
        &self,
        request: Request<proto::AgentExportRequest>,
    ) -> Result<Response<tonic::codegen::BoxStream<proto::BlobChunk>>, Status> {
        use vizier_core::service::agent_file as service;
        let (user, req) = self.0.caller(request, "agent_export").await?;
        let choice = service::export_choice(req.parts.as_deref(), req.schedules.as_deref(), req.triggers.as_deref());
        self.export(&user, &req.agent_id, choice).await
    }

    async fn agent_export_selected(
        &self,
        request: Request<proto::AgentExportSelectedRequest>,
    ) -> Result<Response<tonic::codegen::BoxStream<proto::BlobChunk>>, Status> {
        let (user, req) = self.0.caller(request, "agent_export_selected").await?;
        let choice = vizier_core::service::agent_file::export_selection(input(&req, &["agent_id", "range"])?);
        self.export(&user, &req.agent_id, choice).await
    }

    async fn agent_export_summary(
        &self,
        request: Request<proto::AgentExportSummaryRequest>,
    ) -> Result<Response<proto::AgentExportSummaryResponse>, Status> {
        let (user, req) = self.0.caller(request, "agent_export_summary").await?;
        serve(async { vizier_core::service::agent_file::summary(&self.0.svc, &user, &req.agent_id).await }).await
    }

    async fn agent_import_inspect(
        &self,
        request: Request<proto::AgentImportInspectRequest>,
    ) -> Result<Response<proto::AgentImportInspectResponse>, Status> {
        let (user, req) = self.0.caller(request, "agent_import_inspect").await?;
        serve(async {
            vizier_core::access::require(&user, vizier_core::access::perm::CREATE)?;
            let file = spooled(&req.file)?;
            vizier_core::service::agent_file::inspect(&self.0.svc, &user, file.path()).await
        })
        .await
    }

    async fn agent_import(
        &self,
        request: Request<proto::AgentImportRequest>,
    ) -> Result<Response<proto::AgentImportResponse>, Status> {
        use vizier_core::service::agent_file as service;
        let (user, req) = self.0.caller(request, "agent_import").await?;
        serve(async {
            vizier_core::access::require(&user, vizier_core::access::perm::CREATE)?;
            let file = spooled(&req.file)?;
            let choices = service::import_choices(req.choices.as_deref())?;
            service::import(&self.0.svc, &user, file.path(), choices).await
        })
        .await
    }

    async fn check_agents_health(
        &self,
        request: Request<proto::CheckAgentsHealthRequest>,
    ) -> Result<Response<proto::CheckAgentsHealthResponse>, Status> {
        let (user, _) = self.0.caller(request, "check_agents_health").await?;
        serve(async { vizier_core::service::agents::health(&self.0.svc, &user).await }).await
    }

    async fn create_agent(
        &self,
        request: Request<proto::CreateAgentRpcRequest>,
    ) -> Result<Response<proto::CreateAgentResponse>, Status> {
        let (user, message) = self.0.caller(request, "create_agent").await?;
        let body: serde_json::Value = input(&message, &[])?;
        serve(async {
            let body = vizier_core::service::agents::parse_body(body)?;
            vizier_core::service::agents::create(&self.0.svc, &user, body).await
        })
        .await
    }

    async fn delete_agent(
        &self,
        request: Request<proto::DeleteAgentRequest>,
    ) -> Result<Response<proto::DeleteAgentResponse>, Status> {
        let (user, message) = self.0.caller(request, "delete_agent").await?;
        let query: DeleteAgentQuery = input(&message, &[])?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::agents::delete(
                &self.0.svc,
                &user,
                &agent_id,
                query.delete_workspace,
            )
            .await
        })
        .await
    }

    async fn get_agent(
        &self,
        request: Request<proto::GetAgentRequest>,
    ) -> Result<Response<proto::GetAgentResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_agent").await?;
        let agent_id = message.agent_id;
        serve(async { vizier_core::service::agents::detail(&self.0.svc, &user, &agent_id).await })
            .await
    }

    async fn get_agent_conversation_usage(
        &self,
        request: Request<proto::GetAgentConversationUsageRequest>,
    ) -> Result<Response<proto::GetAgentConversationUsageResponse>, Status> {
        let (user, message) = self
            .0
            .caller(request, "get_agent_conversation_usage")
            .await?;
        let params: ConversationUsageParams = pick(
            &message,
            &[
                "channel",
                "topic",
                "start_date",
                "end_date",
                "activity",
                "kind",
                "limit",
            ],
        )?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::agents::usage_conversation(
                &self.0.svc,
                &user,
                &agent_id,
                params.channel,
                params.topic,
                params.start_date.as_deref(),
                params.end_date.as_deref(),
                params.activity.as_deref(),
                params.kind.as_deref(),
                params.limit,
            )
            .await
        })
        .await
    }

    async fn get_agent_sharing(
        &self,
        request: Request<proto::GetAgentSharingRequest>,
    ) -> Result<Response<proto::GetAgentSharingResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_agent_sharing").await?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::agents::get_sharing(&self.0.svc, &user, &agent_id).await
        })
        .await
    }

    async fn get_agent_usage(
        &self,
        request: Request<proto::GetAgentUsageRequest>,
    ) -> Result<Response<proto::GetAgentUsageResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_agent_usage").await?;
        let params: UsageParams = pick(&message, &["start_date", "end_date", "activity", "kind"])?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::agents::usage(
                &self.0.svc,
                &user,
                &agent_id,
                params.start_date.as_deref(),
                params.end_date.as_deref(),
                params.activity.as_deref(),
                params.kind.as_deref(),
            )
            .await
        })
        .await
    }

    async fn list_agent_changes(
        &self,
        request: Request<proto::ListAgentChangesRequest>,
    ) -> Result<Response<proto::ListAgentChangesResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_agent_changes").await?;
        let query: AgentChangesQuery = pick(&message, &["agent", "before", "limit"])?;
        serve(async {
            let page = vizier_core::service::agent_changes::list(
                &self.0.svc,
                &user,
                query.agent.as_deref(),
                query.before.as_deref(),
                query.limit,
            )
            .await?;
            Ok(page)
        })
        .await
    }

    async fn list_agent_conversations(
        &self,
        request: Request<proto::ListAgentConversationsRequest>,
    ) -> Result<Response<proto::ListAgentConversationsResponse>, Status> {
        let (user, msg_in) = self.0.caller(request, "list_agent_conversations").await?;
        let query: ConversationQuery = pick(&msg_in, &["q", "channel", "place", "cursor", "limit", "pinned"])?;
        let agent_id = msg_in.agent_id;
        serve(async {
            vizier_core::service::conversations::list_where(
                &self.0.svc,
                &user,
                &agent_id,
                query.q.as_deref(),
                query.channel,
                query.place.as_deref(),
                query.cursor.as_deref(),
                query.limit,
                query.pinned.unwrap_or(false),
            )
            .await
        })
        .await
    }

    async fn list_agent_usage_calls(
        &self,
        request: Request<proto::ListAgentUsageCallsRequest>,
    ) -> Result<Response<proto::ListAgentUsageCallsResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_agent_usage_calls").await?;
        let params: UsageCallsParams = pick(&message, &["ids"])?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::agents::usage_calls(
                &self.0.svc,
                &user,
                &agent_id,
                params.ids.as_deref(),
            )
            .await
        })
        .await
    }

    async fn list_agents(
        &self,
        request: Request<proto::ListAgentsRequest>,
    ) -> Result<Response<proto::ListAgentsResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_agents").await?;
        let query: vizier_core::service::page::ListQuery = pick(
            &message,
            &["q", "filter", "sort", "order", "offset", "limit"],
        )?;
        serve(async {
            match vizier_core::service::agents::list(&self.0.svc, &user, query.is_paged()).await {
                Ok(res) => listed(res, &vizier_core::service::agents::AgentListing, &query),
                Err(e) => Err(e),
            }
        })
        .await
    }

    async fn pin_agent_conversation(
        &self,
        request: Request<proto::PinAgentConversationRequest>,
    ) -> Result<Response<proto::PinAgentConversationResponse>, Status> {
        let (user, message) = self.0.caller(request, "pin_agent_conversation").await?;
        let body: PinRequest = input(&message, &["agent_id"])?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::conversations::set_pin(&self.0.svc, &user, &agent_id, &body.channel, body.topic.as_deref(), body.pinned).await
        })
        .await
    }

    async fn ping_agent(
        &self,
        request: Request<proto::PingAgentRequest>,
    ) -> Result<Response<proto::PingAgentResponse>, Status> {
        let (user, message) = self.0.caller(request, "ping_agent").await?;
        let agent_id = message.agent_id;
        serve(async { vizier_core::service::agents::ping(&self.0.svc, &user, &agent_id).await })
            .await
    }

    async fn restart_agent(
        &self,
        request: Request<proto::RestartAgentRequest>,
    ) -> Result<Response<proto::RestartAgentResponse>, Status> {
        let (user, message) = self.0.caller(request, "restart_agent").await?;
        let agent_id = message.agent_id;
        serve(async { vizier_core::service::agents::restart(&self.0.svc, &user, &agent_id).await })
            .await
    }

    async fn update_agent(
        &self,
        request: Request<proto::UpdateAgentRequest>,
    ) -> Result<Response<proto::UpdateAgentResponse>, Status> {
        let (user, message) = self.0.caller(request, "update_agent").await?;
        let body: serde_json::Value = body_field(&message)?;
        let agent_id = message.agent_id;
        serve(async {
            let body = vizier_core::service::agents::parse_body(body)?;
            vizier_core::service::agents::update(&self.0.svc, &user, &agent_id, body).await
        })
        .await
    }

    async fn update_agent_profile(
        &self,
        request: Request<proto::UpdateAgentProfileRequest>,
    ) -> Result<Response<proto::UpdateAgentProfileResponse>, Status> {
        let (user, message) = self.0.caller(request, "update_agent_profile").await?;
        let body: UpdateProfileRequest = input(&message, &["agent_id"])?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::agents::update_profile(&self.0.svc, &user, &agent_id, body).await
        })
        .await
    }

    async fn update_agent_sharing(
        &self,
        request: Request<proto::UpdateAgentSharingRequest>,
    ) -> Result<Response<proto::UpdateAgentSharingResponse>, Status> {
        let (user, message) = self.0.caller(request, "update_agent_sharing").await?;
        let body: UpdateSharingRequest = input(&message, &["agent_id"])?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::agents::update_sharing(&self.0.svc, &user, &agent_id, body).await
        })
        .await
    }
}
