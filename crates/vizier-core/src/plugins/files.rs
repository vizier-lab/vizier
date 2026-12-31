//! The files of an approved package that Vizier itself shows: its description, its icon and what
//! the WebUI displays. Read from the package as it was approved, never from where it was built.

use std::{
    collections::{BTreeMap, VecDeque},
    io::Read,
    sync::Arc,
};

use bytes::Bytes;
use parking_lot::Mutex;

use super::package;
use crate::{schema::plugin::PluginVersion, storage::blob::BlobStore};

/// A larger one isn't shown.
const MAX_FILE: u64 = 5 << 20;
/// How many packages' files are held.
const HELD: usize = 32;

type Files = Arc<BTreeMap<String, Bytes>>;

/// The files read lately, by fingerprint: what they are never changes.
#[derive(Default)]
pub struct PackageFiles(Mutex<VecDeque<(String, Files)>>);

impl PackageFiles {
    /// `name` as the manifest of `version` gives it. `None` if the package has no such file, or
    /// the manifest doesn't name it.
    pub async fn get(&self, blobs: &dyn BlobStore, version: &PluginVersion, name: &str) -> anyhow::Result<Option<Bytes>> {
        let held = self.0.lock().iter().find(|(f, _)| *f == version.fingerprint).map(|(_, files)| files.clone());
        let files = match held {
            Some(files) => files,
            None => {
                let files = read(blobs, version).await?;
                let mut held = self.0.lock();
                held.truncate(HELD - 1);
                held.push_front((version.fingerprint.clone(), files.clone()));
                files
            }
        };
        Ok(files.get(name.trim_start_matches("./")).cloned())
    }
}

async fn read(blobs: &dyn BlobStore, version: &PluginVersion) -> anyhow::Result<Files> {
    let key = package::blob_key(&version.manifest.id, &version.fingerprint).map_err(|e| anyhow::anyhow!(e.to_string()))?;
    let Some(packed) = blobs.get(&key).await? else { return Ok(Files::default()) };
    let wanted: Vec<String> =
        version.manifest.files().into_iter().map(|(_, file)| file.trim_start_matches("./").to_string()).collect();
    tokio::task::spawn_blocking(move || {
        let mut out = BTreeMap::new();
        for entry in tar::Archive::new(flate2::read::GzDecoder::new(&packed[..])).entries()? {
            let entry = entry?;
            let name = entry.path()?.to_string_lossy().trim_start_matches("./").to_string();
            if wanted.contains(&name) && entry.size() <= MAX_FILE {
                let mut bytes = vec![];
                entry.take(MAX_FILE).read_to_end(&mut bytes)?;
                out.insert(name, Bytes::from(bytes));
            }
        }
        Ok(Arc::new(out))
    })
    .await?
}
