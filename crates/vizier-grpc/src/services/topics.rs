//! `vizier.v1.Topics`: generated from the REST handlers of the same operations.

use tonic::codegen::BoxStream;
use tonic::{Request, Response, Status};

use super::{Api, input, pick, serve};
use crate::proto::{self, topics_server::Topics};
use vizier_http::api::v1::agents::channel::*;

pub struct TopicsRpcs(pub Api);

#[tonic::async_trait]
impl Topics for TopicsRpcs {
    async fn clear_topic_files(
        &self,
        request: Request<proto::ClearTopicFilesRequest>,
    ) -> Result<Response<proto::ClearTopicFilesResponse>, Status> {
        let (user, message) = self.0.caller(request, "clear_topic_files").await?;
        let agent_id = message.agent_id;
        let channel_id = message.channel_id;
        let topic_id = message.topic_id;
        serve(async {
            vizier_core::service::topics::clear_files(
                &self.0.svc,
                &user,
                &agent_id,
                &channel_id,
                topic_id,
            )
            .await
        })
        .await
    }

    async fn delete_topic(
        &self,
        request: Request<proto::DeleteTopicRequest>,
    ) -> Result<Response<proto::DeleteTopicResponse>, Status> {
        let (user, message) = self.0.caller(request, "delete_topic").await?;
        let agent_id = message.agent_id;
        let channel_id = message.channel_id;
        let topic_id = message.topic_id;
        serve(async {
            vizier_core::service::topics::delete(
                &self.0.svc,
                &user,
                &agent_id,
                &channel_id,
                topic_id,
            )
            .await
        })
        .await
    }

    async fn get_detached_script(
        &self,
        request: Request<proto::GetDetachedScriptRequest>,
    ) -> Result<Response<proto::GetDetachedScriptResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_detached_script").await?;
        let agent_id = message.agent_id;
        let channel_id = message.channel_id;
        let topic_id = message.topic_id;
        let script_id = message.script_id;
        serve(async {
            vizier_core::service::detached::get(
                &self.0.svc,
                &user,
                &agent_id,
                &channel_id,
                &topic_id,
                &script_id,
            )
            .await
        })
        .await
    }

    async fn get_subagent(
        &self,
        request: Request<proto::GetSubagentRequest>,
    ) -> Result<Response<proto::GetSubagentResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_subagent").await?;
        let agent_id = message.agent_id;
        let channel_id = message.channel_id;
        let topic_id = message.topic_id;
        let subagent_id = message.subagent_id;
        serve(async {
            vizier_core::service::subagents::get(
                &self.0.svc,
                &user,
                &agent_id,
                &channel_id,
                &topic_id,
                &subagent_id,
            )
            .await
        })
        .await
    }

    async fn get_subagent_history(
        &self,
        request: Request<proto::GetSubagentHistoryRequest>,
    ) -> Result<Response<proto::GetSubagentHistoryResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_subagent_history").await?;
        let agent_id = message.agent_id;
        let channel_id = message.channel_id;
        let topic_id = message.topic_id;
        let subagent_id = message.subagent_id;
        serve(async {
            match vizier_core::service::subagents::history(
                &self.0.svc,
                &user,
                &agent_id,
                &channel_id,
                &topic_id,
                &subagent_id,
            )
            .await
            {
                Ok(rows) => Ok(rows),
                Err(e) => Err(e),
            }
        })
        .await
    }

    async fn get_topic(
        &self,
        request: Request<proto::GetTopicRequest>,
    ) -> Result<Response<proto::GetTopicResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_topic").await?;
        let agent_id = message.agent_id;
        let channel_id = message.channel_id;
        let topic_id = message.topic_id;
        serve(async {
            vizier_core::service::topics::detail(
                &self.0.svc,
                &user,
                &agent_id,
                &channel_id,
                topic_id,
            )
            .await
        })
        .await
    }

    async fn get_topic_history(
        &self,
        request: Request<proto::GetTopicHistoryRequest>,
    ) -> Result<Response<proto::GetTopicHistoryResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_topic_history").await?;
        let params: HistoryQuery = input(&message, &[])?;
        let agent_id = message.agent_id;
        let channel_id = message.channel_id;
        let topic_id = message.topic_id;
        serve(async {
            vizier_core::service::topics::history(
                &self.0.svc,
                &user,
                &agent_id,
                &channel_id,
                topic_id,
                params.before,
                params.before_seq,
                params.limit,
                params
                    .since
                    .map(|at| vizier_core::service::topics::HistoryFrom {
                        at,
                        seq: params.since_seq,
                    }),
            )
            .await
        })
        .await
    }

    async fn get_ui_frame(
        &self,
        request: Request<proto::GetUiFrameRequest>,
    ) -> Result<Response<BoxStream<proto::BlobChunk>>, Status> {
        let (_, message) = self.0.maybe_caller(request, "get_ui_frame").await?;
        let frame = vizier_core::service::ui_pages::frame(&self.0.svc, &message.ticket)
            .await
            .map_err(|e| crate::status::status(&e))?;
        let page = vizier_http::api::v1::agents::ui_pages::frame_document(&frame);
        Ok(Response::new(super::blob::bytes(
            "text/html; charset=utf-8",
            None,
            page.into_bytes(),
        )))
    }

    async fn get_ui_frame_asset(
        &self,
        request: Request<proto::GetUiFrameAssetRequest>,
    ) -> Result<Response<BoxStream<proto::BlobChunk>>, Status> {
        let (_, message) = self.0.maybe_caller(request, "get_ui_frame_asset").await?;
        let asset = vizier_core::service::ui_pages::frame_asset(
            &self.0.svc,
            &message.ticket,
            &message.path,
        )
        .await
        .map_err(|e| crate::status::status(&e))?;
        let stream = super::blob::blob(
            &asset.blob,
            message.range.as_deref(),
            &asset.media_type,
            None,
        )
        .await?;
        Ok(Response::new(stream))
    }

    async fn get_ui_page(
        &self,
        request: Request<proto::GetUiPageRequest>,
    ) -> Result<Response<proto::GetUiPageResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_ui_page").await?;
        let agent_id = message.agent_id;
        let channel_id = message.channel_id;
        let topic_id = message.topic_id;
        let page_id = message.page_id;
        serve(async {
            vizier_core::service::ui_pages::get_page(
                &self.0.svc,
                &user,
                &agent_id,
                &channel_id,
                &topic_id,
                &page_id,
            )
            .await
        })
        .await
    }

    async fn get_ui_page_frame_ticket(
        &self,
        request: Request<proto::GetUiPageFrameTicketRequest>,
    ) -> Result<Response<proto::GetUiPageFrameTicketResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_ui_page_frame_ticket").await?;
        let agent_id = message.agent_id;
        let channel_id = message.channel_id;
        let topic_id = message.topic_id;
        let page_id = message.page_id;
        let version = message.version;
        serve(async {
            vizier_core::service::ui_pages::frame_ticket(
                &self.0.svc,
                &user,
                &agent_id,
                &channel_id,
                &topic_id,
                &page_id,
                version,
            )
            .await
        })
        .await
    }

    async fn get_ui_page_version(
        &self,
        request: Request<proto::GetUiPageVersionRequest>,
    ) -> Result<Response<BoxStream<proto::BlobChunk>>, Status> {
        let (user, message) = self.0.caller(request, "get_ui_page_version").await?;
        let html = vizier_core::service::ui_pages::get_version(
            &self.0.svc,
            &user,
            &message.agent_id,
            &message.channel_id,
            &message.topic_id,
            &message.page_id,
            message.version,
        )
        .await
        .map_err(|e| crate::status::status(&e))?;
        Ok(Response::new(super::blob::bytes(
            "text/plain; charset=utf-8",
            None,
            html.into_bytes(),
        )))
    }

    async fn list_detached_scripts(
        &self,
        request: Request<proto::ListDetachedScriptsRequest>,
    ) -> Result<Response<proto::ListDetachedScriptsResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_detached_scripts").await?;
        let agent_id = message.agent_id;
        let channel_id = message.channel_id;
        let topic_id = message.topic_id;
        serve(async {
            vizier_core::service::detached::list(
                &self.0.svc,
                &user,
                &agent_id,
                &channel_id,
                &topic_id,
            )
            .await
        })
        .await
    }

    async fn list_subagents(
        &self,
        request: Request<proto::ListSubagentsRequest>,
    ) -> Result<Response<proto::ListSubagentsResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_subagents").await?;
        let agent_id = message.agent_id;
        let channel_id = message.channel_id;
        let topic_id = message.topic_id;
        serve(async {
            vizier_core::service::subagents::list(
                &self.0.svc,
                &user,
                &agent_id,
                &channel_id,
                &topic_id,
            )
            .await
        })
        .await
    }

    async fn list_topic_files(
        &self,
        request: Request<proto::ListTopicFilesRequest>,
    ) -> Result<Response<proto::ListTopicFilesResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_topic_files").await?;
        let params: FilesQuery = pick(&message, &["offset", "limit"])?;
        let agent_id = message.agent_id;
        let channel_id = message.channel_id;
        let topic_id = message.topic_id;
        serve(async {
            vizier_core::service::topics::list_files(
                &self.0.svc,
                &user,
                &agent_id,
                &channel_id,
                topic_id,
                params.offset,
                params.limit,
            )
            .await
            .map(|p| vizier_core::service::page::Page {
                items: p.items,
                total: p.total,
                counts: Default::default(),
            })
        })
        .await
    }

    async fn list_topic_prompts(
        &self,
        request: Request<proto::ListTopicPromptsRequest>,
    ) -> Result<Response<proto::ListTopicPromptsResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_topic_prompts").await?;
        let agent_id = message.agent_id;
        let channel_id = message.channel_id;
        let topic_id = message.topic_id;
        serve(async {
            vizier_core::service::topics::prompts(
                &self.0.svc,
                &user,
                &agent_id,
                &channel_id,
                topic_id,
            )
            .await
        })
        .await
    }

    async fn list_topics(
        &self,
        request: Request<proto::ListTopicsRequest>,
    ) -> Result<Response<proto::ListTopicsResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_topics").await?;
        let agent_id = message.agent_id;
        let channel_id = message.channel_id;
        serve(async {
            vizier_core::service::topics::list(&self.0.svc, &user, &agent_id, &channel_id).await
        })
        .await
    }

    async fn promote_topic_file(
        &self,
        request: Request<proto::PromoteTopicFileRequest>,
    ) -> Result<Response<proto::PromoteTopicFileResponse>, Status> {
        let (user, message) = self.0.caller(request, "promote_topic_file").await?;
        let body: PromoteFileRequest = input(&message, &["agent_id", "channel_id", "topic_id"])?;
        let agent_id = message.agent_id;
        let channel_id = message.channel_id;
        let topic_id = message.topic_id;
        serve(async {
            vizier_core::service::topics::promote_file(
                &self.0.svc,
                &user,
                &agent_id,
                &channel_id,
                topic_id,
                &body.filename,
                body.name.as_deref(),
            )
            .await
        })
        .await
    }

    async fn rename_topic(
        &self,
        request: Request<proto::RenameTopicRequest>,
    ) -> Result<Response<proto::RenameTopicResponse>, Status> {
        let (user, message) = self.0.caller(request, "rename_topic").await?;
        let body: RenameTopicRequest = input(&message, &["agent_id", "channel_id", "topic_id"])?;
        let agent_id = message.agent_id;
        let channel_id = message.channel_id;
        let topic_id = message.topic_id;
        serve(async {
            vizier_core::service::topics::rename(
                &self.0.svc,
                &user,
                &agent_id,
                &channel_id,
                topic_id,
                &body.title,
            )
            .await
        })
        .await
    }
}
