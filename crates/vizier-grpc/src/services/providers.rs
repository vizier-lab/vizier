//! `vizier.v1.Providers`: generated from the REST handlers of the same operations.

use tonic::{Request, Response, Status};

use super::{Api, body_field, input, pick, serve};
use crate::proto::{self, providers_server::Providers};
use vizier_core::schema::ProfileEntry;
use vizier_core::service::providers_sso;
use vizier_http::api::v1::providers::*;

pub struct ProvidersRpcs(pub Api);

#[tonic::async_trait]
impl Providers for ProvidersRpcs {
    async fn add_provider_profile(
        &self,
        request: Request<proto::AddProviderProfileRequest>,
    ) -> Result<Response<proto::AddProviderProfileResponse>, Status> {
        let (user, message) = self.0.caller(request, "add_provider_profile").await?;
        let entry: ProfileEntry = input(&message, &["id"])?;
        let id = message.id;
        serve(async {
            vizier_core::service::providers_sso::add_entry(&self.0.deps, &user, &id, entry).await
        })
        .await
    }

    async fn delete_provider(
        &self,
        request: Request<proto::DeleteProviderRequest>,
    ) -> Result<Response<proto::DeleteProviderResponse>, Status> {
        let (user, msg_in) = self.0.caller(request, "delete_provider").await?;
        let query: DeleteQuery = pick(&msg_in, &["confirm"])?;
        let id = msg_in.id;
        serve(async {
            match vizier_core::service::providers::delete(&self.0.deps, &user, &id, query.confirm)
                .await
            {
                Ok(message) => Ok(serde_json::Value::String(message)),
                Err(e) => Err(e),
            }
        })
        .await
    }

    async fn delete_provider_profile(
        &self,
        request: Request<proto::DeleteProviderProfileRequest>,
    ) -> Result<Response<proto::DeleteProviderProfileResponse>, Status> {
        let (user, message) = self.0.caller(request, "delete_provider_profile").await?;
        let query: EntryDeleteQuery = pick(&message, &["confirm"])?;
        let id = message.id;
        let arn = message.arn;
        serve(async {
            vizier_core::service::providers_sso::remove_entry(
                &self.0.deps,
                &user,
                &id,
                &arn,
                query.confirm,
            )
            .await
        })
        .await
    }

    async fn get_provider(
        &self,
        request: Request<proto::GetProviderRequest>,
    ) -> Result<Response<proto::GetProviderResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_provider").await?;
        let id = message.id;
        serve(async { vizier_core::service::providers::get(&self.0.deps, &user, &id).await }).await
    }

    async fn list_provider_profiles(
        &self,
        request: Request<proto::ListProviderProfilesRequest>,
    ) -> Result<Response<proto::ListProviderProfilesResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_provider_profiles").await?;
        let id = message.id;
        serve(async {
            vizier_core::service::providers_sso::entries(&self.0.deps, &user, &id).await
        })
        .await
    }

    async fn list_provider_sso_accounts(
        &self,
        request: Request<proto::ListProviderSsoAccountsRequest>,
    ) -> Result<Response<proto::ListProviderSsoAccountsResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_provider_sso_accounts").await?;
        let query: providers_sso::SignInRequest =
            pick(&message, &["start_url", "sso_region", "profile"])?;
        let id = message.id;
        serve(async {
            vizier_core::service::providers_sso::discover_accounts(&self.0.deps, &user, &id, query)
                .await
        })
        .await
    }

    async fn list_provider_sso_roles(
        &self,
        request: Request<proto::ListProviderSsoRolesRequest>,
    ) -> Result<Response<proto::ListProviderSsoRolesResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_provider_sso_roles").await?;
        let query: providers_sso::SignInRequest =
            pick(&message, &["start_url", "sso_region", "profile"])?;
        let id = message.id;
        let account_id = message.account_id;
        serve(async {
            vizier_core::service::providers_sso::discover_roles(
                &self.0.deps,
                &user,
                &id,
                &account_id,
                query,
            )
            .await
        })
        .await
    }

    async fn list_providers(
        &self,
        request: Request<proto::ListProvidersRequest>,
    ) -> Result<Response<proto::ListProvidersResponse>, Status> {
        let (user, _) = self.0.caller(request, "list_providers").await?;
        serve(async { vizier_core::service::providers::list(&self.0.deps, &user).await }).await
    }

    async fn sign_in_provider_sso(
        &self,
        request: Request<proto::SignInProviderSsoRequest>,
    ) -> Result<Response<proto::SignInProviderSsoResponse>, Status> {
        let (user, message) = self.0.caller(request, "sign_in_provider_sso").await?;
        let body: vizier_core::service::providers_sso::SignInRequest = input(&message, &["id"])?;
        serve(vizier_core::service::providers_sso::sign_in(
            &self.0.deps,
            &user,
            &message.id,
            body,
        ))
        .await
    }

    async fn sign_out_provider_sso(
        &self,
        request: Request<proto::SignOutProviderSsoRequest>,
    ) -> Result<Response<proto::SignOutProviderSsoResponse>, Status> {
        let (user, message) = self.0.caller(request, "sign_out_provider_sso").await?;
        let body: vizier_core::service::providers_sso::SignInRequest = input(&message, &["id"])?;
        serve(vizier_core::service::providers_sso::sign_out(
            &self.0.deps,
            &user,
            &message.id,
            body,
        ))
        .await
    }

    async fn test_provider(
        &self,
        request: Request<proto::TestProviderRequest>,
    ) -> Result<Response<proto::TestProviderResponse>, Status> {
        let (user, message) = self.0.caller(request, "test_provider").await?;
        let body = super::body_bytes(&message, &["id"])?;
        serve(vizier_core::service::providers::test(
            &self.0.deps,
            &user,
            &message.id,
            &body,
        ))
        .await
    }

    async fn update_provider_profile(
        &self,
        request: Request<proto::UpdateProviderProfileRequest>,
    ) -> Result<Response<proto::UpdateProviderProfileResponse>, Status> {
        let (user, message) = self.0.caller(request, "update_provider_profile").await?;
        let query: EntryDeleteQuery = pick(&message, &[])?;
        let entry: ProfileEntry = body_field(&message)?;
        let id = message.id;
        let arn = message.arn;
        serve(async {
            vizier_core::service::providers_sso::update_entry(
                &self.0.deps,
                &user,
                &id,
                &arn,
                entry,
                query.confirm,
            )
            .await
        })
        .await
    }

    async fn upsert_provider(
        &self,
        request: Request<proto::UpsertProviderRpcRequest>,
    ) -> Result<Response<proto::UpsertProviderResponse>, Status> {
        let (user, message) = self.0.caller(request, "upsert_provider").await?;
        let body: UpsertProviderRequest = input(&message, &["id"])?;
        let id = message.id;
        serve(async {
            // Saved with no credentials left answers no provider, as REST's `data: null`.
            vizier_core::service::providers::upsert(&self.0.deps, &user, &id, body).await
        })
        .await
    }
}
