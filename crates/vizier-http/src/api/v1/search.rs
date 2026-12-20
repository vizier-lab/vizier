//! `GET /api/v1/search`: one search over everything the caller can open. The rules live in
//! `vizier_core::service::search`; this only parses the query and shapes the answer.

use axum::{
    Extension, Router,
    extract::{Query, State},
    routing::get,
};
use reqwest::StatusCode;

use crate::{
    auth::Principal,
    models::{
        self,
        response::{APIResponse, api_response},
    },
    state::HTTPState,
};
use vizier_core::service::{ServiceError, search as service};
pub use vizier_core::service::search::{
    SearchAgent, SearchGroup, SearchKind, SearchResponse, SearchResult, SearchTarget,
};

pub fn search() -> Router<HTTPState> {
    Router::new().route("/", get(run))
}

/// Pairs rather than a struct, because `kind` repeats.
type Pairs = Vec<(String, String)>;

fn parse(pairs: Pairs) -> Result<service::SearchQuery, ServiceError> {
    let mut query = service::SearchQuery::default();
    let mut q = None;
    for (key, value) in pairs {
        match key.as_str() {
            "q" => q = Some(value),
            "agent" => query.agent = Some(value),
            "kind" => {
                let kind = serde_json::from_value(serde_json::Value::String(value.clone()))
                    .map_err(|_| ServiceError::invalid(format!("unknown kind '{value}'")))?;
                query.kinds.push(kind);
            }
            "cursor" => query.cursor = Some(value),
            "limit" => {
                query.limit = Some(
                    value.parse().map_err(|_| ServiceError::invalid("limit must be a number"))?,
                )
            }
            _ => {}
        }
    }
    query.q = q.ok_or_else(|| ServiceError::invalid("q is required"))?;
    Ok(query)
}

#[utoipa::path(
    get,
    tag = "search",
    operation_id = "search",
    path = "/search",
    params(
        ("q" = String, Query, description = "The words to look for"),
        ("agent" = Option<String>, Query, description = "Search this agent only; otherwise every agent the caller can view"),
        ("kind" = Option<Vec<SearchKind>>, Query, description = "Only these kinds, in pages; repeat for several"),
        ("cursor" = Option<String>, Query, description = "`next` from a previous page of the same words, agent and one kind"),
        ("limit" = Option<usize>, Query, description = "Results per kind: 3 when every kind is shown together, 25 in pages, 50 at most"),
    ),
    responses(
        (status = 200, description = "Matches grouped by kind, only what the caller can open", body = APIResponse<SearchResponse>),
        (status = 400, description = "No `q`, an unknown `kind`, a malformed `cursor` or a `limit` out of range"),
        (status = 403, description = "The caller can't view `agent`")
    )
)]
pub async fn run(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Query(pairs): Query<Pairs>,
) -> models::response::Response<SearchResponse> {
    let services = super::auth::services(&state);
    let found = match parse(pairs) {
        Ok(query) => service::search(&services, &user, query).await,
        Err(e) => Err(e),
    };
    match found {
        Ok(found) => api_response(StatusCode::OK, found),
        Err(e) => super::auth::err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(query: &[(&str, &str)]) -> Pairs {
        query.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn a_query_is_read_from_pairs() {
        let query = parse(pairs(&[
            ("q", "invoice"),
            ("agent", "pele"),
            ("kind", "chats"),
            ("kind", "messages"),
            ("limit", "10"),
        ]))
        .unwrap();
        assert_eq!(query.q, "invoice");
        assert_eq!(query.agent.as_deref(), Some("pele"));
        assert_eq!(query.kinds, [SearchKind::Chats, SearchKind::Messages]);
        assert_eq!(query.limit, Some(10));
    }

    #[test]
    fn what_cannot_be_read_is_refused() {
        for bad in [
            pairs(&[("agent", "pele")]),
            pairs(&[("q", "a"), ("kind", "files")]),
            pairs(&[("q", "a"), ("limit", "many")]),
        ] {
            assert!(matches!(parse(bad), Err(ServiceError::Invalid { .. })));
        }
    }
}
