//! `vizier.v1.InstallIntegrations`: what the whole install allows, and the global MCP servers.

use tonic::{Request, Response, Status};
use vizier_core::service::install_integrations as service;
use vizier_http::api::v1::install_integrations::{
    CreateGlobalServer, InstallEventsQuery, UpdateGlobalServer,
};

use super::{Api, input, pick, serve};
use crate::proto::{self, install_integrations_server::InstallIntegrations};

pub struct InstallIntegrationsRpcs(pub Api);

#[tonic::async_trait]
impl InstallIntegrations for InstallIntegrationsRpcs {
    async fn create_global_server(
        &self,
        request: Request<proto::CreateGlobalServerRequest>,
    ) -> Result<Response<proto::CreateGlobalServerResponse>, Status> {
        let (who, req) = self.0.caller(request, "create_global_server").await?;
        let body: CreateGlobalServer = input(&req, &[])?;
        serve(service::create_server(&self.0.svc, &who, body.into())).await
    }

    async fn delete_global_server(
        &self,
        request: Request<proto::DeleteGlobalServerRequest>,
    ) -> Result<Response<proto::DeleteGlobalServerResponse>, Status> {
        let (who, req) = self.0.caller(request, "delete_global_server").await?;
        serve(service::delete_server(
            &self.0.svc,
            &who,
            &req.id,
            req.confirm,
        ))
        .await
    }

    async fn list_global_servers(
        &self,
        request: Request<proto::ListGlobalServersRequest>,
    ) -> Result<Response<proto::ListGlobalServersResponse>, Status> {
        let (who, _) = self.0.caller(request, "list_global_servers").await?;
        serve(service::list_servers(&self.0.svc, &who)).await
    }

    async fn list_install_integration_events(
        &self,
        request: Request<proto::ListInstallIntegrationEventsRequest>,
    ) -> Result<Response<proto::ListInstallIntegrationEventsResponse>, Status> {
        let (who, req) = self
            .0
            .caller(request, "list_install_integration_events")
            .await?;
        let query: InstallEventsQuery = pick(&req, &["before", "limit"])?;
        serve(service::list_events(
            &self.0.svc,
            &who,
            query.before,
            query.limit,
        ))
        .await
    }

    async fn list_install_kinds(
        &self,
        request: Request<proto::ListInstallKindsRequest>,
    ) -> Result<Response<proto::ListInstallKindsResponse>, Status> {
        let (who, _) = self.0.caller(request, "list_install_kinds").await?;
        serve(service::list_kinds(&self.0.svc, &who)).await
    }

    async fn set_install_kind(
        &self,
        request: Request<proto::SetInstallKindRequest>,
    ) -> Result<Response<proto::SetInstallKindResponse>, Status> {
        let (who, req) = self.0.caller(request, "set_install_kind").await?;
        serve(service::set_kind(&self.0.svc, &who, &req.kind, req.on)).await
    }

    async fn update_global_server(
        &self,
        request: Request<proto::UpdateGlobalServerRequest>,
    ) -> Result<Response<proto::UpdateGlobalServerResponse>, Status> {
        let (who, req) = self.0.caller(request, "update_global_server").await?;
        let body: UpdateGlobalServer = input(&req, &["id"])?;
        serve(service::update_server(
            &self.0.svc,
            &who,
            &req.id,
            body.into(),
        ))
        .await
    }
}
