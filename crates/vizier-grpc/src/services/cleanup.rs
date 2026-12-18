//! `vizier.v1.Cleanup`: generated from the REST handlers of the same operations.

use tonic::{Request, Response, Status};

use super::{Api, body_bytes, input, serve};
use crate::proto::{self, cleanup_server::Cleanup};
use vizier_core::schema::cleanup::CleanupSettings;
use vizier_core::service::cleanup as service;

pub struct CleanupRpcs(pub Api);

/// The periods of a preview or run, or none when no field is set: as REST, an absent body means
/// the current settings.
fn optional_settings<P>(message: &P) -> Result<Option<CleanupSettings>, Status>
where
    P: prost::Name + serde::Serialize,
{
    let bytes = body_bytes(message, &[])?;
    if bytes.is_empty() {
        return Ok(None);
    }
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|e| Status::invalid_argument(format!("not cleanup settings: {e}")))
}

#[tonic::async_trait]
impl Cleanup for CleanupRpcs {
    async fn get_cleanup(
        &self,
        request: Request<proto::GetCleanupRequest>,
    ) -> Result<Response<proto::GetCleanupResponse>, Status> {
        let (user, _) = self.0.caller(request, "get_cleanup").await?;
        serve(async { service::get(&self.0.svc, &user).await }).await
    }

    async fn put_cleanup(
        &self,
        request: Request<proto::PutCleanupRequest>,
    ) -> Result<Response<proto::PutCleanupResponse>, Status> {
        let (user, message) = self.0.caller(request, "put_cleanup").await?;
        let body: CleanupSettings = input(&message, &[])?;
        serve(async { service::put(&self.0.svc, &user, body).await }).await
    }

    async fn preview_cleanup(
        &self,
        request: Request<proto::PreviewCleanupRequest>,
    ) -> Result<Response<proto::PreviewCleanupResponse>, Status> {
        let (user, message) = self.0.caller(request, "preview_cleanup").await?;
        let settings = optional_settings(&message)?;
        serve(async { service::preview(&self.0.svc, &user, settings).await }).await
    }

    async fn run_cleanup(
        &self,
        request: Request<proto::RunCleanupRequest>,
    ) -> Result<Response<proto::RunCleanupResponse>, Status> {
        let (user, message) = self.0.caller(request, "run_cleanup").await?;
        let settings = optional_settings(&message)?;
        serve(async { service::run(&self.0.svc, &user, settings).await }).await
    }
}
