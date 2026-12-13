//! `vizier.v1.CustomProviders`: generated from the REST handlers of the same operations.

use tonic::{Request, Response, Status};

use super::{Api, body_field, input, pick, serve};
use crate::proto::{self, custom_providers_server::CustomProviders};
use vizier_http::api::v1::providers::DeleteQuery;
use vizier_http::api::v1::providers::custom::*;

pub struct CustomProvidersRpcs(pub Api);

#[tonic::async_trait]
impl CustomProviders for CustomProvidersRpcs {
    async fn create_custom_provider(
        &self,
        request: Request<proto::CreateCustomProviderRequest>,
    ) -> Result<Response<proto::CreateCustomProviderResponse>, Status> {
        let (user, message) = self.0.caller(request, "create_custom_provider").await?;
        let body: CustomProviderBody = input(&message, &[])?;
        serve(async {
            vizier_core::service::custom_providers::create(&self.0.deps, &user, body).await
        })
        .await
    }

    async fn delete_custom_provider(
        &self,
        request: Request<proto::DeleteCustomProviderRequest>,
    ) -> Result<Response<proto::DeleteCustomProviderResponse>, Status> {
        let (user, message) = self.0.caller(request, "delete_custom_provider").await?;
        let query: DeleteQuery = pick(&message, &["confirm"])?;
        let id = message.id;
        serve(async {
            match vizier_core::service::custom_providers::remove(
                &self.0.deps,
                &user,
                &id,
                query.confirm,
            )
            .await
            {
                Ok(()) => Ok("deleted"),
                Err(e) => Err(e),
            }
        })
        .await
    }

    async fn fetch_custom_provider_models(
        &self,
        request: Request<proto::FetchCustomProviderModelsRequest>,
    ) -> Result<Response<proto::FetchCustomProviderModelsResponse>, Status> {
        let (user, message) = self
            .0
            .caller(request, "fetch_custom_provider_models")
            .await?;
        let id = message.id;
        serve(async {
            vizier_core::service::custom_providers::fetch_models(&self.0.deps, &user, &id).await
        })
        .await
    }

    async fn list_custom_providers(
        &self,
        request: Request<proto::ListCustomProvidersRequest>,
    ) -> Result<Response<proto::ListCustomProvidersResponse>, Status> {
        let (user, _) = self.0.caller(request, "list_custom_providers").await?;
        serve(async { vizier_core::service::custom_providers::list(&self.0.deps, &user).await })
            .await
    }

    async fn test_custom_provider(
        &self,
        request: Request<proto::TestCustomProviderRequest>,
    ) -> Result<Response<proto::TestCustomProviderResponse>, Status> {
        let (user, message) = self.0.caller(request, "test_custom_provider").await?;
        let body: CustomProviderBody = input(&message, &[])?;
        serve(async {
            vizier_core::service::custom_providers::test(&self.0.deps, &user, body).await
        })
        .await
    }

    async fn update_custom_provider(
        &self,
        request: Request<proto::UpdateCustomProviderRequest>,
    ) -> Result<Response<proto::UpdateCustomProviderResponse>, Status> {
        let (user, message) = self.0.caller(request, "update_custom_provider").await?;
        let body: CustomProviderBody = body_field(&message)?;
        let id = message.id;
        serve(async {
            vizier_core::service::custom_providers::update(&self.0.deps, &user, &id, body).await
        })
        .await
    }
}
