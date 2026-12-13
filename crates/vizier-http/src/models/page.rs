//! The HTTP answer of a list endpoint. Paging, search, filters and sorts are decided in
//! `vizier_core::service::page`; this only puts the result in the envelope.

pub use vizier_core::service::page::{
    Listed, Listing, ListQuery, MAX_LIMIT, Page, SortKey, SortOrder, list, paginate,
};

/// Answers a list endpoint: the plain array when the request has no `limit`, a [`Page`] when
/// it does. A bad filter is a `400` whose message is its code.
pub fn respond<T, L>(
    items: Vec<T>,
    listing: &L,
    query: &ListQuery,
) -> crate::models::response::Response<serde_json::Value>
where
    T: serde::Serialize + Clone,
    L: Listing<T>,
{
    use crate::models::response::{api_response, err_response};
    use reqwest::StatusCode;

    match list(items, listing, query) {
        Ok(Listed::All(items)) => api_response(StatusCode::OK, serde_json::to_value(items).unwrap_or_default()),
        Ok(Listed::Page(page)) => api_response(StatusCode::OK, serde_json::to_value(page).unwrap_or_default()),
        Err(e) => err_response(StatusCode::BAD_REQUEST, e.message().to_string()),
    }
}
