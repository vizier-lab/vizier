//! One search over everything a person can open: their agents' chats and messages, memory,
//! artifacts, skills, functions, schedules, triggers and connections. Each kind is a source,
//! and each source returns only what its caller could open by hand.

mod rank;
mod source;
mod sources;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use base64::Engine;
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{ServiceError, Services};
use crate::access::{Caller, can_view_agent};
use crate::auth::Principal;
use crate::schema::AgentConfig;
use crate::storage::{agent::AgentStorage, history::HistoryStorage};
use rank::Words;
use source::{SearchContext, SearchSource};

/// Results per kind when every kind is shown together.
const GROUPED_LIMIT: usize = 3;
/// Results per page of one kind.
const PAGE_LIMIT: usize = 25;
const MAX_LIMIT: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
pub enum SearchKind {
    Chats,
    Messages,
    Memory,
    Artifacts,
    Skills,
    Functions,
    Schedules,
    Triggers,
    Connections,
}

/// What to look for, and where.
#[derive(Debug, Clone, Default)]
pub struct SearchQuery {
    pub q: String,
    /// One agent; `None` is every agent the caller can view.
    pub agent: Option<String>,
    /// Empty shows every kind together; otherwise these kinds, in pages.
    pub kinds: Vec<SearchKind>,
    pub cursor: Option<String>,
    pub limit: Option<usize>,
}

/// The agent a result belongs to.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SearchAgent {
    pub id: String,
    pub name: String,
}

/// Where a result opens.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SearchTarget {
    /// `chat`, `memory`, `artifacts`, `skills`, `functions`, `schedules`, `triggers` or
    /// `connections`.
    pub route: String,
    pub params: BTreeMap<String, String>,
}

impl SearchTarget {
    pub(crate) fn new<const N: usize>(route: &str, params: [(&str, &str); N]) -> Self {
        Self {
            route: route.into(),
            params: params
                .into_iter()
                .filter(|(_, value)| !value.is_empty())
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SearchResult {
    pub kind: SearchKind,
    /// Stable within its kind.
    pub id: String,
    pub title: String,
    pub agent: SearchAgent,
    /// About a line of its text around the first match, with `…` where it is cut.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
    /// Character ranges to show bold: in `excerpt` when there is one, otherwise in `title`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub matches: Vec<[usize; 2]>,
    /// When it was last written or changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<DateTime<Local>>,
    pub target: SearchTarget,
    /// What only this kind has: a message's author, an artifact's size, a schedule's next run,
    /// whether a trigger waits for a person, a connection's family.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "utoipa", schema(value_type = Option<Object>))]
    pub facts: Option<Value>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SearchGroup {
    pub kind: SearchKind,
    /// Every match the caller may open, not only the ones returned.
    pub total: usize,
    pub results: Vec<SearchResult>,
    /// Pass as `cursor`, with this one kind, for the next page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SearchResponse {
    pub groups: Vec<SearchGroup>,
    /// Older messages are still being made searchable.
    pub indexing: bool,
}

#[derive(Serialize, Deserialize)]
struct Cursor {
    kind: SearchKind,
    offset: usize,
}

fn encode_cursor(cursor: &Cursor) -> Option<String> {
    let json = serde_json::to_vec(cursor).ok()?;
    Some(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json))
}

fn decode_cursor(cursor: &str) -> Option<Cursor> {
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(cursor).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Every kind, in the order the groups are shown.
fn sources() -> Vec<Box<dyn SearchSource>> {
    vec![
        Box::new(sources::Chats),
        Box::new(sources::Messages),
        Box::new(sources::Memory),
        Box::new(sources::Artifacts),
        Box::new(sources::Skills),
        Box::new(sources::Functions),
        Box::new(sources::Schedules),
        Box::new(sources::Triggers),
        Box::new(sources::Connections),
    ]
}

fn internal(e: anyhow::Error) -> ServiceError {
    ServiceError::Internal(e.to_string())
}

/// The agents to search: the one asked for, or every agent the caller can view.
async fn scope(
    s: &Services,
    who: &Principal,
    agent: Option<&str>,
) -> Result<Vec<(String, AgentConfig)>, ServiceError> {
    let storage = &s.deps().storage;
    match agent {
        // An agent that doesn't exist answers like one the caller can't view.
        Some(id) => match storage.get_agent(id).await.map_err(internal)? {
            Some(config) if can_view_agent(who, &config) => Ok(vec![(id.to_string(), config)]),
            _ => Err(ServiceError::Forbidden("Access denied".into())),
        },
        None => Ok(storage
            .agents_visible_to(&who.user_id, Caller::from(who).sees_all())
            .await
            .map_err(internal)?
            .into_iter()
            .filter(|(_, config)| can_view_agent(who, config))
            .collect()),
    }
}

pub async fn search(
    s: &Services,
    who: &Principal,
    query: SearchQuery,
) -> Result<SearchResponse, ServiceError> {
    let paged = !query.kinds.is_empty();
    let limit = match query.limit {
        Some(limit) if (1..=MAX_LIMIT).contains(&limit) => limit,
        Some(_) => {
            return Err(ServiceError::invalid(format!("limit must be between 1 and {MAX_LIMIT}")));
        }
        None if paged => PAGE_LIMIT,
        None => GROUPED_LIMIT,
    };
    let offset = match query.cursor.as_deref() {
        None => 0,
        Some(raw) => match decode_cursor(raw) {
            Some(cursor) if query.kinds == [cursor.kind] => cursor.offset,
            _ => return Err(ServiceError::invalid("malformed cursor")),
        },
    };
    let ctx = SearchContext { s, who, agents: scope(s, who, query.agent.as_deref()).await? };
    let indexing = s.deps().storage.history_text_pending().await.map_err(internal)?;
    let words = Words::parse(&query.q);
    if !words.is_searchable() {
        return Ok(SearchResponse { groups: Vec::new(), indexing });
    }

    let mut groups = Vec::new();
    for source in sources() {
        let kind = source.kind();
        if paged && !query.kinds.contains(&kind) {
            continue;
        }
        let page = source.find(&ctx, &words, offset.saturating_add(limit)).await?;
        if page.total == 0 {
            continue;
        }
        let results: Vec<SearchResult> = page.results.into_iter().skip(offset).take(limit).collect();
        let end = offset + results.len();
        let next = (paged && !results.is_empty() && end < page.total)
            .then(|| encode_cursor(&Cursor { kind, offset: end }))
            .flatten();
        groups.push(SearchGroup { kind, total: page.total, results, next });
    }
    Ok(SearchResponse { groups, indexing })
}
