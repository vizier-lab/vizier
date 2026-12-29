//! `vizier.v1.Inbox`: generated from the REST handlers of the same operations.

use tonic::codegen::BoxStream;
use tonic::{Request, Response, Status};

use super::Api;
use crate::proto::{self, inbox_server::Inbox};

pub struct InboxRpcs(pub Api);

#[tonic::async_trait]
impl Inbox for InboxRpcs {
    async fn stream_inbox(
        &self,
        request: Request<proto::StreamInboxRequest>,
    ) -> Result<Response<BoxStream<proto::InboxEvent>>, Status> {
        let (user, message) = self.0.caller(request, "stream_inbox").await?;
        let (out, frames) = flume::unbounded();
        let connection = vizier_http::inbox::InboxConnection::open_on(
            &self.0.deps,
            &user,
            message.category.as_deref(),
            out,
        )
        .await
        .map_err(|e| crate::status::status(&e))?;
        tokio::spawn(connection.run());
        Ok(Response::new(super::live::frames(frames, |json| {
            proto::InboxEvent { json }
        })))
    }
}
