//! `vizier.v1.Server`: status, capabilities, timezone and setup progress.

use tonic::{Request, Response, Status};
use vizier_core::service;

use super::{Api, answer};
use crate::proto::{self, server_server::Server};

pub struct ServerRpcs(pub Api);

#[tonic::async_trait]
impl Server for ServerRpcs {
    async fn get_capabilities(
        &self,
        request: Request<proto::GetCapabilitiesRequest>,
    ) -> Result<Response<proto::GetCapabilitiesResponse>, Status> {
        let _ = self.0.maybe_caller(request, "get_capabilities").await?;
        let build = vizier_core::build::BuildCapabilities::current();
        answer(Ok(vizier_http::api::v1::utils::Capabilities {
            features: build.features,
            version: build.version,
            flavour: build.flavour,
            max_upload_bytes: vizier_core::service::files::max_bytes(&self.0.svc),
            api_version: vizier_http::API_VERSION,
            local_speech: self.0.svc.deps().config.local_speech,
        }))
    }

    async fn get_setup_state(
        &self,
        request: Request<proto::GetSetupStateRequest>,
    ) -> Result<Response<proto::GetSetupStateResponse>, Status> {
        let (who, _) = self.0.caller(request, "get_setup_state").await?;
        answer(service::setup_state::states(&self.0.svc, &who).await)
    }

    async fn get_status(
        &self,
        request: Request<proto::GetStatusRequest>,
    ) -> Result<Response<proto::GetStatusResponse>, Status> {
        let _ = self.0.maybe_caller(request, "get_status").await?;
        answer(service::setup::status(&self.0.svc).await)
    }

    async fn get_timezone(
        &self,
        request: Request<proto::GetTimezoneRequest>,
    ) -> Result<Response<proto::GetTimezoneResponse>, Status> {
        let _ = self.0.caller(request, "get_timezone").await?;
        answer(Ok(vizier_core::time::zone()))
    }

    async fn ping(
        &self,
        request: Request<proto::PingRequest>,
    ) -> Result<Response<proto::PingRpcResponse>, Status> {
        let _ = self.0.maybe_caller(request, "ping").await?;
        answer(Ok("pong"))
    }
}
