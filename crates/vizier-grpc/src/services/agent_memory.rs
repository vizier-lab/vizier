//! `vizier.v1.AgentMemory`: generated from the REST handlers of the same operations.

use tonic::{Request, Response, Status};

use super::{Api, input, listed, pick, serve};
use crate::proto::{self, agent_memory_server::AgentMemory};
use vizier_core::service::memory::CreateMemoryRequest;
use vizier_core::service::memory::ListMemoryParams;
use vizier_core::service::memory::MemoryHistoryQuery;
use vizier_core::service::memory::MemoryRollbackRequest;
use vizier_core::service::memory::QueryMemoryRequest;
use vizier_core::service::memory::UpdateMemoryRequest;

pub struct AgentMemoryRpcs(pub Api);

#[tonic::async_trait]
impl AgentMemory for AgentMemoryRpcs {
    async fn create_memory(
        &self,
        request: Request<proto::CreateMemoryRequest>,
    ) -> Result<Response<proto::CreateMemoryRpcResponse>, Status> {
        let (user, message) = self.0.caller(request, "create_memory").await?;
        let body: CreateMemoryRequest = input(&message, &["agent_id"])?;
        let agent_id = message.agent_id;
        serve(async {
            let created =
                vizier_core::service::memory::create(&self.0.svc, &user, &agent_id, body).await?;
            Ok(created)
        })
        .await
    }

    async fn delete_memory(
        &self,
        request: Request<proto::DeleteMemoryRequest>,
    ) -> Result<Response<proto::DeleteMemoryResponse>, Status> {
        let (user, msg_in) = self.0.caller(request, "delete_memory").await?;
        let agent_id = msg_in.agent_id;
        let slug = msg_in.slug;
        serve(async {
            let message =
                vizier_core::service::memory::delete(&self.0.svc, &user, &agent_id, None, slug)
                    .await?;
            Ok(message)
        })
        .await
    }

    async fn get_memory(
        &self,
        request: Request<proto::GetMemoryRequest>,
    ) -> Result<Response<proto::GetMemoryResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_memory").await?;
        let agent_id = message.agent_id;
        let slug = message.slug;
        serve(async {
            let detail =
                vizier_core::service::memory::detail(&self.0.svc, &user, &agent_id, None, slug)
                    .await?;
            Ok(detail)
        })
        .await
    }

    async fn list_memories(
        &self,
        request: Request<proto::ListMemoriesRequest>,
    ) -> Result<Response<proto::ListMemoriesResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_memories").await?;
        let params: ListMemoryParams = pick(&message, &["bundle"])?;
        let agent_id = message.agent_id;
        serve(async {
            let list =
                vizier_core::service::memory::list(&self.0.svc, &user, &agent_id, params).await?;
            Ok(list)
        })
        .await
    }

    async fn list_memory_bundles(
        &self,
        request: Request<proto::ListMemoryBundlesRequest>,
    ) -> Result<Response<proto::ListMemoryBundlesResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_memory_bundles").await?;
        let query: vizier_core::service::page::ListQuery = pick(
            &message,
            &["q", "filter", "sort", "order", "offset", "limit"],
        )?;
        let agent_id = message.agent_id;
        serve(async {
            let bundles =
                vizier_core::service::memory::list_bundles(&self.0.svc, &user, &agent_id).await?;
            listed(
                bundles,
                &vizier_core::service::memory::BundleListing,
                &query,
            )
        })
        .await
    }

    async fn list_memory_history(
        &self,
        request: Request<proto::ListMemoryHistoryRequest>,
    ) -> Result<Response<proto::ListMemoryHistoryResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_memory_history").await?;
        let q: MemoryHistoryQuery = pick(&message, &["offset", "limit", "seq", "from", "to"])?;
        let agent_id = message.agent_id;
        let bundle = message.bundle;
        let path = message.path;
        serve(async {
            let history = vizier_core::service::memory::history(
                &self.0.svc,
                &user,
                &agent_id,
                bundle,
                &path,
                q,
            )
            .await?;
            Ok(history)
        })
        .await
    }

    async fn query_memories(
        &self,
        request: Request<proto::QueryMemoriesRequest>,
    ) -> Result<Response<proto::QueryMemoriesResponse>, Status> {
        let (user, message) = self.0.caller(request, "query_memories").await?;
        let params: QueryMemoryRequest = input(&message, &[])?;
        let agent_id = message.agent_id;
        serve(async {
            let passages =
                vizier_core::service::memory::query(&self.0.svc, &user, &agent_id, params).await?;
            Ok(passages)
        })
        .await
    }

    async fn rollback_memory(
        &self,
        request: Request<proto::RollbackMemoryRequest>,
    ) -> Result<Response<proto::RollbackMemoryResponse>, Status> {
        let (user, message) = self.0.caller(request, "rollback_memory").await?;
        let body: MemoryRollbackRequest = input(&message, &["agent_id", "bundle", "path"])?;
        let agent_id = message.agent_id;
        let bundle = message.bundle;
        let path = message.path;
        serve(async {
            let res = vizier_core::service::memory::rollback(
                &self.0.svc,
                &user,
                &agent_id,
                bundle,
                &path,
                body,
            )
            .await?;
            Ok(res)
        })
        .await
    }

    async fn update_memory(
        &self,
        request: Request<proto::UpdateMemoryRequest>,
    ) -> Result<Response<proto::UpdateMemoryRpcResponse>, Status> {
        let (user, message) = self.0.caller(request, "update_memory").await?;
        let body: UpdateMemoryRequest = input(&message, &["agent_id", "slug"])?;
        let agent_id = message.agent_id;
        let slug = message.slug;
        serve(async {
            let updated = vizier_core::service::memory::update(
                &self.0.svc,
                &user,
                &agent_id,
                None,
                slug,
                body,
            )
            .await?;
            Ok(updated)
        })
        .await
    }
}
