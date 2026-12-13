//! `vizier.v1.AgentDream`: generated from the REST handlers of the same operations.

use tonic::{Request, Response, Status};

use super::{Api, pick, serve};
use crate::proto::{self, agent_dream_server::AgentDream};
use vizier_http::api::v1::agents::dream::*;

pub struct AgentDreamRpcs(pub Api);

#[tonic::async_trait]
impl AgentDream for AgentDreamRpcs {
    async fn get_dream_cycles(
        &self,
        request: Request<proto::GetDreamCyclesRequest>,
    ) -> Result<Response<proto::GetDreamCyclesResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_dream_cycles").await?;
        let query: CyclesQuery = pick(&message, &["before", "limit"])?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::dream::cycles(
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

    async fn get_dream_entry(
        &self,
        request: Request<proto::GetDreamEntryRequest>,
    ) -> Result<Response<proto::GetDreamEntryResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_dream_entry").await?;
        let agent_id = message.agent_id;
        let entry_id = message.entry_id;
        serve(async {
            vizier_core::service::dream::entry(&self.0.svc, &user, &agent_id, &entry_id).await
        })
        .await
    }

    async fn get_dream_status(
        &self,
        request: Request<proto::GetDreamStatusRequest>,
    ) -> Result<Response<proto::GetDreamStatusResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_dream_status").await?;
        let agent_id = message.agent_id;
        serve(async { vizier_core::service::dream::status(&self.0.svc, &user, &agent_id).await })
            .await
    }

    async fn list_dream_journal(
        &self,
        request: Request<proto::ListDreamJournalRequest>,
    ) -> Result<Response<proto::ListDreamJournalResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_dream_journal").await?;
        let query: DreamJournalQuery = pick(&message, &["limit", "offset"])?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::dream::journal(
                &self.0.svc,
                &user,
                &agent_id,
                query.limit,
                query.offset,
            )
            .await
        })
        .await
    }

    async fn list_dream_nights(
        &self,
        request: Request<proto::ListDreamNightsRequest>,
    ) -> Result<Response<proto::ListDreamNightsResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_dream_nights").await?;
        let query: NightsQuery = pick(&message, &["days", "tz"])?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::dream::nights(&self.0.svc, &user, &agent_id, query.days).await
        })
        .await
    }

    async fn start_dream(
        &self,
        request: Request<proto::StartDreamRequest>,
    ) -> Result<Response<proto::StartDreamResponse>, Status> {
        let (user, msg_in) = self.0.caller(request, "start_dream").await?;
        let agent_id = msg_in.agent_id;
        serve(async { vizier_core::service::dream::trigger(&self.0.svc, &user, &agent_id).await })
            .await
    }
}
