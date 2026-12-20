//! `vizier.v1.Search`: one search over everything the caller can open.

use serde::Deserialize;
use tonic::{Request, Response, Status};
use vizier_core::service::search::{self as service, SearchKind, SearchQuery};

use super::{Api, input, serve};
use crate::proto::{self, search_server::Search};

pub struct SearchRpcs(pub Api);

/// The request as REST's query string names it.
#[derive(Deserialize)]
struct Asked {
    q: String,
    agent: Option<String>,
    #[serde(default)]
    kind: Vec<SearchKind>,
    cursor: Option<String>,
    limit: Option<usize>,
}

#[tonic::async_trait]
impl Search for SearchRpcs {
    async fn search(
        &self,
        request: Request<proto::SearchRequest>,
    ) -> Result<Response<proto::SearchRpcResponse>, Status> {
        let (who, message) = self.0.caller(request, "search").await?;
        let asked: Asked = input(&message, &[])?;
        let query = SearchQuery {
            q: asked.q,
            agent: asked.agent,
            kinds: asked.kind,
            cursor: asked.cursor,
            limit: asked.limit,
        };
        serve(async { service::search(&self.0.svc, &who, query).await }).await
    }
}
