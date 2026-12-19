//! The `.vz` manifest: what the archive holds and a checksum for every file in it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{Part, PartSize};

pub const MANIFEST: &str = "manifest.json";
pub const VIZIERFILE: &str = "Vizierfile";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub vizier_version: String,
    /// RFC 3339 with the writer's offset.
    pub written_at: String,
    pub agent_name: String,
    #[serde(default)]
    pub parts: BTreeMap<Part, PartSize>,
    /// SHA-256 (hex) of every file but this one, by path.
    #[serde(default)]
    pub files: BTreeMap<String, String>,
}

/// Hex SHA-256 of `bytes`.
pub fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub fn hex(digest: &[u8]) -> String {
    use std::fmt::Write;
    digest.iter().fold(String::with_capacity(digest.len() * 2), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// A writer that hashes what goes through it, for checking an entry without holding it.
#[derive(Default)]
pub struct HashingSink(pub Sha256);

impl HashingSink {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn finish(self) -> String {
        hex(&self.0.finalize())
    }
}

impl std::io::Write for HashingSink {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.update(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
