//! `vizier.v1.Plugins`: what is installed, and installing, updating and removing plugins.

use tonic::{Request, Response, Status};
use vizier_core::service::plugins as service;
use vizier_http::api::v1::plugins::{ApproveInstall, PluginPatch, PluginRemoved, StartInstall};

use super::{Api, input, serve};
use crate::proto::{self, plugins_server::Plugins};

pub struct PluginsRpcs(pub Api);

#[tonic::async_trait]
impl Plugins for PluginsRpcs {
    async fn list_plugins(
        &self,
        request: Request<proto::ListPluginsRequest>,
    ) -> Result<Response<proto::ListPluginsResponse>, Status> {
        let (who, _) = self.0.caller(request, "list_plugins").await?;
        serve(service::list(&self.0.svc, &who)).await
    }

    async fn get_plugin(
        &self,
        request: Request<proto::GetPluginRequest>,
    ) -> Result<Response<proto::GetPluginResponse>, Status> {
        let (who, req) = self.0.caller(request, "get_plugin").await?;
        serve(service::get(&self.0.svc, &who, &req.id)).await
    }

    async fn update_plugin(
        &self,
        request: Request<proto::UpdatePluginRequest>,
    ) -> Result<Response<proto::UpdatePluginResponse>, Status> {
        let (who, req) = self.0.caller(request, "update_plugin").await?;
        let body: PluginPatch = input(&req, &["id"])?;
        serve(service::update(&self.0.svc, &who, &req.id, body)).await
    }

    async fn remove_plugin(
        &self,
        request: Request<proto::RemovePluginRequest>,
    ) -> Result<Response<proto::RemovePluginResponse>, Status> {
        let (who, req) = self.0.caller(request, "remove_plugin").await?;
        serve(async { service::remove(&self.0.svc, &who, &req.id, req.confirm.as_deref()).await.map(|()| PluginRemoved { id: req.id.clone() }) }).await
    }

    async fn restart_plugin(
        &self,
        request: Request<proto::RestartPluginRequest>,
    ) -> Result<Response<proto::RestartPluginResponse>, Status> {
        let (who, req) = self.0.caller(request, "restart_plugin").await?;
        serve(service::restart(&self.0.svc, &who, &req.id)).await
    }

    async fn go_back_plugin(
        &self,
        request: Request<proto::GoBackPluginRequest>,
    ) -> Result<Response<proto::GoBackPluginResponse>, Status> {
        let (who, req) = self.0.caller(request, "go_back_plugin").await?;
        serve(service::go_back(&self.0.svc, &who, &req.id)).await
    }

    async fn get_plugin_output(
        &self,
        request: Request<proto::GetPluginOutputRequest>,
    ) -> Result<Response<proto::GetPluginOutputResponse>, Status> {
        let (who, req) = self.0.caller(request, "get_plugin_output").await?;
        serve(service::output(&self.0.svc, &who, &req.id, req.node.as_deref(), req.after.unwrap_or(0))).await
    }

    async fn list_plugin_installs(
        &self,
        request: Request<proto::ListPluginInstallsRequest>,
    ) -> Result<Response<proto::ListPluginInstallsResponse>, Status> {
        let (who, _) = self.0.caller(request, "list_plugin_installs").await?;
        serve(service::list_installs(&self.0.svc, &who)).await
    }

    async fn start_plugin_install(
        &self,
        request: Request<proto::StartPluginInstallRequest>,
    ) -> Result<Response<proto::StartPluginInstallResponse>, Status> {
        let (who, req) = self.0.caller(request, "start_plugin_install").await?;
        let body: StartInstall = input(&req, &[])?;
        serve(service::start_install(&self.0.svc, &who, body)).await
    }

    async fn get_plugin_install(
        &self,
        request: Request<proto::GetPluginInstallRequest>,
    ) -> Result<Response<proto::GetPluginInstallResponse>, Status> {
        let (who, req) = self.0.caller(request, "get_plugin_install").await?;
        serve(service::get_install(&self.0.svc, &who, &req.id)).await
    }

    async fn approve_plugin_install(
        &self,
        request: Request<proto::ApprovePluginInstallRequest>,
    ) -> Result<Response<proto::ApprovePluginInstallResponse>, Status> {
        let (who, req) = self.0.caller(request, "approve_plugin_install").await?;
        let body: ApproveInstall = input(&req, &["id"])?;
        serve(service::approve(&self.0.svc, &who, &req.id, body)).await
    }

    async fn check_plugin_install(
        &self,
        request: Request<proto::CheckPluginInstallRequest>,
    ) -> Result<Response<proto::CheckPluginInstallResponse>, Status> {
        let (who, req) = self.0.caller(request, "check_plugin_install").await?;
        serve(service::check_install(&self.0.svc, &who, &req.id)).await
    }

    async fn cancel_plugin_install(
        &self,
        request: Request<proto::CancelPluginInstallRequest>,
    ) -> Result<Response<proto::CancelPluginInstallResponse>, Status> {
        let (who, req) = self.0.caller(request, "cancel_plugin_install").await?;
        serve(service::cancel(&self.0.svc, &who, &req.id)).await
    }

    async fn retry_plugin_install(
        &self,
        request: Request<proto::RetryPluginInstallRequest>,
    ) -> Result<Response<proto::RetryPluginInstallResponse>, Status> {
        let (who, req) = self.0.caller(request, "retry_plugin_install").await?;
        serve(service::retry(&self.0.svc, &who, &req.id)).await
    }

    async fn get_plugin_install_output(
        &self,
        request: Request<proto::GetPluginInstallOutputRequest>,
    ) -> Result<Response<proto::GetPluginInstallOutputResponse>, Status> {
        let (who, req) = self.0.caller(request, "get_plugin_install_output").await?;
        serve(service::install_output(&self.0.svc, &who, &req.id, req.after.unwrap_or(0))).await
    }
}
