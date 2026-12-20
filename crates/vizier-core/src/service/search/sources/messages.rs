use async_trait::async_trait;

use super::super::rank::{self, Words};
use super::super::source::{SearchContext, SearchSource, SourcePage};
use super::super::{SearchAgent, SearchKind, SearchResult, SearchTarget, internal};
use super::conversations;
use crate::service::ServiceError;
use crate::storage::history::HistoryStorage;

/// How many of the newest matches are ranked. Older ones follow them, newest first, so a
/// page never repeats or skips one.
const RANKED: usize = 500;

/// What a person or an agent said, in any conversation the caller may open.
pub(crate) struct Messages;

#[async_trait]
impl SearchSource for Messages {
    fn kind(&self) -> SearchKind {
        SearchKind::Messages
    }

    async fn find(
        &self,
        ctx: &SearchContext<'_>,
        words: &Words,
        want: usize,
    ) -> Result<SourcePage, ServiceError> {
        let storage = &ctx.s.deps().storage;
        let ids: Vec<String> = ctx.agents.iter().map(|(id, _)| id.clone()).collect();
        let mut sessions = storage.count_text_matches(&ids, &words.0).await.map_err(internal)?;
        if sessions.is_empty() {
            return Ok(SourcePage::default());
        }
        let visible = conversations::visible(ctx).await?;
        let key = |agent: &str, channel: &str, topic: &Option<String>| {
            (agent.to_string(), channel.to_string(), topic.clone().unwrap_or_default())
        };
        // Counts come from visible conversations only, so they give nothing else away.
        sessions.retain(|m| visible.contains_key(&key(&m.agent_id, &m.channel, &m.topic)));
        let total = sessions.iter().map(|m| m.count as usize).sum();

        let mut matches = storage
            .text_matches(&sessions, &words.0, want.max(RANKED))
            .await
            .map_err(internal)?;
        let ranked = matches.len().min(RANKED);
        matches[..ranked]
            .sort_by_cached_key(|m| std::cmp::Reverse(rank::score(words, "", &m.text, "")));
        matches.truncate(want);

        let results = matches
            .into_iter()
            .filter_map(|m| {
                let config = ctx.agent(&m.agent_id)?;
                let conversation = visible.get(&key(&m.agent_id, &m.channel, &m.topic))?;
                // The database may fold accents that the ranking does not.
                let (excerpt, ranges) = rank::excerpt(&m.text, words)
                    .unwrap_or_else(|| (m.text.chars().take(140).collect(), Vec::new()));
                let topic = m.topic.clone().unwrap_or_default();
                Some(SearchResult {
                    kind: SearchKind::Messages,
                    target: SearchTarget::new(
                        "chat",
                        [
                            ("agent", m.agent_id.as_str()),
                            ("channel", &m.channel),
                            ("topic", &topic),
                            ("at", &m.uid),
                        ],
                    ),
                    agent: SearchAgent { id: m.agent_id.clone(), name: config.name.clone() },
                    id: m.uid,
                    title: conversation.title.clone(),
                    excerpt: Some(excerpt),
                    matches: ranges,
                    at: Some(m.at),
                    facts: Some(serde_json::json!({ "author": m.author.as_str() })),
                })
            })
            .collect();
        Ok(SourcePage { total, results })
    }
}
