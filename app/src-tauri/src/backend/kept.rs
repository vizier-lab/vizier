//! What a server account's window has already loaded and the server says never changes. The
//! webview does not cache what a custom scheme answers, so without this every page would fetch
//! the same pictures over the network again.

use std::{collections::HashMap, sync::Mutex};

use crate::ipc::AssetReply;

/// All of it together; a gallery's pictures are about 100 KB each.
const ROOM: usize = 64 * 1024 * 1024;
/// A larger reply is likelier a film or a download than a picture seen again.
const LARGEST: usize = 8 * 1024 * 1024;

/// In memory only, and dropped with the account's connection.
#[derive(Default)]
pub struct Kept(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    replies: HashMap<String, (u64, AssetReply)>,
    bytes: usize,
    uses: u64,
}

impl Kept {
    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn get(&self, uri: &str) -> Option<AssetReply> {
        let mut inner = self.inner();
        inner.uses += 1;
        let now = inner.uses;
        let (used, reply) = inner.replies.get_mut(uri)?;
        *used = now;
        Some(reply.clone())
    }

    /// Keeps `reply` when it is whole and marked as never changing, letting go of what was used
    /// longest ago to make room.
    pub fn keep(&self, uri: &str, reply: &AssetReply) {
        let forever = reply
            .headers
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("cache-control") && value.contains("immutable"));
        if reply.status != 200 || !forever || reply.body.len() > LARGEST {
            return;
        }
        let mut inner = self.inner();
        inner.uses += 1;
        let now = inner.uses;
        if let Some((_, old)) = inner.replies.insert(uri.to_owned(), (now, reply.clone())) {
            inner.bytes -= old.body.len();
        }
        inner.bytes += reply.body.len();
        while inner.bytes > ROOM {
            let Some(oldest) = inner.replies.iter().min_by_key(|(_, (used, _))| *used).map(|(uri, _)| uri.clone()) else {
                break;
            };
            if let Some((_, gone)) = inner.replies.remove(&oldest) {
                inner.bytes -= gone.body.len();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(status: u16, cache: &str, size: usize) -> AssetReply {
        AssetReply { status, headers: vec![("cache-control".into(), cache.into())], body: vec![0; size] }
    }

    #[test]
    fn only_whole_replies_that_never_change_are_kept() {
        let kept = Kept::default();
        let forever = "private, max-age=31536000, immutable";
        kept.keep("/a", &reply(200, forever, 10));
        kept.keep("/changes", &reply(200, "private, no-cache", 10));
        kept.keep("/part", &reply(206, forever, 10));
        kept.keep("/large", &reply(200, forever, LARGEST + 1));
        assert_eq!(kept.get("/a").map(|r| r.body.len()), Some(10));
        for uri in ["/changes", "/part", "/large", "/never"] {
            assert!(kept.get(uri).is_none(), "{uri}");
        }
    }

    #[test]
    fn the_one_unused_longest_makes_room() {
        let kept = Kept::default();
        for i in 0..8 {
            kept.keep(&format!("/{i}"), &reply(200, "immutable", LARGEST));
        }
        kept.get("/0");
        kept.keep("/8", &reply(200, "immutable", LARGEST));
        assert!(kept.get("/0").is_some() && kept.get("/8").is_some());
        assert!(kept.get("/1").is_none());
        assert!(kept.inner().bytes <= ROOM);
        // The same address again takes its own place.
        kept.keep("/8", &reply(200, "immutable", 5));
        let inner = kept.inner();
        assert_eq!(inner.bytes, inner.replies.values().map(|(_, r)| r.body.len()).sum::<usize>());
    }
}
