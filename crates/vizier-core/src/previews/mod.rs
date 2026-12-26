//! Small copies of images, made the first time someone asks and kept in the blob store.
//!
//! Keys: `previews/uploads/<file_id>/<size>` and
//! `previews/artifacts/<agent>/<artifact>/content.v<n>/<size>`. A source never changes under its
//! key, so a preview is never stale; it goes with its source. Losing one costs only the work of
//! making it again.

mod reduce;
#[cfg(test)]
pub(crate) mod tests;

use std::collections::HashMap;
use std::sync::{Arc, Weak};

use anyhow::Result;
use bytes::Bytes;
use parking_lot::Mutex;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::schema::ModelImage;
use crate::storage::blob::{BlobKey, BlobMeta, BlobStore};
use reduce::{Header, Reduced};

/// Memory all previews being made may take together, on one node.
const BUDGET_BYTES: u64 = 512 * 1024 * 1024;
/// The budget is counted in pieces of this many bytes.
const UNIT: u64 = 1024 * 1024;
/// A heavier file gets no preview: it is held in memory whole while one is made.
const MAX_SOURCE_BYTES: u64 = 128 * 1024 * 1024;
/// Enough of a file to tell its type.
const HEAD: u64 = 64;
/// Outcomes that leave nothing in the store are remembered up to this many.
const REMEMBERED: usize = 10_000;
/// Where the copy for models is kept when the `screen` one is not small enough.
const MODEL: &str = "model";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PreviewSize {
    /// Cards, lists and message strips.
    Card,
    /// The preview window, pictures in a chat, and models.
    Screen,
}

impl PreviewSize {
    /// Longest side in pixels.
    pub const fn edge(self) -> u32 {
        match self {
            Self::Card => 480,
            Self::Screen => 2560,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Card => "card",
            Self::Screen => "screen",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [Self::Card, Self::Screen].into_iter().find(|size| size.as_str() == name)
    }
}

/// The stored image a preview is of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewSource {
    Upload { file_id: String },
    Artifact { agent_id: String, artifact_id: String, file: String },
}

impl PreviewSource {
    /// The folder holding every preview of it.
    fn folder(&self) -> Result<BlobKey> {
        let root = BlobKey::new("previews")?;
        match self {
            Self::Upload { file_id } => root.join("uploads")?.join(file_id),
            Self::Artifact { agent_id, artifact_id, file } => {
                artifact_folder(agent_id)?.join(artifact_id)?.join(file)
            }
        }
    }
}

fn artifact_folder(agent_id: &str) -> Result<BlobKey> {
    BlobKey::new("previews/artifacts")?.join(agent_id)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Preview {
    Made { bytes: Bytes, mime: &'static str },
    /// The original already serves: it fits, or it is animated and `screen` was asked for.
    Original,
    /// Not an image a preview can be made of.
    None,
}

#[derive(Clone)]
pub struct Previews {
    blobs: Arc<dyn BlobStore>,
    inner: Arc<Inner>,
}

struct Inner {
    budget: Arc<Semaphore>,
    units: u32,
    /// How many files are held in memory at once, budgeted or waiting for the budget.
    readers: Arc<Semaphore>,
    /// One lock per preview being made, so its other callers wait for the result.
    jobs: Mutex<HashMap<String, Weak<tokio::sync::Mutex<()>>>>,
    without: Mutex<HashMap<String, Preview>>,
    #[cfg(test)]
    meter: tests::Meter,
}

impl Previews {
    pub fn new(blobs: Arc<dyn BlobStore>) -> Self {
        Self::with_budget(blobs, BUDGET_BYTES)
    }

    fn with_budget(blobs: Arc<dyn BlobStore>, bytes: u64) -> Self {
        let units = (bytes / UNIT).max(1) as u32;
        let readers = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 4);
        Self {
            blobs,
            inner: Arc::new(Inner {
                budget: Arc::new(Semaphore::new(units as usize)),
                units,
                readers: Arc::new(Semaphore::new(readers)),
                jobs: Mutex::default(),
                without: Mutex::default(),
                #[cfg(test)]
                meter: tests::Meter::default(),
            }),
        }
    }

    /// The preview of `source`, whose bytes are `original`: from the store, or made now.
    pub async fn get(
        &self,
        source: &PreviewSource,
        original: &BlobMeta,
        size: PreviewSize,
    ) -> Result<Preview> {
        self.cached(source, original, size.as_str(), move |bytes, header| {
            reduce::reduce(bytes, header, size)
        })
        .await
    }

    /// The copy of a stored image to send to a model, `None` when the original goes as it is:
    /// because it is within what providers take, or because it cannot be reduced.
    pub async fn for_model(
        &self,
        source: &PreviewSource,
        original: &BlobMeta,
    ) -> Result<Option<(Bytes, &'static str)>> {
        if let Preview::Made { bytes, mime } = self.get(source, original, PreviewSize::Screen).await?
            && bytes.len() <= reduce::MODEL_MAX_BYTES
        {
            return Ok(Some((bytes, mime)));
        }
        let made = self
            .cached(source, original, MODEL, |bytes, header| {
                if reduce::fits_model(header, bytes.len()) {
                    return Reduced::Original;
                }
                match reduce::reduce_for_model(bytes, header) {
                    Some((bytes, mime)) => Reduced::Made { bytes, mime },
                    None => Reduced::None,
                }
            })
            .await?;
        Ok(match made {
            Preview::Made { bytes, mime } => Some((bytes, mime)),
            Preview::Original | Preview::None => None,
        })
    }

    /// [`Previews::for_model`], where a failure means the original goes as it is.
    pub async fn model_copy(&self, source: &PreviewSource, original: &BlobMeta) -> Option<ModelImage> {
        match self.for_model(source, original).await {
            Ok(copy) => copy.map(|(bytes, mime)| (bytes.into(), mime)),
            Err(e) => {
                tracing::warn!(?source, "could not make an image smaller for the model: {e}");
                None
            }
        }
    }

    /// [`Previews::for_model`] for bytes that are not stored anywhere, so nothing is kept.
    pub async fn bytes_for_model(&self, bytes: Vec<u8>) -> (Vec<u8>, Option<&'static str>) {
        let bytes = Bytes::from(bytes);
        let small = reduce::format_of(&bytes).is_none()
            || Header::read(&bytes).is_none_or(|h| reduce::fits_model(&h, bytes.len()));
        if small {
            return (bytes.into(), None);
        }
        let reduced = self
            .run(bytes.clone(), |bytes, header| match reduce::reduce_for_model(bytes, header) {
                Some((bytes, mime)) => Reduced::Made { bytes, mime },
                None => Reduced::None,
            })
            .await;
        match reduced {
            Reduced::Made { bytes, mime } => (bytes, Some(mime)),
            Reduced::Original | Reduced::None => (bytes.into(), None),
        }
    }

    /// Remove every preview of `source`.
    pub async fn delete(&self, source: &PreviewSource) -> Result<()> {
        self.blobs.delete_prefix(&source.folder()?).await
    }

    async fn cached(
        &self,
        source: &PreviewSource,
        original: &BlobMeta,
        name: &str,
        make: impl FnOnce(&[u8], &Header) -> Reduced + Send + 'static,
    ) -> Result<Preview> {
        let key = source.folder()?.join(name)?;
        if let Some(found) = self.find(&key).await? {
            return Ok(found);
        }
        let job = {
            let mut jobs = self.inner.jobs.lock();
            jobs.retain(|_, job| job.strong_count() > 0);
            match jobs.get(key.as_str()).and_then(Weak::upgrade) {
                Some(job) => job,
                None => {
                    let job = Arc::new(tokio::sync::Mutex::new(()));
                    jobs.insert(key.as_str().to_string(), Arc::downgrade(&job));
                    job
                }
            }
        };
        let only = job.lock_owned().await;
        if let Some(found) = self.find(&key).await? {
            return Ok(found);
        }
        // A task of its own: a caller that hangs up neither wastes the work nor frees its share
        // of the budget while the work still runs.
        let this = self.clone();
        let original = original.clone();
        tokio::spawn(async move {
            let _only = only;
            this.make(key, original, make).await
        })
        .await?
    }

    async fn find(&self, key: &BlobKey) -> Result<Option<Preview>> {
        if let Some(known) = self.inner.without.lock().get(key.as_str()) {
            return Ok(Some(known.clone()));
        }
        Ok(self.blobs.get(key).await?.and_then(|bytes| {
            reduce::mime_of(&bytes).map(|mime| Preview::Made { bytes, mime })
        }))
    }

    async fn make(
        &self,
        key: BlobKey,
        original: BlobMeta,
        make: impl FnOnce(&[u8], &Header) -> Reduced + Send + 'static,
    ) -> Result<Preview> {
        // The first bytes tell whether the rest is worth reading: a film is not.
        if original.size > MAX_SOURCE_BYTES || !self.is_image(&original).await? {
            return Ok(self.remember(&key, Preview::None));
        }
        let reading = self.inner.readers.clone().acquire_owned().await?;
        let Some(bytes) = self.blobs.get(&original.key).await? else {
            return Ok(Preview::None);
        };
        let reduced = self.run(bytes, make).await;
        drop(reading);
        match reduced {
            Reduced::Original => Ok(self.remember(&key, Preview::Original)),
            Reduced::None => Ok(self.remember(&key, Preview::None)),
            Reduced::Made { bytes, mime } => {
                let bytes = Bytes::from(bytes);
                // Not being able to keep it is no reason not to show it.
                if let Err(e) = self.blobs.put(&key, bytes.clone()).await {
                    tracing::warn!(%key, "could not keep a preview: {e}");
                } else if matches!(self.blobs.head(&original.key).await, Ok(None)) {
                    // Its source was deleted meanwhile, and took only the previews of then.
                    let _ = self.blobs.delete(&key).await;
                }
                Ok(Preview::Made { bytes, mime })
            }
        }
    }

    async fn is_image(&self, original: &BlobMeta) -> Result<bool> {
        use futures::StreamExt;
        if original.size == 0 {
            return Ok(false);
        }
        let range = Some((0, original.size.min(HEAD) - 1));
        let Some((_, mut stream)) = self.blobs.get_range(&original.key, range).await? else {
            return Ok(false);
        };
        let mut head = Vec::with_capacity(HEAD as usize);
        while let Some(chunk) = stream.next().await {
            head.extend_from_slice(&chunk?);
        }
        Ok(reduce::format_of(&head).is_some())
    }

    fn remember(&self, key: &BlobKey, outcome: Preview) -> Preview {
        let mut without = self.inner.without.lock();
        if without.len() >= REMEMBERED {
            without.clear();
        }
        without.insert(key.as_str().to_string(), outcome.clone());
        outcome
    }

    /// Run `make` off the async threads, within the memory budget.
    async fn run(
        &self,
        bytes: Bytes,
        make: impl FnOnce(&[u8], &Header) -> Reduced + Send + 'static,
    ) -> Reduced {
        let Some(header) = Header::read(&bytes) else {
            return Reduced::None;
        };
        let Some(share) = self.share(header.weight(bytes.len())).await else {
            return Reduced::None;
        };
        #[cfg(test)]
        let meter = self.inner.meter.clone();
        let done = tokio::task::spawn_blocking(move || {
            // Given back when the work is done, however it ends.
            let _share = share;
            #[cfg(test)]
            let _running = meter.start(_share.num_permits());
            make(&bytes, &header)
        })
        .await;
        done.unwrap_or_else(|e| {
            tracing::warn!("making a preview failed: {e}");
            Reduced::None
        })
    }

    /// A share of the budget for `weight` bytes. Work heavier than the whole budget runs alone.
    async fn share(&self, weight: u64) -> Option<OwnedSemaphorePermit> {
        let units = weight.div_ceil(UNIT).clamp(1, u64::from(self.inner.units)) as u32;
        self.inner.budget.clone().acquire_many_owned(units).await.ok()
    }
}

/// Remove the previews of an agent's artifacts: all of them, those of one artifact, or those of
/// one of its versions.
pub async fn delete_artifact_previews(
    blobs: &dyn BlobStore,
    agent_id: &str,
    artifact: Option<(&str, Option<&str>)>,
) -> Result<()> {
    let mut folder = artifact_folder(agent_id)?;
    if let Some((artifact_id, version)) = artifact {
        folder = folder.join(artifact_id)?;
        if let Some(version) = version {
            folder = folder.join(version)?;
        }
    }
    blobs.delete_prefix(&folder).await
}
