//! The desktop browser: each conversation's agent gets webview windows of its own, hidden
//! until the person takes over, and driven through Chromium's DevTools protocol inside the
//! process.
//!
//! The bookkeeping here, the tools' input and result shapes ([`tools`]), what a page may not
//! reach ([`guard`]), the page outline ([`outline`]) and when a page has settled ([`settle`])
//! are plain Rust, tested without a webview. The rest is behind the
//! `shell` feature.

pub mod cancel;
pub mod cdp;
pub mod guard;
pub mod outline;
pub mod settle;
pub mod tools;

#[cfg(feature = "shell")]
pub mod commands;
#[cfg(feature = "shell")]
pub mod downloads;
#[cfg(feature = "shell")]
pub mod handoff;
#[cfg(feature = "shell")]
pub mod input;
#[cfg(feature = "shell")]
pub mod live;
#[cfg(feature = "shell")]
pub mod manager;
#[cfg(feature = "shell")]
pub mod page;
#[cfg(feature = "shell")]
pub mod sound;

use std::{
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};

use tools::Fail;

/// Open browsers at once. A further one closes the least recently used idle one.
pub const MAX_BROWSERS: usize = 4;
pub const MAX_TABS: usize = 8;
/// A browser nobody used for this long closes. Sign-ins stay with the agent.
pub const IDLE_LIMIT: Duration = Duration::from_secs(10 * 60);

/// One browser belongs to one conversation of one agent.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key {
    pub agent_id: String,
    pub topic_id: String,
}

/// Whether the person has a say in the browser right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Hold {
    #[default]
    None,
    /// The agent asked the person to take over.
    Waiting,
    /// The person is using the window.
    Driving,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    /// What the agent calls it: `t1`, `t2`, ….
    pub id: String,
    /// The window's label: `browser-<n>`.
    pub label: String,
    /// Its window exists. Making one takes a while, and the card asks about the browser
    /// meanwhile, so a window still on its way must not pass for one that is gone.
    pub built: bool,
}

/// A finished download that no result has handed over yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Debug)]
pub struct Browser {
    pub tabs: Vec<Tab>,
    current: usize,
    pub hold: Hold,
    /// The person turned the sound on while the agent has the browser.
    sound: bool,
    /// The person muted it while driving.
    hushed: bool,
    /// Tool calls in flight.
    calls: u32,
    last_used: Instant,
    /// The number the next element ref gets. Refs are never reused within a browser, so a ref
    /// from an older page can never name an element of a newer one.
    pub next_ref: u64,
    next_tab: u32,
    pub downloads: Vec<Download>,
    /// The downloads the last action's result named, for a wait that comes after them.
    pub handed: Vec<String>,
}

impl Browser {
    pub fn current(&self) -> &Tab {
        &self.tabs[self.current.min(self.tabs.len() - 1)]
    }

    pub fn is_building(&self) -> bool {
        self.tabs.iter().any(|tab| !tab.built)
    }

    /// The agent browses in silence unless the person turns the sound on; a browser the
    /// person drives is heard.
    pub fn muted(&self) -> bool {
        match self.hold {
            Hold::Driving => self.hushed,
            _ => !self.sound,
        }
    }

    /// The person's choice, kept for whoever has the browser now.
    pub fn set_muted(&mut self, muted: bool) {
        match self.hold {
            Hold::Driving => self.hushed = muted,
            _ => self.sound = !muted,
        }
    }

    /// The person takes the browser over.
    pub fn drive(&mut self) {
        self.hold = Hold::Driving;
        self.hushed = false;
    }

    /// The card's state word.
    pub fn state(&self) -> &'static str {
        match self.hold {
            Hold::Driving => "driving",
            Hold::Waiting => "waiting",
            Hold::None if self.calls > 0 => "working",
            Hold::None => "idle",
        }
    }

    fn is_idle(&self) -> bool {
        self.calls == 0 && self.hold == Hold::None
    }
}

#[derive(Default)]
pub struct Registry {
    browsers: HashMap<Key, Browser>,
    windows: u64,
}

impl Registry {
    fn label(&mut self) -> String {
        self.windows += 1;
        format!("{}{}", guard::WINDOW_PREFIX, self.windows)
    }

    pub fn get(&self, key: &Key) -> Option<&Browser> {
        self.browsers.get(key)
    }

    pub fn get_mut(&mut self, key: &Key) -> Option<&mut Browser> {
        self.browsers.get_mut(key)
    }

    pub fn len(&self) -> usize {
        self.browsers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.browsers.is_empty()
    }

    /// Add `key`'s browser with its first tab, closing the least recently used idle one when
    /// there is no room. Answers the new window's label and the browser that made way.
    pub fn open(&mut self, key: &Key, now: Instant) -> Result<(String, Option<(Key, Browser)>), Fail> {
        let mut evicted = None;
        if !self.browsers.contains_key(key) && self.browsers.len() >= MAX_BROWSERS {
            let oldest = self
                .browsers
                .iter()
                .filter(|(_, browser)| browser.is_idle())
                .min_by_key(|(_, browser)| browser.last_used)
                .map(|(key, _)| key.clone());
            let Some(oldest) = oldest else {
                return Err(Fail::new(
                    "limit_reached",
                    format!("{MAX_BROWSERS} browsers are open and all are in use; try again later"),
                ));
            };
            evicted = self.remove(&oldest).map(|browser| (oldest, browser));
        }
        let label = self.label();
        self.browsers.insert(
            key.clone(),
            Browser {
                tabs: vec![Tab {
                    id: "t1".into(),
                    label: label.clone(),
                    built: false,
                }],
                current: 0,
                hold: Hold::None,
                sound: false,
                hushed: false,
                calls: 0,
                last_used: now,
                next_ref: 1,
                next_tab: 2,
                downloads: vec![],
                handed: vec![],
            },
        );
        Ok((label, evicted))
    }

    /// The window labelled `label` exists now, and its tab is the current one. False when the
    /// browser or the tab was closed meanwhile.
    pub fn built(&mut self, key: &Key, label: &str) -> bool {
        let Some(browser) = self.browsers.get_mut(key) else { return false };
        let Some(at) = browser.tabs.iter().position(|tab| tab.label == label) else { return false };
        browser.tabs[at].built = true;
        browser.current = at;
        true
    }

    /// A new tab. It becomes current once its window is built.
    pub fn add_tab(&mut self, key: &Key) -> Result<Tab, Fail> {
        let label = self.label();
        let browser = self.browsers.get_mut(key).ok_or_else(Fail::no_browser)?;
        if browser.tabs.len() >= MAX_TABS {
            return Err(Fail::new("too_many_tabs", format!("a browser holds at most {MAX_TABS} tabs; close one")));
        }
        let tab = Tab {
            id: format!("t{}", browser.next_tab),
            label,
            built: false,
        };
        browser.next_tab += 1;
        browser.tabs.push(tab.clone());
        Ok(tab)
    }

    pub fn switch(&mut self, key: &Key, tab: &str) -> Result<Tab, Fail> {
        let browser = self.browsers.get_mut(key).ok_or_else(Fail::no_browser)?;
        let at = browser
            .tabs
            .iter()
            .position(|t| t.id == tab)
            .ok_or_else(|| Fail::new("no_element", format!("there is no tab {tab}")))?;
        browser.current = at;
        Ok(browser.tabs[at].clone())
    }

    /// Close one tab; answers it, and whether it was the last one (the browser is gone).
    pub fn close_tab(&mut self, key: &Key, tab: &str) -> Result<(Tab, bool), Fail> {
        let browser = self.browsers.get_mut(key).ok_or_else(Fail::no_browser)?;
        let at = browser
            .tabs
            .iter()
            .position(|t| t.id == tab)
            .ok_or_else(|| Fail::new("no_element", format!("there is no tab {tab}")))?;
        let closed = browser.tabs.remove(at);
        if browser.tabs.is_empty() {
            self.browsers.remove(key);
            return Ok((closed, true));
        }
        if browser.current > at || browser.current >= browser.tabs.len() {
            browser.current = browser.current.saturating_sub(1);
        }
        Ok((closed, false))
    }

    pub fn remove(&mut self, key: &Key) -> Option<Browser> {
        self.browsers.remove(key)
    }

    pub fn keys(&self) -> Vec<Key> {
        self.browsers.keys().cloned().collect()
    }

    pub fn key_of_window(&self, label: &str) -> Option<Key> {
        self.browsers
            .iter()
            .find(|(_, browser)| browser.tabs.iter().any(|tab| tab.label == label))
            .map(|(key, _)| key.clone())
    }

    pub fn touch(&mut self, key: &Key, now: Instant) {
        if let Some(browser) = self.browsers.get_mut(key) {
            browser.last_used = now;
        }
    }

    pub fn begin_call(&mut self, key: &Key, now: Instant) {
        if let Some(browser) = self.browsers.get_mut(key) {
            browser.calls += 1;
            browser.last_used = now;
        }
    }

    pub fn end_call(&mut self, key: &Key, now: Instant) {
        if let Some(browser) = self.browsers.get_mut(key) {
            browser.calls = browser.calls.saturating_sub(1);
            browser.last_used = now;
        }
    }

    /// The browsers that have been idle too long.
    pub fn expired(&self, now: Instant) -> Vec<Key> {
        self.browsers
            .iter()
            .filter(|(_, browser)| browser.is_idle() && now.saturating_duration_since(browser.last_used) >= IDLE_LIMIT)
            .map(|(key, _)| key.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(topic: &str) -> Key {
        Key {
            agent_id: "agent".into(),
            topic_id: topic.into(),
        }
    }

    #[test]
    fn the_agent_browses_in_silence_and_the_person_who_drives_hears() {
        let mut registry = Registry::default();
        registry.open(&key("a"), Instant::now()).unwrap();
        let browser = registry.get_mut(&key("a")).unwrap();
        assert!(browser.muted());
        browser.drive();
        assert!(!browser.muted());
        browser.set_muted(true);
        browser.hold = Hold::None;
        assert!(browser.muted());
        browser.set_muted(false);
        browser.drive();
        assert!(!browser.muted(), "taking over again is heard");
        browser.hold = Hold::None;
        assert!(!browser.muted(), "the choice made for the agent stays");
    }

    #[test]
    fn a_conversation_has_one_browser_with_windows_of_its_own() {
        let mut registry = Registry::default();
        let now = Instant::now();
        let (first, evicted) = registry.open(&key("a"), now).unwrap();
        assert!(evicted.is_none());
        assert_eq!(first, "browser-1");
        assert!(guard::is_agent_window(&first));
        let (second, _) = registry.open(&key("b"), now).unwrap();
        assert_eq!(second, "browser-2");
        assert_eq!(registry.key_of_window("browser-2"), Some(key("b")));
        assert_eq!(registry.len(), 2);
    }

    #[test]
    fn the_least_recently_used_idle_browser_makes_way() {
        let mut registry = Registry::default();
        let start = Instant::now();
        for (i, topic) in ["a", "b", "c", "d"].into_iter().enumerate() {
            registry.open(&key(topic), start + Duration::from_secs(i as u64)).unwrap();
        }
        // The oldest is busy, so the next oldest goes.
        registry.begin_call(&key("a"), start);
        let (_, evicted) = registry.open(&key("e"), start + Duration::from_secs(10)).unwrap();
        assert_eq!(evicted.map(|(key, _)| key), Some(key("b")));

        for topic in ["c", "d", "e"] {
            registry.get_mut(&key(topic)).unwrap().hold = Hold::Driving;
        }
        let refused = registry.open(&key("f"), start).unwrap_err();
        assert_eq!(refused.code, "limit_reached");
        assert_eq!(registry.len(), MAX_BROWSERS);
    }

    #[test]
    fn an_unused_browser_expires_after_ten_minutes_unless_the_person_has_it() {
        let mut registry = Registry::default();
        let start = Instant::now();
        for topic in ["idle", "busy", "driving", "waiting"] {
            registry.open(&key(topic), start).unwrap();
        }
        registry.begin_call(&key("busy"), start);
        registry.get_mut(&key("driving")).unwrap().hold = Hold::Driving;
        registry.get_mut(&key("waiting")).unwrap().hold = Hold::Waiting;

        assert!(registry.expired(start + IDLE_LIMIT - Duration::from_secs(1)).is_empty());
        assert_eq!(registry.expired(start + IDLE_LIMIT), [key("idle")]);
        registry.touch(&key("idle"), start + IDLE_LIMIT);
        assert!(registry.expired(start + IDLE_LIMIT).is_empty());
    }

    #[test]
    fn tabs_are_numbered_and_limited() {
        let mut registry = Registry::default();
        let key = key("a");
        registry.open(&key, Instant::now()).unwrap();
        let second = registry.add_tab(&key).unwrap();
        assert_eq!(second.id, "t2");
        // The tab on screen stays current until the new one's window exists.
        assert_eq!(registry.get(&key).unwrap().current().id, "t1");
        assert!(registry.get(&key).unwrap().is_building());
        assert!(registry.built(&key, &second.label));
        assert_eq!(registry.get(&key).unwrap().current().id, "t2");
        registry.switch(&key, "t1").unwrap();
        assert_eq!(registry.get(&key).unwrap().current().id, "t1");
        assert_eq!(registry.switch(&key, "t9").unwrap_err().code, "no_element");

        for _ in registry.get(&key).unwrap().tabs.len()..MAX_TABS {
            registry.add_tab(&key).unwrap();
        }
        assert_eq!(registry.add_tab(&key).unwrap_err().code, "too_many_tabs");

        // Closing keeps a current tab; closing the last one closes the browser.
        let ids: Vec<String> = registry.get(&key).unwrap().tabs.iter().map(|t| t.id.clone()).collect();
        for id in &ids[1..] {
            assert!(!registry.close_tab(&key, id).unwrap().1);
        }
        assert_eq!(registry.get(&key).unwrap().current().id, "t1");
        assert!(registry.close_tab(&key, "t1").unwrap().1);
        assert!(registry.get(&key).is_none());
        // A window finished after its browser closed belongs to nothing.
        assert!(!registry.built(&key, &second.label));
    }
}
