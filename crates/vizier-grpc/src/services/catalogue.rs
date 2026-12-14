//! `vizier.v1.Catalogue`: generated from the REST handlers of the same operations.

use tonic::codegen::BoxStream;
use tonic::{Request, Response, Status};

use super::{Api, pick, serve};
use crate::proto::{self, catalogue_server::Catalogue};
use vizier_http::api::v1::catalogue::*;

pub struct CatalogueRpcs(pub Api);

#[tonic::async_trait]
impl Catalogue for CatalogueRpcs {
    async fn get_catalogue_logo(
        &self,
        request: Request<proto::GetCatalogueLogoRequest>,
    ) -> Result<Response<BoxStream<proto::BlobChunk>>, Status> {
        let (_, message) = self.0.maybe_caller(request, "get_catalogue_logo").await?;
        let svg = vizier_core::service::catalogue::logo(&self.0.deps, &message.file)
            .await
            .ok_or_else(|| Status::not_found("no such logo"))?;
        Ok(Response::new(super::blob::bytes(
            "image/svg+xml",
            None,
            svg,
        )))
    }

    async fn get_catalogue_model(
        &self,
        request: Request<proto::GetCatalogueModelRequest>,
    ) -> Result<Response<proto::GetCatalogueModelResponse>, Status> {
        let (_, message) = self.0.caller(request, "get_catalogue_model").await?;
        let id = message.id;
        let model = message.model;
        serve(async { vizier_core::service::catalogue::get_model(&self.0.deps, &id, &model).await })
            .await
    }

    async fn get_catalogue_status(
        &self,
        request: Request<proto::GetCatalogueStatusRequest>,
    ) -> Result<Response<proto::GetCatalogueStatusResponse>, Status> {
        let (_, _) = self.0.caller(request, "get_catalogue_status").await?;
        serve(async {
            Ok(vizier_core::service::catalogue::catalogue_status(
                &self.0.deps,
            ))
        })
        .await
    }

    async fn list_catalogue_models(
        &self,
        request: Request<proto::ListCatalogueModelsRequest>,
    ) -> Result<Response<proto::ListCatalogueModelsResponse>, Status> {
        let (_, message) = self.0.caller(request, "list_catalogue_models").await?;
        let query: ModelsQuery = pick(&message, &["all", "capability"])?;
        let id = message.id;
        serve(async {
            vizier_core::service::catalogue::list_models(
                &self.0.deps,
                &id,
                query.all,
                query.capability.as_deref(),
            )
            .await
        })
        .await
    }

    async fn list_catalogue_providers(
        &self,
        request: Request<proto::ListCatalogueProvidersRequest>,
    ) -> Result<Response<proto::ListCatalogueProvidersResponse>, Status> {
        let (_, message) = self.0.caller(request, "list_catalogue_providers").await?;
        let query: ProvidersQuery = pick(&message, &["q", "kind", "connected"])?;
        serve(async {
            Ok(vizier_core::service::catalogue::list_providers(
                &self.0.deps,
                query.q.as_deref(),
                query.kind.as_deref(),
                query.connected,
            )
            .await)
        })
        .await
    }

    async fn list_local_embedding_models(
        &self,
        request: Request<proto::ListLocalEmbeddingModelsRequest>,
    ) -> Result<Response<proto::ListLocalEmbeddingModelsResponse>, Status> {
        let (_, _) = self
            .0
            .caller(request, "list_local_embedding_models")
            .await?;
        serve(async { Ok(vizier_core::service::embedding::list_local_models()) }).await
    }

    async fn list_media_models(
        &self,
        request: Request<proto::ListMediaModelsRequest>,
    ) -> Result<Response<proto::ListMediaModelsResponse>, Status> {
        let (_, message) = self.0.caller(request, "list_media_models").await?;
        let query: MediaModelsQuery = pick(&message, &["capability"])?;
        serve(async {
            vizier_core::service::catalogue::media_models(&self.0.deps, query.capability.as_deref())
        })
        .await
    }

    async fn refresh_catalogue(
        &self,
        request: Request<proto::RefreshCatalogueRequest>,
    ) -> Result<Response<proto::RefreshCatalogueResponse>, Status> {
        let (user, _) = self.0.caller(request, "refresh_catalogue").await?;
        serve(async { vizier_core::service::catalogue::refresh(&self.0.deps, &user).await }).await
    }

    async fn refresh_media_models(
        &self,
        request: Request<proto::RefreshMediaModelsRequest>,
    ) -> Result<Response<proto::RefreshMediaModelsResponse>, Status> {
        let (user, message) = self.0.caller(request, "refresh_media_models").await?;
        let capability = message.capability;
        serve(async {
            vizier_core::service::catalogue::refresh_media(&self.0.deps, &user, &capability).await
        })
        .await
    }
}
