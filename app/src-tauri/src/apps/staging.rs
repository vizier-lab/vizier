//! App files the window hands over in parts, kept until the person adds or drops them: with data
//! one can be hundreds of megabytes, and a webview gives one buffer per call.

use std::{
    collections::HashMap,
    fs,
    io::Write,
    path::PathBuf,
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};

use super::limits::MAX_UNPACKED_BYTES;

/// A file nobody has touched for this long is dropped: its page is gone.
const IDLE: Duration = Duration::from_secs(60 * 60);

struct Incoming {
    size: u64,
    got: u64,
    touched: Instant,
}

pub struct Staging {
    folder: PathBuf,
    open: Mutex<HashMap<String, Incoming>>,
}

impl Staging {
    /// Files in `folder`, which is emptied: nothing in it outlives the app.
    pub fn new(folder: PathBuf) -> Self {
        let _ = fs::remove_dir_all(&folder);
        Self {
            folder,
            open: Mutex::default(),
        }
    }

    fn open(&self) -> MutexGuard<'_, HashMap<String, Incoming>> {
        self.open.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Only ids given out here name a file.
    fn file(&self, id: &str) -> PathBuf {
        self.folder.join(format!("{id}.vzapp"))
    }

    pub fn begin(&self, size: u64) -> Result<String> {
        if size > MAX_UNPACKED_BYTES {
            bail!(
                "the file is larger than {} GiB",
                MAX_UNPACKED_BYTES / (1024 * 1024 * 1024)
            );
        }
        let mut open = self.open();
        open.retain(|id, file| {
            let keep = file.touched.elapsed() < IDLE;
            if !keep {
                let _ = fs::remove_file(self.file(id));
            }
            keep
        });
        let id = uuid::Uuid::new_v4().simple().to_string();
        fs::create_dir_all(&self.folder).with_context(|| format!("could not create {}", self.folder.display()))?;
        fs::File::create(self.file(&id))?;
        open.insert(
            id.clone(),
            Incoming {
                size,
                got: 0,
                touched: Instant::now(),
            },
        );
        Ok(id)
    }

    pub fn append(&self, id: &str, bytes: &[u8]) -> Result<()> {
        let mut open = self.open();
        let Some(file) = open.get_mut(id) else {
            bail!("the file is no longer open");
        };
        if file.got + bytes.len() as u64 > file.size {
            bail!("the file grew while it was sent");
        }
        fs::OpenOptions::new()
            .append(true)
            .open(self.file(id))?
            .write_all(bytes)?;
        file.got += bytes.len() as u64;
        file.touched = Instant::now();
        Ok(())
    }

    /// The whole file.
    pub fn path(&self, id: &str) -> Result<PathBuf> {
        let mut open = self.open();
        match open.get_mut(id) {
            Some(file) if file.got == file.size => {
                file.touched = Instant::now();
                Ok(self.file(id))
            }
            Some(_) => bail!("the file has not all arrived"),
            None => bail!("the file is no longer open"),
        }
    }

    pub fn discard(&self, id: &str) {
        if self.open().remove(id).is_some() {
            let _ = fs::remove_file(self.file(id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_arrives_in_parts_and_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let staging = Staging::new(dir.path().join("incoming"));
        let id = staging.begin(4).unwrap();
        staging.append(&id, b"ab").unwrap();
        assert!(staging.path(&id).is_err());
        assert!(staging.append(&id, b"cde").is_err());
        staging.append(&id, b"cd").unwrap();
        let path = staging.path(&id).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"abcd");
        staging.discard(&id);
        assert!(!path.exists());
        assert!(staging.path("../x").is_err());
    }
}
