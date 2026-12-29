//! `vizier.v1.Collections`: generated from the REST handlers of the same operations.

use tonic::{Request, Response, Status};

use super::{Api, input, pick, serve};
use crate::proto::{self, collections_server::Collections};
use vizier_http::api::v1::collections::{CollectionBody, ConfirmQuery};

pub struct CollectionsRpcs(pub Api);

#[tonic::async_trait]
impl Collections for CollectionsRpcs {
    async fn create_collection(
        &self,
        request: Request<proto::CreateCollectionRequest>,
    ) -> Result<Response<proto::CreateCollectionResponse>, Status> {
        let (user, message) = self.0.caller(request, "create_collection").await?;
        let body: CollectionBody = input(&message, &[])?;
        serve(async {
            vizier_core::service::collections::create(&self.0.deps, &user, body).await
        })
        .await
    }

    async fn delete_collection(
        &self,
        request: Request<proto::DeleteCollectionRequest>,
    ) -> Result<Response<proto::DeleteCollectionResponse>, Status> {
        let (user, message) = self.0.caller(request, "delete_collection").await?;
        let query: ConfirmQuery = pick(&message, &["confirm"])?;
        let id = message.id;
        serve(async {
            match vizier_core::service::collections::remove(
                &self.0.deps,
                &user,
                &id,
                query.confirm,
            )
            .await
            {
                Ok(()) => Ok(String::new()),
                Err(e) => Err(e),
            }
        })
        .await
    }

    async fn get_collection(
        &self,
        request: Request<proto::GetCollectionRequest>,
    ) -> Result<Response<proto::GetCollectionResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_collection").await?;
        let id = message.id;
        serve(async {
            vizier_core::service::collections::get(&self.0.deps, &user, &id).await
        })
        .await
    }

    async fn list_collections(
        &self,
        request: Request<proto::ListCollectionsRequest>,
    ) -> Result<Response<proto::ListCollectionsResponse>, Status> {
        let (user, _) = self.0.caller(request, "list_collections").await?;
        serve(async { vizier_core::service::collections::list(&self.0.deps, &user).await }).await
    }

    async fn update_collection(
        &self,
        request: Request<proto::UpdateCollectionRequest>,
    ) -> Result<Response<proto::UpdateCollectionResponse>, Status> {
        let (user, message) = self.0.caller(request, "update_collection").await?;
        let query: ConfirmQuery = pick(&message, &["confirm"])?;
        let body: CollectionBody = input(&message, &["id", "confirm"])?;
        let id = message.id;
        serve(async {
            vizier_core::service::collections::update(&self.0.deps, &user, &id, body, query.confirm)
                .await
        })
        .await
    }
}
