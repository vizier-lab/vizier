//! `vizier.v1.Integrations`: integrations by id, and the kinds this build offers.

use serde::Deserialize;
use serde_json::Value;
use tonic::codegen::BoxStream;
use tonic::{Request, Response, Status};
use vizier_core::integrations::service::IntegrationPatch;
use vizier_core::service::integrations as service;

use super::{Api, answer, blob, input};
use crate::proto::{self, integrations_server::Integrations};

pub struct IntegrationsRpcs(pub Api);

#[derive(Deserialize)]
struct Update {
    name: Option<String>,
    settings: Option<Value>,
    enabled: Option<bool>,
}

#[tonic::async_trait]
impl Integrations for IntegrationsRpcs {
    async fn delete_integration(
        &self,
        request: Request<proto::DeleteIntegrationRequest>,
    ) -> Result<Response<proto::DeleteIntegrationResponse>, Status> {
        let (who, req) = self.0.caller(request, "delete_integration").await?;
        answer(service::delete(&self.0.svc, &who, &req.id, req.confirm).await)
    }

    async fn get_integration(
        &self,
        request: Request<proto::GetIntegrationRequest>,
    ) -> Result<Response<proto::GetIntegrationResponse>, Status> {
        let (who, req) = self.0.caller(request, "get_integration").await?;
        answer(service::get(&self.0.svc, &who, &req.id).await)
    }

    async fn get_integration_kind_icon(
        &self,
        request: Request<proto::GetIntegrationKindIconRequest>,
    ) -> Result<Response<BoxStream<proto::BlobChunk>>, Status> {
        let (_, req) = self
            .0
            .maybe_caller(request, "get_integration_kind_icon")
            .await?;
        let svg = service::kind_icon(&self.0.svc, &req.id)
            .and_then(|icon| vizier_http::api::v1::integrations::icon_svg(&icon))
            .ok_or_else(|| Status::not_found("no such integration kind"))?;
        Ok(Response::new(blob::bytes("image/svg+xml", None, svg)))
    }

    async fn list_integration_kinds(
        &self,
        request: Request<proto::ListIntegrationKindsRequest>,
    ) -> Result<Response<proto::ListIntegrationKindsResponse>, Status> {
        let (_, req) = self.0.caller(request, "list_integration_kinds").await?;
        let family = match req.family {
            Some(_) => input::<_, FamilyQuery>(&req, &[])?.family,
            None => None,
        };
        answer(service::kinds(&self.0.svc, family).await)
    }

    async fn update_integration(
        &self,
        request: Request<proto::UpdateIntegrationRequest>,
    ) -> Result<Response<proto::UpdateIntegrationResponse>, Status> {
        let (who, req) = self.0.caller(request, "update_integration").await?;
        let body: Update = input(&req, &["id"])?;
        let patch = IntegrationPatch {
            name: body.name,
            settings: body.settings,
            enabled: body.enabled,
        };
        answer(service::update(&self.0.svc, &who, &req.id, patch).await)
    }
}

#[derive(Deserialize)]
struct FamilyQuery {
    family: Option<vizier_core::schema::IntegrationFamily>,
}
