//! When a page has settled: it has loaded, the network has gone quiet and the page has stopped
//! changing. Read from the browser's own events instead of guessed.
//!
//! [`Activity`] follows the events of one tab and is tested without a browser.

use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

use serde_json::Value;

use super::cdp::Event;

/// The network counts as quiet after this long without a request starting or ending.
pub const NETWORK_QUIET: Duration = Duration::from_millis(500);
/// The page counts as still after this long without a change.
pub const PAGE_STILL: Duration = Duration::from_millis(300);

/// Requests that stay open as long as the page does, and so never end.
const LONG_LIVED: &[&str] = &["WebSocket", "EventSource"];

/// What one tab's page is doing, from its events.
#[derive(Debug)]
pub struct Activity {
    main_frame: Option<String>,
    /// The main frame's current document.
    pub loader: Option<String>,
    /// The current document has fired `load`.
    pub loaded: bool,
    /// Chromium's request ids are unique across the page's processes, and a frame's document
    /// request starts in the page's session and ends in the frame's.
    inflight: HashSet<String>,
    last_network: Instant,
    /// Out-of-process frames: session → (target id, url).
    pub frames: HashMap<String, (String, String)>,
}

impl Activity {
    pub fn new(now: Instant) -> Self {
        Self {
            main_frame: None,
            loader: None,
            loaded: false,
            inflight: HashSet::new(),
            last_network: now,
            frames: HashMap::new(),
        }
    }

    pub fn on_event(&mut self, event: &Event, now: Instant) {
        let params = &event.params;
        let page = event.session.is_none();
        match event.method.as_str() {
            "Network.requestWillBeSent" => {
                let kind = params["type"].as_str().unwrap_or("");
                if let Some(id) = params["requestId"].as_str()
                    && !LONG_LIVED.contains(&kind)
                {
                    self.inflight.insert(id.to_string());
                    self.last_network = now;
                }
            }
            "Network.loadingFinished" | "Network.loadingFailed" => {
                if let Some(id) = params["requestId"].as_str() {
                    self.inflight.remove(id);
                    self.last_network = now;
                }
            }
            "Network.webSocketCreated" => {
                if let Some(id) = params["requestId"].as_str() {
                    self.inflight.remove(id);
                }
            }
            "Page.frameNavigated" if page && params["frame"]["parentId"].is_null() => {
                let frame = &params["frame"];
                self.main_frame = frame["id"].as_str().map(str::to_string);
                let loader = frame["loaderId"].as_str().map(str::to_string);
                if loader != self.loader {
                    self.loader = loader;
                    self.loaded = false;
                }
            }
            "Page.lifecycleEvent" if page && params["name"] == "load" => {
                let main = self.main_frame.is_none() || params["frameId"].as_str() == self.main_frame.as_deref();
                let current = params["loaderId"].as_str() == self.loader.as_deref() || self.loader.is_none();
                if main && current {
                    self.loaded = true;
                }
            }
            "Page.loadEventFired" if page => self.loaded = true,
            "Target.attachedToTarget" if params["targetInfo"]["type"] == "iframe" => {
                if let Some(session) = params["sessionId"].as_str() {
                    let info = &params["targetInfo"];
                    self.frames.insert(
                        session.to_string(),
                        (
                            info["targetId"].as_str().unwrap_or("").to_string(),
                            info["url"].as_str().unwrap_or("").to_string(),
                        ),
                    );
                }
            }
            "Target.targetInfoChanged" => {
                let info = &params["targetInfo"];
                if let Some(frame) = self.frames.values_mut().find(|(target, _)| info["targetId"].as_str() == Some(target)) {
                    frame.1 = info["url"].as_str().unwrap_or("").to_string();
                }
            }
            "Target.detachedFromTarget" => {
                if let Some(session) = params["sessionId"].as_str() {
                    self.frames.remove(session);
                }
            }
            _ => {}
        }
    }

    pub fn network_quiet(&self, now: Instant) -> bool {
        self.inflight.is_empty() && now.saturating_duration_since(self.last_network) >= NETWORK_QUIET
    }
}

/// Follows how often a page has changed, and since when it has not.
#[derive(Debug, Default)]
pub struct Stillness {
    seen: Option<(String, u64)>,
    since: Option<Instant>,
}

impl Stillness {
    /// Record the page's document and change count; answers whether it has been still for
    /// [`PAGE_STILL`].
    pub fn look(&mut self, doc: &str, changes: u64, now: Instant) -> bool {
        let seen = Some((doc.to_string(), changes));
        if self.seen != seen {
            self.seen = seen;
            self.since = Some(now);
        }
        self.since.is_some_and(|since| now.saturating_duration_since(since) >= PAGE_STILL)
    }
}

/// The origin of an address, `scheme://host[:port]`.
pub fn origin(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    match url.origin() {
        url::Origin::Tuple(..) => Some(url.origin().ascii_serialization()),
        url::Origin::Opaque(_) => None,
    }
}

pub fn value_str(value: &Value) -> String {
    value.as_str().unwrap_or("").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn page(method: &str, params: Value) -> Event {
        Event {
            session: None,
            method: method.into(),
            params,
        }
    }

    #[test]
    fn the_network_is_quiet_once_requests_end_and_time_passes() {
        let start = Instant::now();
        let mut activity = Activity::new(start);
        activity.on_event(&page("Network.requestWillBeSent", json!({ "requestId": "1", "type": "Fetch" })), start);
        assert!(!activity.network_quiet(start + Duration::from_secs(5)), "a request is in flight");
        activity.on_event(&page("Network.loadingFinished", json!({ "requestId": "1" })), start + Duration::from_secs(1));
        assert!(!activity.network_quiet(start + Duration::from_millis(1200)));
        assert!(activity.network_quiet(start + Duration::from_millis(1500)));
    }

    #[test]
    fn a_web_socket_never_holds_the_page_up() {
        let start = Instant::now();
        let mut activity = Activity::new(start);
        activity.on_event(&page("Network.requestWillBeSent", json!({ "requestId": "ws", "type": "WebSocket" })), start);
        activity.on_event(&page("Network.requestWillBeSent", json!({ "requestId": "ev", "type": "EventSource" })), start);
        assert!(activity.network_quiet(start + NETWORK_QUIET));
    }

    #[test]
    fn a_frames_document_request_may_end_in_the_frames_own_session() {
        let start = Instant::now();
        let mut activity = Activity::new(start);
        let loader = "A1B2C3";
        activity.on_event(&page("Network.requestWillBeSent", json!({ "requestId": loader, "type": "Document" })), start);
        let frame = Event {
            session: Some("f".into()),
            method: "Network.loadingFinished".into(),
            params: json!({ "requestId": loader }),
        };
        activity.on_event(&frame, start);
        assert!(activity.network_quiet(start + NETWORK_QUIET));
    }

    #[test]
    fn a_new_document_is_loaded_only_after_its_own_load() {
        let start = Instant::now();
        let mut activity = Activity::new(start);
        let navigated = |loader: &str| page("Page.frameNavigated", json!({ "frame": { "id": "main", "loaderId": loader } }));
        activity.on_event(&navigated("L1"), start);
        activity.on_event(&page("Page.lifecycleEvent", json!({ "frameId": "main", "loaderId": "L1", "name": "load" })), start);
        assert!(activity.loaded);
        activity.on_event(&navigated("L2"), start);
        assert!(!activity.loaded);
        activity.on_event(&page("Page.lifecycleEvent", json!({ "frameId": "main", "loaderId": "L1", "name": "load" })), start);
        assert!(!activity.loaded, "the old document's load does not count");
        activity.on_event(&page("Page.lifecycleEvent", json!({ "frameId": "child", "loaderId": "L2", "name": "load" })), start);
        assert!(!activity.loaded, "a frame's load does not count");
        activity.on_event(&page("Page.lifecycleEvent", json!({ "frameId": "main", "loaderId": "L2", "name": "load" })), start);
        assert!(activity.loaded);
    }

    #[test]
    fn frames_come_and_go_with_their_sessions() {
        let start = Instant::now();
        let mut activity = Activity::new(start);
        activity.on_event(
            &page(
                "Target.attachedToTarget",
                json!({ "sessionId": "s1", "targetInfo": { "type": "iframe", "targetId": "T1", "url": "" } }),
            ),
            start,
        );
        activity.on_event(
            &page("Target.targetInfoChanged", json!({ "targetInfo": { "targetId": "T1", "url": "http://localhost:8788/inner" } })),
            start,
        );
        assert_eq!(activity.frames["s1"].1, "http://localhost:8788/inner");
        activity.on_event(&page("Target.detachedFromTarget", json!({ "sessionId": "s1" })), start);
        assert!(activity.frames.is_empty());
    }

    #[test]
    fn a_page_is_still_after_a_while_without_changes() {
        let start = Instant::now();
        let mut still = Stillness::default();
        assert!(!still.look("d", 1, start));
        assert!(!still.look("d", 2, start + Duration::from_millis(200)));
        assert!(!still.look("d", 2, start + Duration::from_millis(400)));
        assert!(still.look("d", 2, start + Duration::from_millis(500)));
        assert!(!still.look("other", 2, start + Duration::from_millis(600)), "a new document starts over");
    }

    #[test]
    fn origins() {
        assert_eq!(origin("http://localhost:8788/inner").as_deref(), Some("http://localhost:8788"));
        assert_eq!(origin("about:blank"), None);
    }
}
