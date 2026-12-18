//! `vizier.v1.AgentLearning`: generated from the REST handlers of the same operations.

use tonic::{Request, Response, Status};

use super::{Api, pick, serve};
use crate::proto::{self, agent_learning_server::AgentLearning};
use vizier_http::api::v1::agents::learning::LearningQuery;

pub struct AgentLearningRpcs(pub Api);

#[tonic::async_trait]
impl AgentLearning for AgentLearningRpcs {
    async fn get_learning(
        &self,
        request: Request<proto::GetLearningRequest>,
    ) -> Result<Response<proto::GetLearningResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_learning").await?;
        let query: LearningQuery = pick(&message, &["before", "limit"])?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::learning::page(
                &self.0.svc,
                &user,
                &agent_id,
                query.before,
                query.limit,
            )
            .await
        })
        .await
    }

    async fn get_learning_entry(
        &self,
        request: Request<proto::GetLearningEntryRequest>,
    ) -> Result<Response<proto::GetLearningEntryResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_learning_entry").await?;
        let agent_id = message.agent_id;
        let entry_id = message.entry_id;
        serve(async {
            vizier_core::service::learning::entry(&self.0.svc, &user, &agent_id, &entry_id).await
        })
        .await
    }
}
