//! What the card watches: the page as Chromium paints it, where the agent acts, and the
//! browser's state. Frames come from the page's screencast, so none are sent while it is still,
//! and they go to the watching card only, never stored.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use serde_json::{Value, json};
use tauri::ipc::Channel;
use tokio::sync::broadcast::error::RecvError;

use super::{Key, cdp::Event, manager::BrowserManager, page, sound};

/// How often the browser's state is looked at, and a switch of tab noticed.
const STATE_EVERY: Duration = Duration::from_millis(500);

struct Watch {
    channel: Channel<Value>,
    generation: u64,
    /// The last state sent, so only changes are.
    sent: Option<Value>,
}

#[derive(Default)]
pub struct Watchers {
    inner: Mutex<HashMap<Key, Watch>>,
    generations: Mutex<u64>,
    /// Starting and stopping a browser's screencast, one at a time. A card replaced by another
    /// ends its watch while the new one starts: its stop must not land after the new start.
    casting: Mutex<HashMap<Key, Arc<tokio::sync::Mutex<()>>>>,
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
                sent: None,
            },
        );
        generation
    }

    fn watched(&self, key: &Key) -> bool {
        self.map().contains_key(key)
    }

    fn casting(&self, key: &Key) -> Arc<tokio::sync::Mutex<()>> {
        self.casting.lock().unwrap_or_else(|e| e.into_inner()).entry(key.clone()).or_default().clone()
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
        // The tab being streamed: its id, its connection and its frames.
        let mut streaming: Option<(String, Arc<page::Tab>, tokio::sync::broadcast::Receiver<Event>)> = None;
        // A page still loading refuses a screencast; it is asked again on the next round.
        let mut started = false;
        loop {
            let ours = manager.watchers.map().get(&key).is_some_and(|watch| watch.generation == generation);
            if !ours {
                break;
            }
            let Some((window, tab, id)) = manager.current(&key) else {
                manager.watchers.closed(&key);
                break;
            };
            if streaming.as_ref().is_none_or(|(streamed, _, _)| *streamed != id) {
                if let Some((_, old, _)) = streaming.take() {
                    let _casting = manager.watchers.casting(&key).lock_owned().await;
                    stop(&old).await;
                }
                streaming = Some((id.clone(), tab.clone(), tab.cdp.frames()));
                started = false;
            }
            if !started {
                sound::keep_shown(&window);
                let _casting = manager.watchers.casting(&key).lock_owned().await;
                match start(&tab).await {
                    Ok(()) => started = true,
                    Err(e) => tracing::debug!("the card cannot show the page yet: {e}"),
                }
            }
            if let Ok(state) = tab.state().await {
                manager.publish_state(&key, Some((&state, &id)));
            }
            let Some((_, tab, events)) = streaming.as_mut() else { continue };
            let until = tokio::time::Instant::now() + STATE_EVERY;
            loop {
                let event = match tokio::time::timeout_at(until, events.recv()).await {
                    Err(_) => break,
                    Ok(Ok(event)) => event,
                    // A frame was lost unacknowledged, and the screencast waits for it.
                    Ok(Err(RecvError::Lagged(_))) => {
                        let _casting = manager.watchers.casting(&key).lock_owned().await;
                        stop(tab).await;
                        started = false;
                        break;
                    }
                    Ok(Err(RecvError::Closed)) => break,
                };
                if let Some(frame) = frame(&event.params) {
                    manager.watchers.send(&key, frame);
                }
                // Acknowledged once the card has it, so frames never pile up.
                let ack = json!({ "sessionId": event.params["sessionId"] });
                let _ = tab.cdp.call("Page.screencastFrameAck", ack, None).await;
            }
        }
        // A card that took over this watch streams the same page: it is left streaming.
        if let Some((_, tab, _)) = streaming {
            let _casting = manager.watchers.casting(&key).lock_owned().await;
            if !manager.watchers.watched(&key) {
                stop(&tab).await;
            }
        }
    });
    generation
}

async fn start(tab: &page::Tab) -> Result<(), super::tools::Fail> {
    let params = json!({ "format": "jpeg", "quality": 70, "maxWidth": 1000, "maxHeight": 640, "everyNthFrame": 1 });
    tab.cdp.call("Page.startScreencast", params, None).await.map(|_| ())
}

async fn stop(tab: &page::Tab) {
    let _ = tab.cdp.call("Page.stopScreencast", json!({}), None).await;
}

/// The card's message for one `Page.screencastFrame`.
fn frame(params: &Value) -> Option<Value> {
    let data = params["data"].as_str()?;
    let meta = &params["metadata"];
    Some(json!({
        "kind": "frame",
        "mime": "image/jpeg",
        "jpeg": data,
        "w": meta["deviceWidth"],
        "h": meta["deviceHeight"],
        "scroll": { "x": meta["scrollOffsetX"], "y": meta["scrollOffsetY"] },
        "at": vizier_core::time::now().to_rfc3339(),
    }))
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

    #[test]
    fn a_screencast_frame_becomes_the_cards_message() {
        let params = json!({
            "data": "/9j/AAA",
            "sessionId": 3,
            "metadata": { "deviceWidth": 1000, "deviceHeight": 640, "scrollOffsetX": 0, "scrollOffsetY": 120, "timestamp": 1_765_000_000.5 },
        });
        let message = frame(&params).unwrap();
        assert_eq!(
            (message["kind"].clone(), message["jpeg"].clone(), message["w"].clone(), message["scroll"]["y"].clone()),
            (json!("frame"), json!("/9j/AAA"), json!(1000), json!(120))
        );
        assert!(message["at"].as_str().is_some_and(|at| at.contains('T')));
        assert!(frame(&json!({})).is_none());
    }
}
