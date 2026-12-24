//! The models this process runs itself, loaded once each and shared by everything that uses them.
//!
//! An agent and every live call it is in ask for a model by its file and get the same
//! [`LocalModel`]. The registry only remembers a model weakly: its users keep it, so it is freed
//! when the last of them goes (an agent removed, or moved to another model).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Weak};

use crate::{Result, VizierError};

type Slot<T> = tokio::sync::Mutex<Option<Arc<T>>>;

/// One model's place in the process, loaded on first use. Holding it keeps the model loaded.
pub(crate) struct LocalModel<T>(Arc<Slot<T>>);

impl<T: Send + Sync + 'static> LocalModel<T> {
    /// The model if it is loaded, without waiting for a load that is running.
    pub(crate) fn loaded(&self) -> Option<Arc<T>> {
        self.0.try_lock().ok()?.clone()
    }

    /// The model, loaded with `load` on a blocking thread unless it already is. Callers that
    /// arrive meanwhile wait for that one load. A failed load leaves nothing behind, so the next
    /// caller tries again.
    pub(crate) async fn get_or_load(
        &self,
        load: impl FnOnce() -> Result<T> + Send + 'static,
    ) -> Result<Arc<T>> {
        let mut slot = self.0.clone().lock_owned().await;
        if let Some(model) = slot.as_ref() {
            return Ok(model.clone());
        }
        // The blocking thread owns the lock: a caller that gives up cannot make the next one
        // start a second load beside this one.
        tokio::task::spawn_blocking(move || {
            let model = Arc::new(load()?);
            *slot = Some(model.clone());
            Ok(model)
        })
        .await
        .map_err(|e| VizierError(format!("local model load task: {e}")))?
    }
}

/// The models of one kind, by the file they are loaded from.
struct Registry<T>(Arc<parking_lot::Mutex<HashMap<PathBuf, Weak<Slot<T>>>>>);

impl<T> Clone for Registry<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Default for Registry<T> {
    fn default() -> Self {
        Self(Default::default())
    }
}

impl<T> Registry<T> {
    fn model(&self, file: PathBuf) -> LocalModel<T> {
        let mut models = self.0.lock();
        if let Some(slot) = models.get(&file).and_then(Weak::upgrade) {
            return LocalModel(slot);
        }
        models.retain(|_, slot| slot.strong_count() > 0);
        let slot = Arc::new(Slot::new(None));
        models.insert(file, Arc::downgrade(&slot));
        LocalModel(slot)
    }
}

/// Every local model of this engine. Cloned onto `VizierDependencies`. The files are inside the
/// workspace, so two workspaces never share a model.
#[derive(Clone, Default)]
pub struct LocalModels {
    embedding: Registry<fastembed::TextEmbedding>,
    #[cfg(feature = "provider-media")]
    whisper: Registry<whisper_rs::WhisperContext>,
    #[cfg(feature = "provider-media")]
    kokoro: Registry<Box<dyn any_tts::TtsModel>>,
}

impl LocalModels {
    pub(crate) fn embedding(&self, file: PathBuf) -> LocalModel<fastembed::TextEmbedding> {
        self.embedding.model(file)
    }

    #[cfg(feature = "provider-media")]
    pub(crate) fn whisper(&self, file: PathBuf) -> LocalModel<whisper_rs::WhisperContext> {
        self.whisper.model(file)
    }

    #[cfg(feature = "provider-media")]
    pub(crate) fn kokoro(&self, dir: PathBuf) -> LocalModel<Box<dyn any_tts::TtsModel>> {
        self.kokoro.model(dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    #[tokio::test]
    async fn callers_at_the_same_time_share_one_load() {
        let registry = Registry::<usize>::default();
        let loads = Arc::new(AtomicUsize::new(0));
        let callers = (0..8).map(|_| {
            let (model, loads) = (registry.model("a".into()), loads.clone());
            async move {
                let loaded = model
                    .get_or_load(move || {
                        std::thread::sleep(Duration::from_millis(30));
                        Ok(loads.fetch_add(1, Ordering::SeqCst))
                    })
                    .await
                    .unwrap();
                (model, loaded)
            }
        });
        let all = futures::future::join_all(callers).await;
        assert_eq!(loads.load(Ordering::SeqCst), 1);
        assert!(all.iter().all(|(_, m)| Arc::ptr_eq(m, &all[0].1)));
    }

    #[tokio::test]
    async fn different_files_are_different_models() {
        let registry = Registry::<usize>::default();
        let (a, b) = (registry.model("a".into()), registry.model("b".into()));
        assert_eq!(*a.get_or_load(|| Ok(1)).await.unwrap(), 1);
        assert_eq!(*b.get_or_load(|| Ok(2)).await.unwrap(), 2);
    }

    #[tokio::test]
    async fn a_model_lives_as_long_as_its_last_user() {
        let registry = Registry::<usize>::default();
        // A call loads the model; the agent it belongs to has not used it yet.
        let agent = registry.model("a".into());
        let call = registry.model("a".into());
        let freed = Arc::downgrade(&call.get_or_load(|| Ok(1)).await.unwrap());
        drop(call);
        assert_eq!(agent.loaded().as_deref(), Some(&1), "kept for the agent");

        drop(agent);
        assert!(freed.upgrade().is_none(), "freed with its last user");
        registry.model("b".into());
        assert_eq!(registry.0.lock().len(), 1, "and forgotten");
    }

    #[tokio::test]
    async fn a_failed_load_is_tried_again() {
        let registry = Registry::<usize>::default();
        let model = registry.model("a".into());
        assert!(model.get_or_load(|| Err(VizierError("no".into()))).await.is_err());
        assert!(model.get_or_load(|| panic!("a broken file")).await.is_err());
        assert_eq!(*model.get_or_load(|| Ok(1)).await.unwrap(), 1);
    }

    #[tokio::test]
    async fn a_caller_that_gives_up_does_not_cause_a_second_load() {
        let registry = Registry::<usize>::default();
        let model = registry.model("a".into());
        let slow = model.get_or_load(|| {
            std::thread::sleep(Duration::from_millis(100));
            Ok(1)
        });
        assert!(tokio::time::timeout(Duration::from_millis(20), slow).await.is_err());
        assert_eq!(*model.get_or_load(|| Ok(2)).await.unwrap(), 1, "the first load's model");
    }

    /// Memory and speed with the real models, for one process per run. `MODELS_WORKSPACE` is a
    /// workspace that already has them; `KIND` is `embedding`, `whisper` or `kokoro`; `SHARED=0`
    /// gives every agent its own copy. Whisper hears `clip.wav` in that workspace.
    #[cfg(feature = "provider-media")]
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "a measurement: needs downloaded models"]
    async fn measure_agents_on_one_model() {
        use crate::embedding::{VizierEmbeddingModel, fastembed::{FastembedModel, LocalEmbedder}};
        use crate::setup::SetupBoard;
        use crate::stt::{VizierSttModel, whisper::WhisperSttModel};
        use crate::tts::{VizierTtsModel, kokoro::KokoroTtsModel};
        use std::time::Instant;

        const AGENTS: usize = 3;
        const TEXT: &str = "The quick brown fox jumps over the lazy dog, and then it rests a while.";
        let env = |key: &str| std::env::var(key).unwrap_or_default();
        let (workspace, kind) = (env("MODELS_WORKSPACE"), env("KIND"));
        let own_copies = env("SHARED") == "0";
        // macOS compresses idle pages, which its resident size leaves out and `top` counts.
        let used_mb = || {
            let pid = std::process::id().to_string();
            let (command, args) = match cfg!(target_os = "macos") {
                true => ("top", vec!["-l", "1", "-stats", "mem", "-pid", &pid]),
                false => ("ps", vec!["-o", "rss=", "-p", &pid]),
            };
            let out = std::process::Command::new(command).args(args).output().unwrap().stdout;
            let out = String::from_utf8(out).unwrap();
            let last = out.split_whitespace().last().unwrap().trim_end_matches(['+', '-']);
            match last.strip_suffix('M') {
                Some(mb) => mb.parse::<u64>().unwrap(),
                None => last.trim_end_matches('K').parse::<u64>().unwrap() / 1024,
            }
        };
        let shared = LocalModels::default();
        let models = |_| if own_copies { LocalModels::default() } else { shared.clone() };
        let setup = SetupBoard::default();

        type Work = Arc<dyn Fn() -> futures::future::BoxFuture<'static, Vec<u8>> + Send + Sync>;
        let kokoro = |i: usize| {
            Arc::new(KokoroTtsModel::new(
                "Kokoro-82M".into(), &workspace, setup.clone(), &models(i), format!("a{i}"),
            ))
        };
        let clip = match kind.as_str() {
            "whisper" => std::fs::read(PathBuf::from(&workspace).join("clip.wav")).unwrap(),
            _ => vec![],
        };
        let before = used_mb();
        let mut agents: Vec<Work> = vec![];
        for i in 0..AGENTS {
            agents.push(match kind.as_str() {
                "embedding" => {
                    let model = FastembedModel::AllMiniLML6V2;
                    let m = LocalEmbedder::new(&model, &workspace, &setup, &models(i), "a").await;
                    let m = Arc::new(m.unwrap());
                    Arc::new(move || {
                        let m = m.clone();
                        Box::pin(async move { format!("{:?}", m.embed_text(TEXT).await.unwrap()).into() })
                    })
                }
                "whisper" => {
                    let m = Arc::new(WhisperSttModel::new(
                        "ggml-small".into(), &workspace, setup.clone(), &models(i), format!("a{i}"),
                    ));
                    let clip = clip.clone();
                    Arc::new(move || {
                        let (m, clip) = (m.clone(), clip.clone());
                        Box::pin(async move {
                            m.transcribe(&clip, "a.wav", Some("en")).await.unwrap().into_bytes()
                        })
                    })
                }
                "kokoro" => {
                    let m = kokoro(i);
                    Arc::new(move || {
                        let m = m.clone();
                        Box::pin(async move { m.generate_speech(TEXT, "af_heart", 1.0).await.unwrap() })
                    })
                }
                other => panic!("KIND={other}"),
            });
        }
        let mut first = vec![];
        for (i, agent) in agents.iter().enumerate() {
            let started = Instant::now();
            first = agent().await;
            println!("agent {i}: first use {:?}, +{} MB", started.elapsed(), used_mb().saturating_sub(before));
        }
        for round in 0..3 {
            let started = Instant::now();
            agents[0]().await;
            let alone = started.elapsed();
            let started = Instant::now();
            let timed = |i: usize| {
                let work = agents[i]();
                async move { (work.await, started.elapsed()) }
            };
            let (a, b) = tokio::join!(tokio::spawn(timed(0)), tokio::spawn(timed(1)));
            let ((a, a_took), (b, b_took)) = (a.unwrap(), b.unwrap());
            println!("round {round}: alone {alone:?}; two at once {a_took:?} and {b_took:?}");
            // Kokoro adds noise of its own, so only its length is the same each time.
            assert!(a.len() == first.len() && b.len() == first.len());
            assert!(kind == "kokoro" || a == b, "side by side gives the same answer");
        }
        println!("+{} MB at the end", used_mb().saturating_sub(before));
    }
}
