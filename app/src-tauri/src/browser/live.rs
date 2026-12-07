//! What the card watches: frames of the page while it changes, where the agent acts, and the
//! browser's state. Frames go to the watching card only and are never stored.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use base64::Engine as _;
use serde_json::{Value, json};
use tauri::ipc::Channel;
use tokio::time::Instant;

use super::{Key, manager::BrowserManager, page, picture};

const FRAME_EVERY: Duration = Duration::from_millis(150);
const STILL_EVERY: Duration = Duration::from_secs(1);

struct Watch {
    channel: Channel<Value>,
    generation: u64,
    /// An action ran: the next frame is taken even if nothing else changed.
    acted: bool,
    /// The last state sent, so only changes are.
    sent: Option<Value>,
}

#[derive(Default)]
pub struct Watchers {
    inner: Mutex<HashMap<Key, Watch>>,
    generations: Mutex<u64>,
}

impl Watchers {
    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<Key, Watch>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn add(&self, key: &Key, channel: Channel<Value>) -> u64 {
        let mut generations = self.generations.lock().unwrap_or_else(|e| e.into_inner());
        *generations += 1;
        let generation = *generations;
        self.map().insert(
            key.clone(),
            Watch {
                channel,
                generation,
                acted: true,
                sent: None,
            },
        );
        generation
    }

    pub fn remove(&self, key: &Key) {
        self.map().remove(key);
    }

    /// End one watch. A card that stops may be heard after the card replacing it has started,
    /// so only the watch it names goes.
    pub fn end(&self, key: &Key, generation: u64) {
        let mut map = self.map();
        if map.get(key).is_some_and(|watch| watch.generation == generation) {
            map.remove(key);
        }
    }

    fn send(&self, key: &Key, frame: Value) {
        let channel = self.map().get(key).map(|watch| watch.channel.clone());
        if let Some(channel) = channel
            && channel.send(frame).is_err()
        {
            self.remove(key);
        }
    }

    /// Where an action happened, for the card's marker.
    pub fn action(&self, key: &Key, call_id: &str, action: &str, target: &Value) {
        if let Some(watch) = self.map().get_mut(key) {
            watch.acted = true;
        }
        self.send(key, json!({ "kind": "action", "call_id": call_id, "action": action, "target": target }));
    }

    pub fn state(&self, key: &Key, state: Value) {
        {
            let mut map = self.map();
            let Some(watch) = map.get_mut(key) else { return };
            if watch.sent.as_ref() == Some(&state) {
                return;
            }
            watch.sent = Some(state.clone());
        }
        self.send(key, state);
    }

    /// The browser closed: say so and stop watching it.
    pub fn closed(&self, key: &Key) {
        self.send(key, json!({ "kind": "state", "state": "closed" }));
        self.remove(key);
    }
}

/// Send frames of `key`'s browser to `channel` until it closes or is no longer watched.
/// Answers the number of this watch.
pub fn watch(manager: Arc<BrowserManager>, key: Key, channel: Channel<Value>) -> u64 {
    let generation = manager.watchers.add(&key, channel);
    tauri::async_runtime::spawn(async move {
        let mut drawn = None;
        let mut drawn_at = Instant::now() - STILL_EVERY;
        loop {
            let acted = {
                let mut map = manager.watchers.map();
                match map.get_mut(&key) {
                    Some(watch) if watch.generation == generation => std::mem::take(&mut watch.acted),
                    _ => break,
                }
            };
            let Some((window, tab)) = manager.current_window(&key) else {
                manager.watchers.closed(&key);
                break;
            };
            if let Ok(page) = page::state(&window, &manager.driver).await {
                manager.publish_state(&key, Some((&page, &tab)));
                let look = (page.doc.clone(), page.url.clone(), page.mutations, page.x as i64, page.y as i64);
                if (acted || drawn.as_ref() != Some(&look) || drawn_at.elapsed() >= STILL_EVERY)
                    && let Ok(picture) = picture::take(&window, picture::Format::Jpeg).await
                {
                    drawn = Some(look);
                    drawn_at = Instant::now();
                    manager.watchers.send(
                        &key,
                        json!({
                            "kind": "frame",
                            "mime": picture.mime,
                            "jpeg": base64::engine::general_purpose::STANDARD.encode(&picture.bytes),
                            "w": page.w,
                            "h": page.h,
                            "at": vizier_core::time::now().to_rfc3339(),
                        }),
                    );
                }
            }
            tokio::time::sleep(FRAME_EVERY).await;
        }
    });
    generation
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_stop_does_not_end_the_watch_that_replaced_it() {
        let watchers = Watchers::default();
        let key = Key {
            agent_id: "agent".into(),
            topic_id: "topic".into(),
        };
        let first = watchers.add(&key, Channel::new(|_| Ok(())));
        let second = watchers.add(&key, Channel::new(|_| Ok(())));
        watchers.end(&key, first);
        assert_eq!(watchers.map().get(&key).map(|watch| watch.generation), Some(second));
        watchers.end(&key, second);
        assert!(watchers.map().is_empty());
    }
}
