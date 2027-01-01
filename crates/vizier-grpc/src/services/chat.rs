//! `vizier.v1.Chat`: generated from the REST handlers of the same operations.

use tonic::codegen::BoxStream;
use tonic::{Request, Response, Status};

use vizier_core::service::ServiceError;

use super::{Api, input, serve};
use crate::proto::{self, chat_server::Chat};
use vizier_core::service::action_review::ActionReviewRequest;
use vizier_core::service::agents::BtwRequest;
use vizier_core::service::agents::ChatRequest;

pub struct ChatRpcs(pub Api);

#[tonic::async_trait]
impl Chat for ChatRpcs {
    async fn review_action(
        &self,
        request: Request<proto::ReviewActionRequest>,
    ) -> Result<Response<proto::ReviewActionResponse>, Status> {
        let (user, message) = self.0.caller(request, "review_action").await?;
        let body: ActionReviewRequest = input(&message, &["agent_id"])?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::action_review::review(&self.0.svc, &user, &agent_id, body).await
        })
        .await
    }

    async fn send_agent_btw(
        &self,
        request: Request<proto::SendAgentBtwRequest>,
    ) -> Result<Response<proto::SendAgentBtwResponse>, Status> {
        let (user, message) = self.0.caller(request, "send_agent_btw").await?;
        let body: BtwRequest = input(&message, &["agent_id"])?;
        let agent_id = message.agent_id;
        serve(async {
            use vizier_core::service::agents::BtwReply;
            match vizier_core::service::agents::btw(&self.0.svc, &user, &agent_id, body).await {
                Ok(BtwReply::Answer(answer)) => Ok(answer),
                Ok(BtwReply::RetryAfter { secs }) => Err(ServiceError::RateLimited(format!(
                    "slow down — try again in {secs}s"
                ))),
                Err(e) => Err(e),
            }
        })
        .await
    }

    async fn send_agent_chat(
        &self,
        request: Request<proto::SendAgentChatRequest>,
    ) -> Result<Response<proto::SendAgentChatResponse>, Status> {
        let (user, message) = self.0.caller(request, "send_agent_chat").await?;
        let body: ChatRequest = input(&message, &["agent_id"])?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::agents::chat(&self.0.svc, &user, &agent_id, body).await
        })
        .await
    }

    async fn stream_topic_chat(
        &self,
        request: Request<tonic::Streaming<proto::ChatClientFrame>>,
    ) -> Result<Response<BoxStream<proto::ChatServerFrame>>, Status> {
        /// The first frame: which conversation the stream opens, as the WebSocket's path names it.
        #[derive(serde::Deserialize)]
        struct OpenTopic {
            agent_id: String,
            channel_id: String,
            topic_id: String,
        }

        let (user, mut inbound) = self.0.caller(request, "stream_topic_chat").await?;
        let first = inbound
            .message()
            .await?
            .ok_or_else(|| Status::invalid_argument("the first frame names the topic to open"))?;
        let open: OpenTopic =
            serde_json::from_value(super::live::json(first.json)).map_err(|e| {
                Status::invalid_argument(format!("the first frame names the topic to open: {e}"))
            })?;
        let (out, frames) = flume::unbounded();
        let mut topic = vizier_http::topic::TopicConnection::open_on(
            &self.0.deps,
            self.0.limits.client.clone(),
            &user,
            &open.agent_id,
            &open.channel_id,
            &open.topic_id,
            out,
        )
        .await
        .map_err(|e| crate::status::status(&e))?;
        let outbound = topic.outbound().map(|o| tokio::spawn(o.run()));
        // The client's frames, in order, until it closes its half or goes away.
        tokio::spawn(async move {
            while let Ok(Some(frame)) = inbound.message().await {
                topic.handle_inbound(super::live::json(frame.json)).await;
            }
            topic.close();
            if let Some(outbound) = outbound {
                outbound.abort();
            }
        });
        Ok(Response::new(super::live::frames(frames, |json| {
            proto::ChatServerFrame { json }
        })))
    }
}
