//! What each conversation last saw of a file, so an edit never lands on text the agent has not
//! read. Held in memory: after a restart the agent reads again.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Mutex,
};

use anyhow::Result;

use super::{refuse, sha256};

const MAX_PER_CONVERSATION: usize = 1024;

/// By conversation and file: the hash of what it saw, and when, as a count.
type Seen = HashMap<String, HashMap<PathBuf, (String, u64)>>;

#[derive(Default)]
pub struct Ledger(Mutex<Seen>);

impl Ledger {
    fn held(&self) -> std::sync::MutexGuard<'_, Seen> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn saw(&self, conversation: &str, path: &Path, bytes: &[u8]) {
        let mut held = self.held();
        let seen = held.entry(conversation.into()).or_default();
        let next = seen.values().map(|(_, at)| at + 1).max().unwrap_or(0);
        seen.insert(path.into(), (sha256(bytes), next));
        if seen.len() > MAX_PER_CONVERSATION
            && let Some(oldest) = seen.iter().min_by_key(|(_, (_, at))| *at).map(|(path, _)| path.clone())
        {
            seen.remove(&oldest);
        }
    }

    pub fn check(&self, conversation: &str, path: &Path, rel: &str, now: &[u8]) -> Result<()> {
        match self.held().get(conversation).and_then(|seen| seen.get(path)) {
            Some((hash, _)) if *hash == sha256(now) => Ok(()),
            Some(_) => Err(refuse("stale_read", format!("{rel} changed since you read it. Read it again, then make your change to what it says now."))),
            None => Err(refuse("stale_read", format!("Read {rel} before you change it."))),
        }
    }

    pub fn forget(&self, conversation: &str) {
        self.held().remove(conversation);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_read_and_is_unchanged() {
        let ledger = Ledger::default();
        let path = Path::new("/p/a");
        assert!(ledger.check("one", path, "a", b"x").is_err());
        ledger.saw("one", path, b"x");
        assert!(ledger.check("one", path, "a", b"x").is_ok());
        assert!(ledger.check("one", path, "a", b"y").is_err());
        assert!(ledger.check("two", path, "a", b"x").is_err());
        ledger.forget("one");
        assert!(ledger.check("one", path, "a", b"x").is_err());
    }

    #[test]
    fn the_oldest_makes_way() {
        let ledger = Ledger::default();
        for i in 0..=MAX_PER_CONVERSATION {
            ledger.saw("one", Path::new(&format!("/p/{i}")), b"x");
        }
        assert!(ledger.check("one", Path::new("/p/0"), "0", b"x").is_err());
        assert!(ledger.check("one", Path::new("/p/1"), "1", b"x").is_ok());
    }
}
