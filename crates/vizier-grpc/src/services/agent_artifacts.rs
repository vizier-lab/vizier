//! `vizier.v1.AgentArtifacts`: generated from the REST handlers of the same operations.

use tonic::codegen::BoxStream;
use tonic::{Request, Response, Status};

use super::{Api, pick, serve};
use crate::proto::{self, agent_artifacts_server::AgentArtifacts};
use vizier_http::api::v1::agents::artifacts::*;

pub struct AgentArtifactsRpcs(pub Api);

#[tonic::async_trait]
impl AgentArtifacts for AgentArtifactsRpcs {
    async fn delete_agent_artifact(
        &self,
        request: Request<proto::DeleteAgentArtifactRequest>,
    ) -> Result<Response<proto::DeleteAgentArtifactResponse>, Status> {
        let (user, message) = self.0.caller(request, "delete_agent_artifact").await?;
        let agent_id = message.agent_id;
        let artifact_id = message.artifact_id;
        serve(async {
            vizier_core::service::artifacts::delete(&self.0.svc, &user, &agent_id, &artifact_id)
                .await
        })
        .await
    }

    async fn get_agent_artifact(
        &self,
        request: Request<proto::GetAgentArtifactRequest>,
    ) -> Result<Response<proto::GetAgentArtifactResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_agent_artifact").await?;
        let agent_id = message.agent_id;
        let artifact_id = message.artifact_id;
        serve(async {
            vizier_core::service::artifacts::detail(&self.0.svc, &user, &agent_id, &artifact_id)
                .await
        })
        .await
    }

    async fn get_agent_artifact_content(
        &self,
        request: Request<proto::GetAgentArtifactContentRequest>,
    ) -> Result<Response<BoxStream<proto::BlobChunk>>, Status> {
        let (user, message) = self.0.caller(request, "get_agent_artifact_content").await?;
        let ask = vizier_core::service::files::Ask {
            size: message.size,
            version: message.v,
            known: None,
        };
        let content = vizier_core::service::artifacts::content(
            &self.0.svc,
            &user,
            &message.agent_id,
            &message.artifact_id,
            &ask,
        )
        .await
        .map_err(|e| crate::status::status(&e))?;
        let name = Some(content.name.clone());
        let stream = super::blob::download(&content, message.range.as_deref(), name).await?;
        Ok(Response::new(stream))
    }

    async fn list_agent_artifact_activity(
        &self,
        request: Request<proto::ListAgentArtifactActivityRequest>,
    ) -> Result<Response<proto::ListAgentArtifactActivityResponse>, Status> {
        let (user, message) = self
            .0
            .caller(request, "list_agent_artifact_activity")
            .await?;
        let params: ArtifactActivityQuery = pick(&message, &["cursor", "limit"])?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::artifacts::activity(
                &self.0.svc,
                &user,
                &agent_id,
                params.cursor.as_deref(),
                params.limit,
            )
            .await
        })
        .await
    }

    async fn list_agent_artifacts(
        &self,
        request: Request<proto::ListAgentArtifactsRequest>,
    ) -> Result<Response<proto::ListAgentArtifactsResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_agent_artifacts").await?;
        let params: ArtifactListQuery =
            pick(&message, &["q", "kind", "from", "to", "cursor", "limit"])?;
        let agent_id = message.agent_id;
        serve(async {
            let query = vizier_core::service::artifacts::ArtifactQuery {
                q: params.q,
                kind: params.kind,
                from: params.from,
                to: params.to,
                cursor: params.cursor,
                limit: params.limit,
            };
            vizier_core::service::artifacts::list(&self.0.svc, &user, &agent_id, query).await
        })
        .await
    }
}
