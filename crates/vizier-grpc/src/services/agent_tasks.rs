//! `vizier.v1.AgentTasks`: generated from the REST handlers of the same operations.

use tonic::{Request, Response, Status};

use super::{Api, body_field, input, listed, pick, serve};
use crate::proto::{self, agent_tasks_server::AgentTasks};
use vizier_core::service::tasks::CreateTaskRequest;
use vizier_http::api::v1::agents::task::*;

pub struct AgentTasksRpcs(pub Api);

#[tonic::async_trait]
impl AgentTasks for AgentTasksRpcs {
    async fn create_task(
        &self,
        request: Request<proto::CreateTaskRpcRequest>,
    ) -> Result<Response<proto::CreateTaskResponse>, Status> {
        let (user, message) = self.0.caller(request, "create_task").await?;
        let body: CreateTaskRequest = input(&message, &["agent_id"])?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::tasks::create(&self.0.svc, &user, &agent_id, body).await
        })
        .await
    }

    async fn delete_task(
        &self,
        request: Request<proto::DeleteTaskRequest>,
    ) -> Result<Response<proto::DeleteTaskResponse>, Status> {
        let (user, msg_in) = self.0.caller(request, "delete_task").await?;
        let agent_id = msg_in.agent_id;
        let slug = msg_in.slug;
        serve(async {
            vizier_core::service::tasks::delete(&self.0.svc, &user, &agent_id, &slug).await
        })
        .await
    }

    async fn get_task(
        &self,
        request: Request<proto::GetTaskRequest>,
    ) -> Result<Response<proto::GetTaskResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_task").await?;
        let agent_id = message.agent_id;
        let slug = message.slug;
        serve(async {
            vizier_core::service::tasks::get(&self.0.svc, &user, &agent_id, &slug).await
        })
        .await
    }

    async fn get_task_run_history(
        &self,
        request: Request<proto::GetTaskRunHistoryRequest>,
    ) -> Result<Response<proto::GetTaskRunHistoryResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_task_run_history").await?;
        let params: vizier_http::api::v1::agents::channel::HistoryQuery = input(&message, &[])?;
        let agent_id = message.agent_id;
        let slug = message.slug;
        let run_id = chrono::DateTime::parse_from_rfc3339(&message.run_id)
            .map(|at| at.with_timezone(&chrono::Local))
            .map_err(|e| Status::invalid_argument(format!("run_id: {e}")))?;
        serve(async {
            match vizier_core::service::tasks::run_history(
                &self.0.svc,
                &user,
                &agent_id,
                &slug,
                run_id,
                params.before,
                params.before_seq,
                params.limit,
            )
            .await
            {
                Ok(history) => Ok(history),
                Err(e) => Err(e),
            }
        })
        .await
    }

    async fn list_task_runs(
        &self,
        request: Request<proto::ListTaskRunsRequest>,
    ) -> Result<Response<proto::ListTaskRunsResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_task_runs").await?;
        let params: RunsQuery = input(&message, &[])?;
        let agent_id = message.agent_id;
        let slug = message.slug;
        serve(async {
            match vizier_core::service::tasks::list_runs(
                &self.0.svc,
                &user,
                &agent_id,
                &slug,
                params.before,
                params.before_id,
                params.limit,
            )
            .await
            {
                Ok(runs) => Ok(runs),
                Err(e) => Err(e),
            }
        })
        .await
    }

    async fn list_tasks(
        &self,
        request: Request<proto::ListTasksRequest>,
    ) -> Result<Response<proto::ListTasksResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_tasks").await?;
        let params: GetTasksQuery = pick(
            &message,
            &["q", "filter", "sort", "order", "offset", "limit"],
        )?;
        let list: vizier_core::service::page::ListQuery = pick(
            &message,
            &["q", "filter", "sort", "order", "offset", "limit"],
        )?;
        let agent_id = message.agent_id;
        serve(async {
            match vizier_core::service::tasks::list(&self.0.svc, &user, &agent_id, params.is_active)
                .await
            {
                Ok(response) => listed(response, &vizier_core::service::tasks::TaskListing, &list),
                Err(e) => Err(e),
            }
        })
        .await
    }

    async fn update_task(
        &self,
        request: Request<proto::UpdateTaskRequest>,
    ) -> Result<Response<proto::UpdateTaskResponse>, Status> {
        let (user, message) = self.0.caller(request, "update_task").await?;
        let body: CreateTaskRequest = body_field(&message)?;
        let agent_id = message.agent_id;
        let slug = message.slug;
        serve(async {
            vizier_core::service::tasks::update(&self.0.svc, &user, &agent_id, &slug, body).await
        })
        .await
    }
}
