//! What chats and messages share: which conversations the caller may open, and their names.

use std::collections::HashMap;

use chrono::{DateTime, Local};

use super::super::internal;
use super::super::source::SearchContext;
use crate::service::{ServiceError, conversations};
use crate::service::conversations::ConversationKind;
use crate::storage::session::SessionStorage;
use crate::usage::{NameBook, slug_place};

/// A conversation the caller may open.
pub(super) struct Conversation {
    pub title: String,
    pub last_activity: DateTime<Local>,
}

/// `(agent, channel slug, topic)`, the topic empty for a channel without topics.
pub(super) type Key = (String, String, String);

/// Every conversation of the searched agents that the caller's conversation list would show,
/// but for consultations: those are one agent asking another, not the person's own chats.
pub(super) async fn visible(
    ctx: &SearchContext<'_>,
) -> Result<HashMap<Key, Conversation>, ServiceError> {
    let storage = &ctx.s.deps().storage;
    let ids: Vec<String> = ctx.agents.iter().map(|(id, _)| id.clone()).collect();
    let rows = storage.chat_titles(&ids).await.map_err(internal)?;
    let rows: Vec<_> = rows
        .into_iter()
        .filter_map(|row| {
            let config = ctx.agent(&row.agent_id)?;
            let kind = conversations::kind_of(&row.channel, &ctx.who.username)?;
            (kind != ConversationKind::Consultation
                && conversations::may_list(ctx.s, ctx.who, config, kind))
            .then_some((kind, row))
        })
        .collect();

    // Untitled platform conversations are named as the conversation list names them.
    let mut places: HashMap<String, Vec<String>> = HashMap::new();
    for (_, row) in rows.iter().filter(|(_, row)| row.title.is_none()) {
        if let Some(place) = slug_place(&row.channel) {
            places.entry(row.agent_id.clone()).or_default().push(place);
        }
    }
    let mut names = HashMap::new();
    for (agent_id, places) in places {
        let book = NameBook::resolve(
            storage,
            &ctx.s.deps().integration_kinds,
            &agent_id,
            places.iter().map(String::as_str),
        )
        .await;
        names.insert(agent_id, book);
    }

    Ok(rows
        .into_iter()
        .map(|(kind, row)| {
            let title = row.title.clone().filter(|t| !t.is_empty()).unwrap_or_else(|| {
                conversations::untitled(kind, &row.channel, names.get(&row.agent_id))
            });
            (
                (row.agent_id, row.channel, row.topic),
                Conversation { title, last_activity: row.last_activity },
            )
        })
        .collect())
}
