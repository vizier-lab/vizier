//! While a server account is active, the Vizier on this computer keeps running (FR-004), and its
//! inbox is announced with native notifications so nothing local goes unseen. Selecting the app
//! within a minute of one switches back to This computer and opens its notifications. When This
//! computer is active the window's own inbox announces them instead, so this one closes and
//! nothing is announced twice.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use serde_json::Value;

use crate::{
    backend::{Backend, Stream},
    engine::Engine,
};

/// How long after a local notification focusing the window counts as answering it.
const ANSWER_WINDOW: Duration = Duration::from_secs(60);

/// What the window's own inbox shows (`SHOWN` in `webui/app/api/endpoints/notifications.ts`), so
/// switching accounts does not change what is announced.
const SHOWN: &str = "chat_reply,failed";

pub type Announce = Arc<dyn Fn(String, String) + Send + Sync>;

#[derive(Default)]
pub struct LocalInbox {
    stream: Mutex<Option<Arc<dyn Stream>>>,
    notified_at: Arc<Mutex<Option<Instant>>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// The title and body of a native notification for one inbox frame, if it is a new item.
pub fn announcement(frame: &Value) -> Option<(String, String)> {
    if frame["type"] != "notification" {
        return None;
    }
    let item = &frame["item"];
    let text = item["text"].as_str().unwrap_or_default().to_owned();
    let agent = item["agent_name"].as_str().or(item["agent_id"].as_str()).unwrap_or("Vizier");
    Some((format!("{agent} · This computer"), text))
}

impl LocalInbox {
    /// Opens or closes the subscription: open exactly when `wanted` and the engine serves.
    pub async fn sync(&self, wanted: bool, engine: &Engine, announce: Announce) {
        let wanted = wanted && engine.state().is_serving();
        let open = lock(&self.stream).is_some();
        if wanted == open {
            return;
        }
        if !wanted {
            if let Some(stream) = lock(&self.stream).take() {
                stream.close();
            }
            return;
        }
        let notified_at = self.notified_at.clone();
        let sink = Box::new(move |frame: Value| {
            if let Some((title, body)) = announcement(&frame) {
                *lock(&notified_at) = Some(Instant::now());
                announce(title, body);
            }
        });
        match engine.open_inbox(Some(SHOWN), sink).await {
            Ok(stream) => {
                // Another sync may have opened one meanwhile; keep only one.
                let mut held = lock(&self.stream);
                if held.is_some() {
                    stream.close();
                } else {
                    *held = Some(stream);
                }
            }
            Err(e) => tracing::warn!("the local inbox could not be opened: {}", e.status),
        }
    }

    pub fn is_open(&self) -> bool {
        lock(&self.stream).is_some()
    }

    /// On window focus: whether a local notification was shown in the last minute (once).
    pub fn answered(&self) -> bool {
        matches!(lock(&self.notified_at).take(), Some(at) if at.elapsed() <= ANSWER_WINDOW)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_new_items_are_announced() {
        let item = json!({ "type": "notification", "item": { "agent_id": "atlas", "text": "Backup done" } });
        assert_eq!(announcement(&item), Some(("atlas · This computer".into(), "Backup done".into())));
        assert_eq!(announcement(&json!({ "type": "read", "id": "n1" })), None);
        assert_eq!(announcement(&json!({ "type": "hello" })), None);
    }

    #[test]
    fn a_focus_answers_a_recent_notification_once() {
        let inbox = LocalInbox::default();
        assert!(!inbox.answered());
        *lock(&inbox.notified_at) = Some(Instant::now());
        assert!(inbox.answered());
        assert!(!inbox.answered());
        *lock(&inbox.notified_at) = Some(Instant::now() - ANSWER_WINDOW - Duration::from_secs(1));
        assert!(!inbox.answered());
    }
}
