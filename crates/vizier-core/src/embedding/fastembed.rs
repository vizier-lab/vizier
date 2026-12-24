//! Local embeddings with fastembed (no network after the model download).

use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use fastembed::EmbeddingModel as FastembedModel;
use fastembed::{InitOptions, ModelInfo, TextEmbedding};

use crate::{
    VizierError,
    embedding::VizierEmbeddingModel,
    local_models::{LocalModel, LocalModels},
    setup::{DownloadKind, SetupBoard},
    utils::build_path,
};

pub struct LocalEmbedder {
    embedder: Arc<TextEmbedding>,
    /// Keeps the loaded model where the next agent finds it.
    _shared: LocalModel<TextEmbedding>,
}

impl LocalEmbedder {
    /// The model is cached under `{workspace}/.runtime/embeddings/<model code>`: the Hugging
    /// Face code (e.g. `Qdrant/all-MiniLM-L6-v2-onnx`) is what fastembed < 5 rendered as
    /// `Display`, so existing caches keep loading.
    ///
    /// Progress goes to the WebUI through the setup board. fastembed exposes no byte callback,
    /// so the files are fetched first with hf-hub's own progress, into the cache fastembed reads.
    ///
    /// Agents on the same model share one loaded copy.
    pub async fn new(
        model: &FastembedModel,
        workspace: &str,
        setup: &SetupBoard,
        models: &LocalModels,
        agent_id: &str,
    ) -> crate::Result<Self> {
        let info = TextEmbedding::get_model_info(model)
            .map_err(|e| VizierError(format!("unknown local embedding model: {e}")))?;
        let cache = build_path(workspace, &[".runtime", "embeddings", &info.model_code]);
        let shared = models.embedding(model_key(&cache, info));
        if let Some(embedder) = shared.loaded() {
            return Ok(Self { embedder, _shared: shared });
        }

        let downloading = setup.lock_model(&cache, agent_id, DownloadKind::Embedding).await;
        let (model, setup, agent_id) = (model.clone(), setup.clone(), agent_id.to_string());
        let embedder = shared
            .get_or_load(move || {
                let _downloading = downloading;
                load(model, cache, &setup, &agent_id).map_err(|e| VizierError(format!("{e:#}")))
            })
            .await?;
        Ok(Self { embedder, _shared: shared })
    }
}

/// What tells one loaded model from another. A model and its quantized variant can share a
/// repository, and so a cache folder: only the model file differs.
fn model_key(cache: &Path, info: &ModelInfo<FastembedModel>) -> PathBuf {
    cache.join(&info.model_file)
}

/// Download the model if it is not cached, and load it. It blocks for as long as that takes.
fn load(
    model: FastembedModel,
    cache: PathBuf,
    setup: &SetupBoard,
    agent_id: &str,
) -> anyhow::Result<TextEmbedding> {
    let info = TextEmbedding::get_model_info(&model)?;
    let files = || {
        std::iter::once(info.model_file.as_str())
            .chain(info.additional_files.iter().map(String::as_str))
            .chain(TOKENIZER_FILES)
    };
    // Asked per file: after a failed download, or with only the model's other variant here, the
    // folder exists but there is still a download to report.
    let cached = is_cached(&info.model_code, &cache, files());
    let opts = InitOptions::new(model.clone())
        .with_show_download_progress(false)
        .with_cache_dir(cache.clone());

    if !cached {
        setup.download_started(
            agent_id,
            DownloadKind::Embedding,
            format!("Downloading embedding model {}", info.model_code),
        );
        if let Err(e) = prefetch(&info.model_code, &cache, files(), setup, agent_id) {
            let error = anyhow::anyhow!("cannot download the local embedding model: {e:#}");
            setup.download_failed(agent_id, DownloadKind::Embedding, format!("{error:#}"));
            return Err(error);
        }
    }
    match TextEmbedding::try_new(opts) {
        Ok(embedder) => {
            if !cached {
                setup.download_finished(agent_id, DownloadKind::Embedding);
            }
            Ok(embedder)
        }
        Err(e) => {
            let error = anyhow::anyhow!("cannot load the local embedding model: {e}");
            if !cached {
                setup.download_failed(agent_id, DownloadKind::Embedding, format!("{error:#}"));
            }
            Err(error)
        }
    }
}

/// What fastembed's `load_tokenizer_hf_hub` reads besides the model files.
const TOKENIZER_FILES: [&str; 4] = [
    "tokenizer.json",
    "config.json",
    "special_tokens_map.json",
    "tokenizer_config.json",
];

/// Where hf-hub keeps the files: the same place fastembed's `pull_from_hf` picks.
fn hf_cache(cache: &Path) -> PathBuf {
    std::env::var("HF_HOME").map_or_else(|_| cache.to_path_buf(), PathBuf::from)
}

fn is_cached<'a>(model_code: &str, cache: &Path, mut files: impl Iterator<Item = &'a str>) -> bool {
    let repo = hf_hub::Cache::new(hf_cache(cache)).model(model_code.to_string());
    files.all(|file| repo.get(file).is_some())
}

/// Fetch `files` of `model_code` into the hf-hub cache fastembed's `try_new` reads, reporting
/// bytes to the setup board. A file already cached is skipped, so `try_new` loads it without a
/// request. The model file goes first: it is nearly all the bytes, so the total it announces
/// barely moves when the small files join it.
fn prefetch<'a>(
    model_code: &str,
    cache: &Path,
    files: impl Iterator<Item = &'a str>,
    setup: &SetupBoard,
    agent_id: &str,
) -> anyhow::Result<()> {
    use hf_hub::api::sync::ApiBuilder;

    // The same place and host fastembed's `pull_from_hf` picks, so `try_new` finds the files.
    let cache = hf_cache(cache);
    let endpoint =
        std::env::var("HF_ENDPOINT").unwrap_or_else(|_| "https://huggingface.co".to_string());
    let api = ApiBuilder::new()
        .with_cache_dir(cache.clone())
        .with_endpoint(endpoint)
        .with_progress(false)
        .build()?;
    let repo = api.model(model_code.to_string());
    let cached = hf_hub::Cache::new(cache).model(model_code.to_string());

    let mut totals = Totals::default();
    for file in files {
        if cached.get(file).is_some() {
            continue;
        }
        repo.download_with_progress(
            file,
            FileProgress {
                totals: &mut totals,
                setup,
                agent_id,
            },
        )?;
    }
    Ok(())
}

/// Bytes across every file of one model download.
#[derive(Default)]
struct Totals {
    /// Sizes of the files already fetched.
    done: u64,
    /// The file being fetched now.
    size: u64,
    current: u64,
    reported: u64,
}

struct FileProgress<'a> {
    totals: &'a mut Totals,
    setup: &'a SetupBoard,
    agent_id: &'a str,
}

impl FileProgress<'_> {
    fn report(&mut self, force: bool) {
        /// How many bytes move between two reports; the board throttles further.
        const STEP: u64 = 1024 * 1024;
        let t = &mut *self.totals;
        let completed = t.done + t.current;
        if !force && completed.saturating_sub(t.reported) < STEP {
            return;
        }
        t.reported = completed;
        self.setup.download_progress(
            self.agent_id,
            DownloadKind::Embedding,
            completed,
            t.done + t.size,
            "downloading",
        );
    }
}

impl hf_hub::api::Progress for FileProgress<'_> {
    // Called again with the resume offset after a retry, so it restarts the file's count.
    fn init(&mut self, size: usize, _filename: &str) {
        self.totals.size = size as u64;
        self.totals.current = 0;
        self.report(true);
    }

    fn update(&mut self, size: usize) {
        self.totals.current = (self.totals.current + size as u64).min(self.totals.size);
        self.report(false);
    }

    fn finish(&mut self) {
        let t = &mut *self.totals;
        t.done += t.size;
        t.size = 0;
        t.current = 0;
        self.report(true);
    }
}

#[async_trait::async_trait]
impl VizierEmbeddingModel for LocalEmbedder {
    async fn embed_text(&self, text: &str) -> anyhow::Result<Vec<f64>> {
        let mut all = self.embed_texts(vec![text.to_string()]).await?;
        all.pop()
            .ok_or_else(|| anyhow::anyhow!("local embeddings: no vector returned"))
    }

    async fn embed_texts(&self, documents: Vec<String>) -> anyhow::Result<Vec<Vec<f64>>> {
        let vectors = self
            .embedder
            .embed(documents, None)
            .map_err(|e| anyhow::anyhow!("local embeddings: {e}"))?;
        Ok(vectors
            .into_iter()
            .map(|v| v.into_iter().map(|f| f as f64).collect())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quantized_variant_in_the_same_repository_is_another_model() {
        let info = |m: FastembedModel| TextEmbedding::get_model_info(&m).unwrap().clone();
        let (full, quantized) =
            (info(FastembedModel::NomicEmbedTextV15), info(FastembedModel::NomicEmbedTextV15Q));
        assert_eq!(full.model_code, quantized.model_code);
        let cache = Path::new("cache");
        assert_ne!(model_key(cache, &full), model_key(cache, &quantized));
    }

    #[test]
    fn a_folder_with_files_missing_is_still_a_download() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("models--org--model");
        std::fs::create_dir_all(repo.join("refs")).unwrap();
        std::fs::write(repo.join("refs/main"), "abc").unwrap();
        std::fs::create_dir_all(repo.join("snapshots/abc")).unwrap();
        std::fs::write(repo.join("snapshots/abc/config.json"), "{}").unwrap();

        let cached = |files: &[&'static str]| is_cached("org/model", dir.path(), files.iter().copied());
        assert!(cached(&["config.json"]));
        assert!(!cached(&["config.json", "model.onnx"]));
    }
}
