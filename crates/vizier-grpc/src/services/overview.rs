//! `vizier.v1.Overview`: the home page's counts, activity, waiting items and recent chats.

use tonic::{Request, Response, Status};
use vizier_core::service::overview;
use vizier_http::api::v1::overview::{ActivityQuery, RecentQuery};

use super::{Api, answer, input};
use crate::proto::{self, overview_server::Overview};

pub struct OverviewRpcs(pub Api);

#[tonic::async_trait]
impl Overview for OverviewRpcs {
    async fn get_overview(
        &self,
        request: Request<proto::GetOverviewRequest>,
    ) -> Result<Response<proto::GetOverviewResponse>, Status> {
        let (who, _) = self.0.caller(request, "get_overview").await?;
        answer(overview::counts(&self.0.svc, &who).await)
    }

    async fn get_overview_activity(
        &self,
        request: Request<proto::GetOverviewActivityRequest>,
    ) -> Result<Response<proto::GetOverviewActivityResponse>, Status> {
        let (who, req) = self.0.caller(request, "get_overview_activity").await?;
        let query: ActivityQuery = input(&req, &["tz"])?;
        answer(
            overview::activity(
                &self.0.svc,
                &who,
                query.rank.unwrap_or_default(),
                query.all.unwrap_or(true),
            )
            .await,
        )
    }

    async fn list_overview_waiting(
        &self,
        request: Request<proto::ListOverviewWaitingRequest>,
    ) -> Result<Response<proto::ListOverviewWaitingResponse>, Status> {
        let (who, _) = self.0.caller(request, "list_overview_waiting").await?;
        answer(overview::waiting(&self.0.svc, &who).await)
    }

    async fn list_overview_recent(
        &self,
        request: Request<proto::ListOverviewRecentRequest>,
    ) -> Result<Response<proto::ListOverviewRecentResponse>, Status> {
        let (who, req) = self.0.caller(request, "list_overview_recent").await?;
        let query: RecentQuery = input(&req, &[])?;
        answer(overview::recent(&self.0.svc, &who, query.limit).await)
    }
}
