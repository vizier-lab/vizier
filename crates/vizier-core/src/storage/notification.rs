//! The notification inbox's storage concern (`specs/029-webui-notifications/
//! contracts/notification-storage.md`): two tables, the exactly-once insert behind `event_key`,
//! per-person read state, keyset paging and the retention window.

use crate::time::Timestamp;
use anyhow::Result;


use crate::{
    schema::{
        ChatUnread, InsertedNotification, NotificationKind, NotificationCounts, NotificationDraft, NotificationFilter,
        NotificationItem,
    },
    storage::VizierStorage,
};

/// The retained window: older rows are neither listed nor counted, whatever the purge has done.
pub const RETENTION_DAYS: i64 = 30;

/// One notification's inbox read.
#[async_trait::async_trait]
pub trait NotificationStorage {
    /// Idempotent batch insert on `event_key`; returns the rows this call actually inserted,
    /// so a duplicate announces nothing.
    async fn insert_notifications(
        &self,
        drafts: &[NotificationDraft],
    ) -> Result<Vec<InsertedNotification>>;

    /// Newest first, filtered by state, category and the visible agent whitelist. Here and below,
    /// no `kinds` means every row.
    async fn list_notifications(
        &self,
        user_id: &str,
        agents: &[String],
        filter: NotificationFilter,
        kinds: &[NotificationKind],
        before: Option<(Timestamp, i64)>,
        limit: usize,
    ) -> Result<Vec<NotificationItem>>;

    /// Over the visible agents and the retention window, whatever the selected filter.
    async fn notification_counts(
        &self,
        user_id: &str,
        agents: &[String],
        kinds: &[NotificationKind],
    ) -> Result<NotificationCounts>;

    /// The highest id this person may see over the visible agents and the retention window,
    /// or `0` when there is none. Ids only grow, so a client that holds this id has seen
    /// everything up to it.
    async fn latest_notification_id(
        &self,
        user_id: &str,
        agents: &[String],
        kinds: &[NotificationKind],
    ) -> Result<i64>;

    /// Read/unread for one visible notification; false when missing, invisible or expired.
    async fn set_notification_read(
        &self,
        user_id: &str,
        notification_id: i64,
        read: bool,
        at: Timestamp,
        agents: &[String],
    ) -> Result<bool>;

    /// Marks every visible, retained unread notification read; returns rows inserted.
    async fn mark_all_notifications_read(
        &self,
        user_id: &str,
        at: Timestamp,
        agents: &[String],
        kinds: &[NotificationKind],
    ) -> Result<u64>;

    async fn purge_notifications_before(&self, at: Timestamp) -> Result<usize>;

    /// Startup orphan cleanup: drop rows whose agent is gone, closing a delete/insert race.
    async fn purge_orphaned_notifications(&self) -> Result<usize>;

    /// The replies `user_id` has not read, per conversation, in the visible `agents`.
    async fn chat_unread(&self, user_id: &str, agents: &[String]) -> Result<Vec<ChatUnread>>;

    /// Marks every reply of one conversation read for `user_id`; returns how many.
    async fn mark_chat_read(&self, user_id: &str, href: &str, at: Timestamp, agents: &[String]) -> Result<u64>;
}

#[async_trait::async_trait]
impl NotificationStorage for VizierStorage {
    async fn insert_notifications(
        &self,
        drafts: &[NotificationDraft],
    ) -> Result<Vec<InsertedNotification>> {
        self.0.insert_notifications(drafts).await
    }

    async fn list_notifications(
        &self,
        user_id: &str,
        agents: &[String],
        filter: NotificationFilter,
        kinds: &[NotificationKind],
        before: Option<(Timestamp, i64)>,
        limit: usize,
    ) -> Result<Vec<NotificationItem>> {
        self.0
            .list_notifications(user_id, agents, filter, kinds, before, limit)
            .await
    }

    async fn notification_counts(
        &self,
        user_id: &str,
        agents: &[String],
        kinds: &[NotificationKind],
    ) -> Result<NotificationCounts> {
        self.0.notification_counts(user_id, agents, kinds).await
    }

    async fn latest_notification_id(
        &self,
        user_id: &str,
        agents: &[String],
        kinds: &[NotificationKind],
    ) -> Result<i64> {
        self.0.latest_notification_id(user_id, agents, kinds).await
    }

    async fn set_notification_read(
        &self,
        user_id: &str,
        notification_id: i64,
        read: bool,
        at: Timestamp,
        agents: &[String],
    ) -> Result<bool> {
        self.0
            .set_notification_read(user_id, notification_id, read, at, agents)
            .await
    }

    async fn mark_all_notifications_read(
        &self,
        user_id: &str,
        at: Timestamp,
        agents: &[String],
        kinds: &[NotificationKind],
    ) -> Result<u64> {
        self.0.mark_all_notifications_read(user_id, at, agents, kinds).await
    }

    async fn purge_notifications_before(&self, at: Timestamp) -> Result<usize> {
        self.0.purge_notifications_before(at).await
    }

    async fn purge_orphaned_notifications(&self) -> Result<usize> {
        self.0.purge_orphaned_notifications().await
    }

    async fn chat_unread(&self, user_id: &str, agents: &[String]) -> Result<Vec<ChatUnread>> {
        self.0.chat_unread(user_id, agents).await
    }

    async fn mark_chat_read(&self, user_id: &str, href: &str, at: Timestamp, agents: &[String]) -> Result<u64> {
        self.0.mark_chat_read(user_id, href, at, agents).await
    }
}
