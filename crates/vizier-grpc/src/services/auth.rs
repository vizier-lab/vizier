//! `vizier.v1.Auth`: generated from the REST handlers of the same operations.

use tonic::{Request, Response, Status};

use super::{Api, input, listed, pick, serve};
use crate::proto::{self, auth_server::Auth};
use vizier_core::service::ServiceError;
use vizier_core::service::api_keys::ApiKeyResponse;
use vizier_core::service::rail::RailUpdate;
use vizier_http::api::v1::auth::{
    ChangePasswordRequest, CreateApiKeyRequest, CreateApiKeyResponse, LoginRequest, LoginResponse,
    UpdateUserProfileRequest, profile_response,
};

pub struct AuthRpcs(pub Api);

#[tonic::async_trait]
impl Auth for AuthRpcs {
    async fn change_password(
        &self,
        request: Request<proto::ChangePasswordRequest>,
    ) -> Result<Response<proto::ChangePasswordResponse>, Status> {
        let (user, message) = self.0.caller(request, "change_password").await?;
        let req: ChangePasswordRequest = input(&message, &[])?;
        serve(async {
            self.0.http_config()?;
            vizier_core::service::users::change_password(
                &self.0.svc,
                &user,
                &req.current_password,
                &req.new_password,
            )
            .await?;
            Ok(String::new())
        })
        .await
    }

    async fn clear_unverified_connection(
        &self,
        request: Request<proto::ClearUnverifiedConnectionRequest>,
    ) -> Result<Response<proto::ClearUnverifiedConnectionResponse>, Status> {
        let (user, message) = self
            .0
            .caller(request, "clear_unverified_connection")
            .await?;
        let name = message.platform;
        serve(async {
            let platform = match vizier_core::service::platform_links::platform(&name) {
                Ok(platform) => platform,
                Err(e) => return Err(e),
            };
            match vizier_core::service::platform_links::clear_unverified(
                &self.0.svc,
                &user,
                platform,
            )
            .await
            {
                Ok(()) => Ok(()),
                Err(e) => Err(e),
            }
        })
        .await
    }

    async fn create_api_key(
        &self,
        request: Request<proto::CreateApiKeyRequest>,
    ) -> Result<Response<proto::CreateApiKeyRpcResponse>, Status> {
        let (user, message) = self.0.caller(request, "create_api_key").await?;
        let req: CreateApiKeyRequest = input(&message, &[])?;
        serve(async {
            self.0.http_config()?;
            let (api_key, key) = vizier_core::service::api_keys::create_scoped(
                &self.0.svc,
                &user,
                &req.name,
                req.expires_in_days,
                req.capabilities,
            )
            .await?;
            // The only time the key is shown.
            Ok(CreateApiKeyResponse {
                id: api_key.id,
                name: api_key.name,
                key,
                expires_at: api_key.expires_at,
                created_at: api_key.created_at,
            })
        })
        .await
    }

    async fn delete_api_key(
        &self,
        request: Request<proto::DeleteApiKeyRequest>,
    ) -> Result<Response<proto::DeleteApiKeyResponse>, Status> {
        let (user, message) = self.0.caller(request, "delete_api_key").await?;
        let key_id = message.key_id;
        serve(async {
            match vizier_core::service::api_keys::delete(&self.0.svc, &user, &key_id).await {
                Ok(()) => Ok(String::new()),
                Err(e) => Err(e),
            }
        })
        .await
    }

    async fn get_my_profile(
        &self,
        request: Request<proto::GetMyProfileRequest>,
    ) -> Result<Response<proto::GetMyProfileResponse>, Status> {
        let (user, _) = self.0.caller(request, "get_my_profile").await?;
        serve(async {
            let profile = vizier_core::service::profile::get(&self.0.svc, &user).await?;
            Ok(profile_response(profile))
        })
        .await
    }

    async fn get_rail(
        &self,
        request: Request<proto::GetRailRequest>,
    ) -> Result<Response<proto::GetRailResponse>, Status> {
        let (user, _) = self.0.caller(request, "get_rail").await?;
        serve(async { vizier_core::service::rail::get(&self.0.svc, &user).await }).await
    }

    async fn list_api_keys(
        &self,
        request: Request<proto::ListApiKeysRequest>,
    ) -> Result<Response<proto::ListApiKeysResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_api_keys").await?;
        let query: vizier_core::service::page::ListQuery = pick(
            &message,
            &["q", "filter", "sort", "order", "offset", "limit"],
        )?;
        serve(async {
            let keys = match vizier_core::service::api_keys::list(&self.0.svc, &user).await {
                Ok(keys) => keys,
                Err(e) => return Err(e),
            };

            let response: Vec<ApiKeyResponse> = keys
                .into_iter()
                .map(vizier_core::service::api_keys::ApiKeyResponse::from)
                .collect();
            listed(
                response,
                &vizier_core::service::api_keys::ApiKeyListing,
                &query,
            )
        })
        .await
    }

    async fn list_connections(
        &self,
        request: Request<proto::ListConnectionsRequest>,
    ) -> Result<Response<proto::ListConnectionsResponse>, Status> {
        let (user, _) = self.0.caller(request, "list_connections").await?;
        serve(async { vizier_core::service::platform_links::list(&self.0.svc, &user).await }).await
    }

    async fn login(
        &self,
        request: Request<proto::LoginRequest>,
    ) -> Result<Response<proto::LoginRpcResponse>, Status> {
        let (_, message) = self.0.maybe_caller(request, "login").await?;
        let req: LoginRequest = input(&message, &[])?;
        serve(async {
            let http = self.0.http_config()?;
            let (user, role) = vizier_core::service::users::verify_credentials(
                &self.0.svc,
                &req.username,
                &req.password,
            )
            .await?;
            let token = vizier_http::auth::AuthService::new(&http)
                .generate_token(&user.user_id, &user.username, role.permissions)
                .map_err(|e| {
                    tracing::error!("Failed to generate token: {e}");
                    ServiceError::Internal("Failed to generate token".into())
                })?;
            Ok(LoginResponse { token })
        })
        .await
    }

    async fn preview_connection(
        &self,
        request: Request<proto::PreviewConnectionRequest>,
    ) -> Result<Response<proto::PreviewConnectionResponse>, Status> {
        let address = self.0.address(&request);
        let (user, message) = self.0.caller(request, "preview_connection").await?;
        self.0.connect_attempt(&user, &address)?;
        let req: vizier_core::service::platform_links::ConnectCodeRequest = input(&message, &[])?;
        serve(vizier_core::service::platform_links::preview(
            &self.0.svc,
            &user,
            &req.code,
        ))
        .await
    }

    async fn redeem_connection(
        &self,
        request: Request<proto::RedeemConnectionRequest>,
    ) -> Result<Response<proto::RedeemConnectionResponse>, Status> {
        let address = self.0.address(&request);
        let (user, message) = self.0.caller(request, "redeem_connection").await?;
        self.0.connect_attempt(&user, &address)?;
        let req: vizier_core::service::platform_links::ConnectCodeRequest = input(&message, &[])?;
        serve(vizier_core::service::platform_links::redeem(
            &self.0.svc,
            &user,
            &req.code,
        ))
        .await
    }

    async fn unlink_connection(
        &self,
        request: Request<proto::UnlinkConnectionRequest>,
    ) -> Result<Response<proto::UnlinkConnectionResponse>, Status> {
        let (user, message) = self.0.caller(request, "unlink_connection").await?;
        let name = message.platform;
        serve(async {
            let platform = match vizier_core::service::platform_links::platform(&name) {
                Ok(platform) => platform,
                Err(e) => return Err(e),
            };
            match vizier_core::service::platform_links::unlink(&self.0.svc, &user, platform).await {
                Ok(()) => Ok(()),
                Err(e) => Err(e),
            }
        })
        .await
    }

    async fn update_my_profile(
        &self,
        request: Request<proto::UpdateMyProfileRequest>,
    ) -> Result<Response<proto::UpdateMyProfileResponse>, Status> {
        let (user, message) = self.0.caller(request, "update_my_profile").await?;
        let mut req: UpdateUserProfileRequest = input(&message, &[])?;
        // Proto cannot tell an empty list from one not sent, and a change to a bio must not
        // clear the other names.
        req.alias = req.alias.filter(|alias| !alias.is_empty());
        serve(async {
            let updated =
                vizier_core::service::profile::update(&self.0.svc, &user, req.into()).await?;
            Ok(profile_response(updated))
        })
        .await
    }

    async fn update_rail(
        &self,
        request: Request<proto::UpdateRailRequest>,
    ) -> Result<Response<proto::UpdateRailResponse>, Status> {
        let (user, message) = self.0.caller(request, "update_rail").await?;
        let mut update: RailUpdate = input(&message, &[])?;
        // REST leaves out a section it does not save, which proto cannot: it sends it empty.
        // So over gRPC an empty section is one not sent (the docs say so).
        update.agents = update.agents.filter(|a| !a.is_empty());
        serve(async { vizier_core::service::rail::update(&self.0.svc, &user, update).await }).await
    }
}
