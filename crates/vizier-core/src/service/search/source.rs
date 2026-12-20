//! What a kind of thing must answer to be searchable.

use async_trait::async_trait;
use chrono::{DateTime, Local};
use serde_json::Value;

use super::rank::{self, Words};
use super::{SearchAgent, SearchKind, SearchResult, SearchTarget};
use crate::auth::Principal;
use crate::schema::AgentConfig;
use crate::service::{ServiceError, Services};

/// Who is searching, and in which agents. Every agent here is one they can view.
pub(crate) struct SearchContext<'a> {
    pub s: &'a Services,
    pub who: &'a Principal,
    pub agents: Vec<(String, AgentConfig)>,
}

impl SearchContext<'_> {
    pub fn agent(&self, id: &str) -> Option<&AgentConfig> {
        self.agents.iter().find(|(agent, _)| agent == id).map(|(_, config)| config)
    }
}

/// The best matches of one kind, and how many there are in all.
#[derive(Default)]
pub(crate) struct SourcePage {
    pub total: usize,
    pub results: Vec<SearchResult>,
}

#[async_trait]
pub(crate) trait SearchSource: Send + Sync {
    fn kind(&self) -> SearchKind;

    /// The `want` best matches the caller may open, in order.
    async fn find(
        &self,
        ctx: &SearchContext<'_>,
        words: &Words,
        want: usize,
    ) -> Result<SourcePage, ServiceError>;
}

/// One searchable thing of an agent.
pub(crate) struct Document {
    pub agent_id: String,
    pub id: String,
    pub title: String,
    /// Text the excerpt is cut from.
    pub body: String,
    /// Text that is matched but never shown.
    pub extra: String,
    pub at: Option<DateTime<Local>>,
    pub target: SearchTarget,
    pub facts: Option<Value>,
}

/// A kind small enough to be listed and matched in memory. The permission check belongs to
/// `documents`: it returns nothing the caller may not open.
#[async_trait]
pub(crate) trait DocumentSource: Send + Sync {
    fn kind(&self) -> SearchKind;

    async fn documents(&self, ctx: &SearchContext<'_>) -> Result<Vec<Document>, ServiceError>;
}

#[async_trait]
impl<T: DocumentSource> SearchSource for T {
    fn kind(&self) -> SearchKind {
        DocumentSource::kind(self)
    }

    async fn find(
        &self,
        ctx: &SearchContext<'_>,
        words: &Words,
        want: usize,
    ) -> Result<SourcePage, ServiceError> {
        let kind = DocumentSource::kind(self);
        let mut found: Vec<_> = self
            .documents(ctx)
            .await?
            .into_iter()
            .filter_map(|doc| {
                let score = rank::score(words, &doc.title, &doc.body, &doc.extra)?;
                Some((score, doc))
            })
            .collect();
        let total = found.len();
        found.sort_by(|(a_score, a), (b_score, b)| {
            (b_score, b.at)
                .cmp(&(a_score, a.at))
                .then_with(|| (&a.title, &a.agent_id, &a.id).cmp(&(&b.title, &b.agent_id, &b.id)))
        });
        let results = found
            .into_iter()
            .take(want)
            .filter_map(|(_, doc)| {
                let name = ctx.agent(&doc.agent_id)?.name.clone();
                let (excerpt, matches) = match rank::excerpt(&doc.body, words) {
                    Some((excerpt, matches)) => (Some(excerpt), matches),
                    None => (None, rank::highlight(&doc.title, words)),
                };
                Some(SearchResult {
                    kind,
                    agent: SearchAgent { id: doc.agent_id, name },
                    id: doc.id,
                    title: doc.title,
                    excerpt,
                    matches,
                    at: doc.at,
                    target: doc.target,
                    facts: doc.facts,
                })
            })
            .collect();
        Ok(SourcePage { total, results })
    }
}
