//! `vizier.v1.Shares`: generated from the REST handlers of the same operations.

use tonic::{Request, Response, Status};

use super::answer;
use super::{Api, pick, serve};
use crate::proto::{self, shares_server::Shares};
use vizier_http::api::v1::shares::*;

pub struct SharesRpcs(pub Api);

#[tonic::async_trait]
impl Shares for SharesRpcs {
    async fn create_share(
        &self,
        request: Request<proto::CreateShareRequest>,
    ) -> Result<Response<proto::CreateShareResponse>, Status> {
        let (user, message) = self.0.caller(request, "create_share").await?;
        let limiter = &self.0.limits.share_creates;
        if !limiter.check(&user.user_id) {
            return Err(super::too_many(
                limiter,
                &user.user_id,
                "You are sharing too fast; try again later",
            ));
        }
        let body = super::body_bytes(&message, &[])?;
        serve(vizier_core::service::shares::create(
            &self.0.svc,
            &user,
            &body,
        ))
        .await
    }

    async fn get_share(
        &self,
        request: Request<proto::GetShareRequest>,
    ) -> Result<Response<proto::GetShareResponse>, Status> {
        let address = self.0.address(&request);
        let (viewer, message) = self.0.maybe_caller(request, "get_share").await?;
        match vizier_core::service::shares::read(&self.0.svc, viewer.as_ref(), &message.share_id)
            .await
        {
            Ok(read) => answer(Ok(read.view)),
            Err(e) => {
                // Refused reads count against the address, so ids cannot be guessed at speed.
                let limiter = &self.0.limits.misses;
                if matches!(e.status(), 401 | 404) && !limiter.check(&address) {
                    return Err(super::too_many(
                        limiter,
                        &address,
                        "Too many requests; try again later",
                    ));
                }
                answer::<(), _>(Err(e))
            }
        }
    }

    async fn list_shares(
        &self,
        request: Request<proto::ListSharesRequest>,
    ) -> Result<Response<proto::ListSharesResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_shares").await?;
        let query: ListSharesQuery = pick(
            &message,
            &[
                "before_created_at",
                "before_share_id",
                "limit",
                "all",
                "active",
            ],
        )?;
        serve(async { vizier_core::service::shares::list(&self.0.svc, &user, query).await }).await
    }

    async fn revoke_share(
        &self,
        request: Request<proto::RevokeShareRequest>,
    ) -> Result<Response<proto::RevokeShareResponse>, Status> {
        let (user, message) = self.0.caller(request, "revoke_share").await?;
        let share_id = message.share_id;
        serve(async {
            match vizier_core::service::shares::revoke(&self.0.svc, &user, &share_id).await {
                Ok(()) => Ok(()),
                Err(e) => Err(e),
            }
        })
        .await
    }

    async fn search_share_people(
        &self,
        request: Request<proto::SearchSharePeopleRequest>,
    ) -> Result<Response<proto::SearchSharePeopleResponse>, Status> {
        let (user, message) = self.0.caller(request, "search_share_people").await?;
        let limiter = &self.0.limits.share_searches;
        if !limiter.check(&user.user_id) {
            return Err(super::too_many(
                limiter,
                &user.user_id,
                "You are searching too fast; try again later",
            ));
        }
        serve(vizier_core::service::shares::search_people(
            &self.0.svc,
            &user,
            &message.q,
        ))
        .await
    }
}
