use std::sync::Arc;

use anyhow::Result;

pub mod noop;
pub mod postgres;
pub mod sqlite;

use crate::schema::DocumentIndex;
use crate::storage::sql::{Backend, SqlStore};

/// A passage indexer opened on the workspace's database, with what the supervisor records about
/// it.
pub struct OpenedIndexer {
    pub indexer: VizierIndexer,
    pub dimension: usize,
    /// The vectors live in the original single `document_index` table (SQLite installs that
    /// predate per-width tables).
    pub keeps_legacy_table: bool,
}

/// Open the vector index for `embedder` on `store`'s backend: sqlite-vec on SQLite, pgvector on
/// PostgreSQL.
pub async fn open(
    store: SqlStore,
    embedder: Arc<crate::embedding::VizierEmbedder>,
) -> Result<OpenedIndexer> {
    Ok(match store.backend() {
        Backend::Sqlite => {
            let idx = sqlite::SqliteIndexer::new(store, embedder).await?;
            OpenedIndexer {
                dimension: idx.dimension(),
                keeps_legacy_table: idx.keeps_legacy_table(),
                indexer: VizierIndexer::build(idx),
            }
        }
        Backend::Postgres => {
            let idx = postgres::PgIndexer::new(store, embedder).await?;
            OpenedIndexer {
                dimension: idx.dimension(),
                keeps_legacy_table: false,
                indexer: VizierIndexer::build(idx),
            }
        }
    })
}

#[async_trait::async_trait]
pub trait DocumentIndexer {
    async fn add_document_index(
        &self,
        context: String,
        path: String,
        content: String,
    ) -> Result<DocumentIndex>;

    /// Index several documents in one call, embedding their contents in a single batch.
    ///
    /// Chunking turned one embedding per memory save into one per passage, and for a remote
    /// embedding provider the single-text path means N sequential HTTP round-trips on the default
    /// write path. `VizierEmbeddingModel::embed_texts` already exists on
    /// every provider; this is what makes it reachable from the indexer.
    async fn add_document_indexes(
        &self,
        context: String,
        entries: Vec<(String, String)>,
    ) -> Result<Vec<DocumentIndex>>;
    async fn search_document_index(
        &self,
        context: String,
        query: String,
        limit: usize,
        threshold: f64,
    ) -> Result<Vec<DocumentIndex>>;
    async fn delete_index(&self, context: String, path: String) -> Result<()>;

    /// The vector width this indexer writes, when it has a fixed one (a `vec0` table does, the
    /// no-op indexer does not).
    fn dimension(&self) -> Option<usize> {
        None
    }

    /// The embedder behind this indexer, when it has one (the no-op indexer does not).
    fn embedder(&self) -> Option<Arc<crate::embedding::VizierEmbedder>> {
        None
    }
}

impl VizierIndexer {
    pub fn build<Indexer: DocumentIndexer + Sync + Send + 'static>(indexer: Indexer) -> Self {
        Self(Arc::new(Box::new(indexer)))
    }
}

pub struct VizierIndexer(Arc<Box<dyn DocumentIndexer + Sync + Send + 'static>>);

impl Clone for VizierIndexer {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl VizierIndexer {
    pub async fn add_document_index(
        &self,
        context: String,
        path: String,
        content: String,
    ) -> Result<DocumentIndex> {
        self.0.add_document_index(context, path, content).await
    }

    pub async fn add_document_indexes(
        &self,
        context: String,
        entries: Vec<(String, String)>,
    ) -> Result<Vec<DocumentIndex>> {
        self.0.add_document_indexes(context, entries).await
    }

    pub async fn search_document_index(
        &self,
        context: String,
        query: String,
        limit: usize,
        threshold: f64,
    ) -> Result<Vec<DocumentIndex>> {
        self.0
            .search_document_index(context, query, limit, threshold)
            .await
    }

    pub async fn delete_index(&self, context: String, path: String) -> Result<()> {
        self.0.delete_index(context, path).await
    }

    /// The vector width in use, when the indexer has a fixed one.
    pub fn dimension(&self) -> Option<usize> {
        self.0.dimension()
    }

    /// The embedder behind this indexer, when it has one.
    pub fn embedder(&self) -> Option<Arc<crate::embedding::VizierEmbedder>> {
        self.0.embedder()
    }
}
