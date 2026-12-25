//! `vizier.v1.GlobalSecrets`: the REST handlers' operations over the same service.

use tonic::{Request, Response, Status};

use tonic::codegen::http::StatusCode;

use super::{Api, input, pick, refusal, serve};
use crate::proto::{self, global_secrets_server::GlobalSecrets};
use service::SetSecretRequest;
use vizier_core::service::{global_secrets, page, secrets as service};
use vizier_http::api::v1::agents::secrets::{EventsQuery, SecretEventList, SecretList};

pub struct GlobalSecretsRpcs(pub Api);

#[tonic::async_trait]
impl GlobalSecrets for GlobalSecretsRpcs {
    async fn delete_global_secret(
        &self,
        request: Request<proto::DeleteGlobalSecretRequest>,
    ) -> Result<Response<proto::DeleteGlobalSecretResponse>, Status> {
        let (who, message) = self.0.caller(request, "delete_global_secret").await?;
        serve(global_secrets::delete(&self.0.svc, &who, &message.name)).await
    }

    async fn list_global_secret_events(
        &self,
        request: Request<proto::ListGlobalSecretEventsRequest>,
    ) -> Result<Response<proto::ListGlobalSecretEventsResponse>, Status> {
        let (who, message) = self.0.caller(request, "list_global_secret_events").await?;
        let query: EventsQuery = pick(&message, &["limit"])?;
        serve(async {
            let items = global_secrets::events(&self.0.svc, &who, query.limit).await?;
            Ok(SecretEventList { items })
        })
        .await
    }

    async fn list_global_secrets(
        &self,
        request: Request<proto::ListGlobalSecretsRequest>,
    ) -> Result<Response<proto::ListGlobalSecretsResponse>, Status> {
        let (who, message) = self.0.caller(request, "list_global_secrets").await?;
        let paging: page::ListQuery = pick(&message, &["q", "filter", "sort", "order", "offset", "limit"])?;
        serve(async {
            let items = global_secrets::list(&self.0.svc, &who).await?;
            if !paging.is_paged() {
                return Ok(SecretList { items, total: None, counts: None });
            }
            match page::paginate(items, &service::SecretListing, &paging) {
                Ok(page) => {
                    Ok(SecretList { items: page.items, total: Some(page.total), counts: Some(page.counts) })
                }
                Err(e) => Err(refusal(StatusCode::BAD_REQUEST, e.message().to_string())),
            }
        })
        .await
    }

    async fn set_global_secret(
        &self,
        request: Request<proto::SetGlobalSecretRequest>,
    ) -> Result<Response<proto::SetGlobalSecretResponse>, Status> {
        let (who, message) = self.0.caller(request, "set_global_secret").await?;
        let req: SetSecretRequest = input(&message, &["name"])?;
        serve(global_secrets::set(&self.0.svc, &who, &message.name, &req.value)).await
    }
}
