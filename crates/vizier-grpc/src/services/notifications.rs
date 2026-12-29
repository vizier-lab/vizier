//! `vizier.v1.Notifications`: generated from the REST handlers of the same operations.

use tonic::{Request, Response, Status};

use super::{Api, pick, serve};
use crate::proto::{self, notifications_server::Notifications};
use vizier_http::api::v1::notifications::*;

pub struct NotificationsRpcs(pub Api);

#[tonic::async_trait]
impl Notifications for NotificationsRpcs {
    async fn count_notifications(
        &self,
        request: Request<proto::CountNotificationsRequest>,
    ) -> Result<Response<proto::CountNotificationsResponse>, Status> {
        let (user, message) = self.0.caller(request, "count_notifications").await?;
        serve(vizier_core::service::notifications::count(
            &self.0.svc,
            &user,
            message.category.as_deref(),
        ))
        .await
    }

    async fn list_notifications(
        &self,
        request: Request<proto::ListNotificationsRequest>,
    ) -> Result<Response<proto::ListNotificationsResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_notifications").await?;
        let query: NotificationQuery = pick(&message, &["filter", "before", "limit"])?;
        serve(async {
            match vizier_core::service::notifications::list(
                &self.0.svc,
                &user,
                query.filter.as_deref(),
                message.category.as_deref(),
                query.before.as_deref(),
                query.limit,
            )
            .await
            {
                Ok(page) => Ok(page),
                Err(e) => Err(e),
            }
        })
        .await
    }

    async fn list_unread_chats(
        &self,
        request: Request<proto::ListUnreadChatsRequest>,
    ) -> Result<Response<proto::ListUnreadChatsResponse>, Status> {
        let (user, _) = self.0.caller(request, "list_unread_chats").await?;
        serve(async { vizier_core::service::notifications::chat_unread(&self.0.svc, &user).await })
            .await
    }

    async fn read_all_notifications(
        &self,
        request: Request<proto::ReadAllNotificationsRequest>,
    ) -> Result<Response<proto::ReadAllNotificationsResponse>, Status> {
        let (user, message) = self.0.caller(request, "read_all_notifications").await?;
        serve(vizier_core::service::notifications::read_all(
            &self.0.svc,
            &user,
            message.category.as_deref(),
        ))
        .await
    }

    async fn read_chat_notifications(
        &self,
        request: Request<proto::ReadChatNotificationsRequest>,
    ) -> Result<Response<proto::ReadChatNotificationsResponse>, Status> {
        let (user, message) = self.0.caller(request, "read_chat_notifications").await?;
        serve(vizier_core::service::notifications::mark_chat_read(
            &self.0.svc,
            &user,
            message.href.as_deref(),
            message.category.as_deref(),
        ))
        .await
    }

    async fn set_notification_read(
        &self,
        request: Request<proto::SetNotificationReadRequest>,
    ) -> Result<Response<proto::SetNotificationReadResponse>, Status> {
        let (user, message) = self.0.caller(request, "set_notification_read").await?;
        serve(vizier_core::service::notifications::set_read(
            &self.0.svc,
            &user,
            message.id,
            message.read,
            message.category.as_deref(),
        ))
        .await
    }
}
