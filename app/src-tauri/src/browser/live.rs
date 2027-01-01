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

use super::{
    Key,
    cdp::{Cdp, Event},
    manager::BrowserManager,
    page, sound, Viewport,
};

/// How often the browser's state is looked at, and a switch of tab noticed.
const STATE_EVERY: Duration = Duration::from_millis(500);

/// The picture's size in device pixels, before a card says how large it draws it.
const DEFAULT_SIZE: Size = Size { width: 1000, height: 640 };

/// How large the card draws the page, in device pixels: the screencast is sized to it, so a
/// small card is not sent a large picture and a large one gets a sharp one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

impl Size {
    pub fn new(width: f64, height: f64) -> Self {
        let clamp = |v: f64, low: f64, high: f64| v.round().clamp(low, high) as u32;
        Self { width: clamp(width, 320.0, 2560.0), height: clamp(height, 200.0, 1600.0) }
    }

    /// A card that grows or shrinks a little keeps its stream: restarting costs a frame.
    fn differs(self, other: Self) -> bool {
        self.width.abs_diff(other.width) > 64 || self.height.abs_diff(other.height) > 64
    }
}

struct Watch {
    channel: Channel<Value>,
    generation: u64,
    /// The last state sent, so only changes are.
    sent: Option<Value>,
    size: Size,
}

#[derive(Default)]
pub struct Watchers {
    inner: Mutex<HashMap<Key, Watch>>,
    generations: Mutex<u64>,
    /// Starting and stopping a browser's screencast, one at a time. A card replaced by another
    /// ends its watch while the new one starts: its stop must not land after the new start.
    casting: Mutex<HashMap<Key, Arc<tokio::sync::Mutex<()>>>>,
    /// The person went to another tab: shown at once, not at the next look.
    moved: tokio::sync::Notify,
}

impl Watchers {
    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<Key, Watch>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn add(&self, key: &Key, channel: Channel<Value>, size: Option<Size>) -> u64 {
        let mut generations = self.generations.lock().unwrap_or_else(|e| e.into_inner());
        *generations += 1;
        let generation = *generations;
        self.map().insert(
            key.clone(),
            Watch {
                channel,
                generation,
                sent: None,
                size: size.unwrap_or(DEFAULT_SIZE),
            },
        );
        generation
    }

    /// The card of watch `generation` now draws the page at `size`.
    pub fn resize(&self, key: &Key, generation: u64, size: Size) {
        if let Some(watch) = self.map().get_mut(key).filter(|watch| watch.generation == generation) {
            watch.size = size;
        }
    }

    fn size(&self, key: &Key) -> Size {
        self.map().get(key).map_or(DEFAULT_SIZE, |watch| watch.size)
    }

    fn watched(&self, key: &Key) -> bool {
        self.map().contains_key(key)
    }

    fn casting(&self, key: &Key) -> Arc<tokio::sync::Mutex<()>> {
        self.casting.lock().unwrap_or_else(|e| e.into_inner()).entry(key.clone()).or_default().clone()
    }

    pub fn moved(&self) {
        self.moved.notify_waiters();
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
pub fn watch(manager: Arc<BrowserManager>, key: Key, channel: Channel<Value>, size: Option<Size>) -> u64 {
    let generation = manager.watchers.add(&key, channel, size);
    tauri::async_runtime::spawn(async move {
        // The tab being streamed: its id, its connection and its frames.
        let mut streaming: Option<(String, Arc<page::Tab>, tokio::sync::broadcast::Receiver<Event>)> = None;
        // A page still loading refuses a screencast; it is asked again on the next round. The
        // size it was started at, so a card drawn larger restarts it.
        let mut started: Option<Size> = None;
        let mut laid_out: Option<Viewport> = None;
        loop {
            let ours = manager.watchers.map().get(&key).is_some_and(|watch| watch.generation == generation);
            if !ours {
                break;
            }
            let Some((window, tab, id)) = manager.shown(&key) else {
                manager.watchers.closed(&key);
                break;
            };
            if streaming.as_ref().is_none_or(|(streamed, _, _)| *streamed != id) {
                if let Some((_, old, _)) = streaming.take() {
                    let _casting = manager.watchers.casting(&key).lock_owned().await;
                    stop(&old).await;
                }
                streaming = Some((id.clone(), tab.clone(), tab.cdp.frames()));
                started = None;
                laid_out = None;
            }
            // A page the person shares fills the space it is shown in, as in any browser.
            if let Some(viewport) = manager.viewport(&key).filter(|wanted| laid_out != Some(*wanted))
                && lay_out(&tab, viewport).await.is_ok()
            {
                laid_out = Some(viewport);
            }
            let size = manager.watchers.size(&key);
            if started.is_none_or(|at| at.differs(size)) {
                sound::keep_shown(&window);
                let _casting = manager.watchers.casting(&key).lock_owned().await;
                match start(&tab, size).await {
                    Ok(()) => started = Some(size),
                    Err(e) => tracing::debug!("the card cannot show the page yet: {e}"),
                }
            }
            let state = tab.state().await.ok();
            manager.look_at_tabs(&key, &id, state.as_ref()).await;
            manager.publish_state(&key, state.as_ref().map(|state| (state, id.as_str())));
            let Some((streamed, tab, events)) = streaming.as_mut() else { continue };
            let until = tokio::time::Instant::now() + STATE_EVERY;
            let send = |mut frame: Value| {
                frame["tab"] = json!(streamed);
                manager.watchers.send(&key, frame);
            };
            let pumped = tokio::select! {
                pumped = pump(&tab.cdp, events, until, send) => pumped,
                // A frame may have been left unacknowledged.
                () = manager.watchers.moved.notified() => Pumped::Lost,
            };
            if pumped == Pumped::Lost {
                let _casting = manager.watchers.casting(&key).lock_owned().await;
                stop(tab).await;
                started = None;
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

#[derive(Debug, PartialEq)]
enum Pumped {
    /// The time was up, or the browser closed.
    Done,
    /// A frame was lost unacknowledged, and the screencast waits for it.
    Lost,
}

/// Hand the screencast's frames to `send` until `until`. Each frame is acknowledged once it is
/// sent, and the next is read only after the browser took the acknowledgement, so frames never
/// pile up behind a slow card: Chromium paints the next one only then.
async fn pump(
    cdp: &Cdp,
    frames: &mut tokio::sync::broadcast::Receiver<Event>,
    until: tokio::time::Instant,
    send: impl Fn(Value),
) -> Pumped {
    loop {
        let event = match tokio::time::timeout_at(until, frames.recv()).await {
            Err(_) | Ok(Err(RecvError::Closed)) => return Pumped::Done,
            Ok(Err(RecvError::Lagged(_))) => return Pumped::Lost,
            Ok(Ok(event)) => event,
        };
        if let Some(frame) = frame(&event.params) {
            send(frame);
        }
        let ack = json!({ "sessionId": event.params["sessionId"] });
        let _ = cdp.call("Page.screencastFrameAck", ack, None).await;
    }
}

async fn start(tab: &page::Tab, size: Size) -> Result<(), super::tools::Fail> {
    let params = json!({ "format": "jpeg", "quality": 70, "maxWidth": size.width, "maxHeight": size.height, "everyNthFrame": 1 });
    tab.cdp.call("Page.startScreencast", params, None).await.map(|_| ())
}

async fn lay_out(tab: &page::Tab, size: Viewport) -> Result<(), super::tools::Fail> {
    // A scale of 0 keeps the screen's own.
    let params = json!({ "width": size.width, "height": size.height, "deviceScaleFactor": 0, "mobile": false });
    tab.cdp.call("Emulation.setDeviceMetricsOverride", params, None).await.map(|_| ())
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
        let first = watchers.add(&key, Channel::new(|_| Ok(())), None);
        let second = watchers.add(&key, Channel::new(|_| Ok(())), None);
        watchers.end(&key, first);
        assert_eq!(watchers.map().get(&key).map(|watch| watch.generation), Some(second));
        watchers.end(&key, second);
        assert!(watchers.map().is_empty());
    }

    /// A session whose wire records what was sent, with ids counting from 1.
    fn session() -> (Arc<Cdp>, Arc<Mutex<Vec<Value>>>) {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let log = sent.clone();
        let next = Arc::new(std::sync::atomic::AtomicI32::new(1));
        let cdp = Cdp::new(
            Arc::new(move |bytes| {
                log.lock().unwrap().push(serde_json::from_slice(&bytes).unwrap());
                Ok(())
            }),
            Arc::new(move || Some(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))),
        );
        (cdp, sent)
    }

    fn screencast_frame(cdp: &Cdp, n: i64) {
        let frame = json!({ "method": "Page.screencastFrame", "params": { "data": format!("frame-{n}"), "sessionId": n, "metadata": {} } });
        cdp.deliver(frame.to_string().as_bytes());
    }

    async fn settle() {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    #[tokio::test]
    async fn a_frame_waits_until_the_last_one_is_acknowledged() {
        let (cdp, sent) = session();
        let mut frames = cdp.frames();
        screencast_frame(&cdp, 1);
        screencast_frame(&cdp, 2);
        let forwarded = Arc::new(Mutex::new(Vec::new()));
        let pumping = {
            let (cdp, forwarded) = (cdp.clone(), forwarded.clone());
            tokio::spawn(async move {
                let until = tokio::time::Instant::now() + Duration::from_secs(2);
                pump(&cdp, &mut frames, until, |frame| forwarded.lock().unwrap().push(frame["jpeg"].clone())).await
            })
        };
        settle().await;
        assert_eq!(*forwarded.lock().unwrap(), [json!("frame-1")], "the second waits for the first ack");
        let ack = sent.lock().unwrap()[0].clone();
        assert_eq!((ack["method"].as_str(), ack["params"]["sessionId"].as_i64()), (Some("Page.screencastFrameAck"), Some(1)));
        cdp.deliver(json!({ "id": ack["id"], "result": {} }).to_string().as_bytes());
        settle().await;
        assert_eq!(*forwarded.lock().unwrap(), [json!("frame-1"), json!("frame-2")]);
        pumping.abort();
    }

    #[tokio::test]
    async fn a_lost_frame_is_reported_so_the_screencast_restarts() {
        let (cdp, _) = session();
        let mut frames = cdp.frames();
        for n in 0..32 {
            screencast_frame(&cdp, n);
        }
        let until = tokio::time::Instant::now() + Duration::from_secs(1);
        assert_eq!(pump(&cdp, &mut frames, until, |_| {}).await, Pumped::Lost);
    }

    #[test]
    fn the_screencast_stops_only_when_the_last_watch_ends() {
        let watchers = Watchers::default();
        let key = Key { agent_id: "agent".into(), topic_id: "topic".into() };
        let first = watchers.add(&key, Channel::new(|_| Ok(())), None);
        let second = watchers.add(&key, Channel::new(|_| Ok(())), None);
        watchers.end(&key, first);
        assert!(watchers.watched(&key), "the card that replaced it still streams");
        watchers.end(&key, second);
        assert!(!watchers.watched(&key));
    }

    #[test]
    fn the_card_sizes_the_picture_within_bounds() {
        let watchers = Watchers::default();
        let key = Key { agent_id: "agent".into(), topic_id: "topic".into() };
        let watch = watchers.add(&key, Channel::new(|_| Ok(())), Some(Size::new(1400.4, 896.0)));
        assert_eq!(watchers.size(&key), Size { width: 1400, height: 896 });
        watchers.resize(&key, watch + 1, Size::new(800.0, 500.0));
        assert_eq!(watchers.size(&key).width, 1400, "another watch's size is ignored");
        watchers.resize(&key, watch, Size::new(9000.0, 10.0));
        assert_eq!(watchers.size(&key), Size { width: 2560, height: 200 });
        assert!(!Size::new(1000.0, 640.0).differs(Size::new(1040.0, 660.0)), "a small change keeps the stream");
        assert!(Size::new(1000.0, 640.0).differs(Size::new(1800.0, 1150.0)));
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
