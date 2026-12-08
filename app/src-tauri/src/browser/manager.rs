//! The open browsers of the running app: their windows, their limits, and what each tool does.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use base64::Engine as _;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, webview::NewWindowResponse};

use super::{
    Browser, Hold, Key, Registry, Tab, downloads, guard, live::Watchers, page, picture, sound,
    tools::{self, Blob, Done, Fail, Go, PageState, TabsAction, WaitFor},
};
use crate::{desktop::safe_filename, engine::Engine};

const HOUSEKEEPING: Duration = Duration::from_secs(30);
/// Profiles of deleted agents are looked for every this many housekeeping rounds.
const PROFILE_SWEEP_EVERY: u32 = 10;
/// How long an action is given before what is on the page is reported.
const ACT_SETTLE: Duration = Duration::from_secs(3);
/// How long an address change inside one document is given.
const SAME_DOCUMENT: Duration = Duration::from_millis(1500);

pub struct BrowserManager {
    pub(super) app: AppHandle,
    engine: Engine,
    registry: Mutex<Registry>,
    /// One tool call at a time per conversation.
    turns: Mutex<HashMap<Key, Arc<tokio::sync::Mutex<()>>>>,
    pub watchers: Watchers,
    pub(super) staging: downloads::Staging,
    pub driver: String,
}

impl BrowserManager {
    pub fn new(app: AppHandle, engine: Engine) -> Arc<Self> {
        Arc::new(Self {
            app,
            engine,
            registry: Default::default(),
            turns: Default::default(),
            watchers: Default::default(),
            staging: Default::default(),
            driver: page::driver_name(),
        })
    }

    pub(super) fn registry(&self) -> std::sync::MutexGuard<'_, Registry> {
        self.registry.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn runtime_dir(&self) -> PathBuf {
        self.engine.settings().workspace.join(".runtime")
    }

    fn profiles_dir(&self) -> PathBuf {
        self.runtime_dir().join("browser")
    }

    pub(super) fn downloads_dir(&self, key: &Key) -> PathBuf {
        self.runtime_dir().join("browser-downloads").join(safe_filename(&key.topic_id))
    }

    /// Close idle browsers, and drop what is kept for agents that no longer exist.
    pub fn start_housekeeping(self: &Arc<Self>) {
        // Downloads nobody collected before the app closed.
        let _ = std::fs::remove_dir_all(self.runtime_dir().join("browser-downloads"));
        let manager = self.clone();
        tauri::async_runtime::spawn(async move {
            let mut round = 0u32;
            loop {
                tokio::time::sleep(HOUSEKEEPING).await;
                let expired = manager.registry().expired(Instant::now());
                for key in expired {
                    manager.close(&key);
                }
                // The first round after start is late enough for the engine to be serving.
                if round.is_multiple_of(PROFILE_SWEEP_EVERY) {
                    manager.sweep_profiles().await;
                }
                round = round.wrapping_add(1);
            }
        });
    }

    async fn sweep_profiles(&self) {
        let Some(agents) = self.engine.agent_ids().await else { return };
        // The addon can be removed from web access or by the agent itself, where no window
        // forgets its sign-ins.
        let Some(with_browser) = self.engine.browser_agent_ids().await else { return };
        for agent in agents.iter().filter(|id| !with_browser.contains(id)) {
            if self.profiles_dir().join(safe_filename(agent)).exists()
                && let Err(e) = self.forget_signins(agent).await
            {
                tracing::warn!("could not remove the sign-ins of an agent without a browser: {}", e.message);
            }
        }
        let kept: Vec<String> = agents.iter().map(|id| safe_filename(id)).collect();
        let Ok(entries) = std::fs::read_dir(self.profiles_dir()) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !kept.contains(&name)
                && let Err(e) = std::fs::remove_dir_all(entry.path())
            {
                tracing::warn!("could not remove the browser profile of a deleted agent: {e}");
            }
        }
    }

    /// The window of the conversation's current tab, with the tab's id. A browser whose window
    /// is gone is forgotten; one whose first window is still being made is left alone.
    pub fn current_window(&self, key: &Key) -> Option<(WebviewWindow, String)> {
        let tab = self.registry().get(key).map(|browser| browser.current().clone())?;
        match self.app.get_webview_window(&tab.label) {
            Some(window) => Some((window, tab.id)),
            None => {
                if tab.built {
                    self.close(key);
                }
                None
            }
        }
    }

    /// Record a finished window, or destroy it when its browser closed while it was being made.
    fn keep(&self, key: &Key, window: &WebviewWindow) -> bool {
        let kept = self.registry().built(key, window.label());
        if kept {
            self.apply_sound(key);
        } else {
            let _ = window.destroy();
        }
        kept
    }

    /// Silence or sound every tab of the browser, as it should be now.
    pub(super) fn apply_sound(&self, key: &Key) {
        let Some((muted, tabs)) = self.registry().get(key).map(|b| (b.muted(), b.tabs.clone())) else { return };
        for window in self.windows(&tabs) {
            sound::set_muted(&window, muted);
        }
    }

    pub fn set_muted(&self, key: &Key, muted: bool) {
        if let Some(browser) = self.registry().get_mut(key) {
            browser.set_muted(muted);
        }
        self.apply_sound(key);
    }

    fn windows<'a>(&'a self, tabs: &'a [Tab]) -> impl Iterator<Item = WebviewWindow> + 'a {
        tabs.iter().filter_map(|tab| self.app.get_webview_window(&tab.label))
    }

    fn destroy(&self, key: &Key, browser: &Browser) {
        for window in self.windows(&browser.tabs) {
            let _ = window.destroy();
        }
        self.staging.forget(&browser.tabs);
        let _ = std::fs::remove_dir_all(self.downloads_dir(key));
        self.watchers.closed(key);
    }

    pub fn close(&self, key: &Key) {
        let browser = self.registry().remove(key);
        if let Some(browser) = browser {
            self.destroy(key, &browser);
        }
    }

    pub fn close_all(&self) {
        let keys = self.registry().keys();
        for key in keys {
            self.close(&key);
        }
    }

    /// Close the agent's browsers and delete what its pages kept, so it is signed out
    /// everywhere. Answers how many browsers were open.
    pub async fn forget_signins(&self, agent_id: &str) -> Result<usize, Fail> {
        let keys: Vec<Key> = self.registry().keys().into_iter().filter(|key| key.agent_id == agent_id).collect();
        for key in &keys {
            self.close(key);
        }
        #[cfg(target_os = "macos")]
        if let Err(e) = self.app.remove_data_store(data_store(agent_id)).await {
            tracing::warn!("could not remove the agent's browser data store: {e}");
        }
        let profile = self.profiles_dir().join(safe_filename(agent_id));
        // The webview's process holds the folder for a moment after its last window closes.
        let mut attempts = 0;
        loop {
            match tokio::fs::remove_dir_all(&profile).await {
                Ok(()) => return Ok(keys.len()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(keys.len()),
                Err(e) if attempts >= 20 => {
                    return Err(Fail::new("unsupported", format!("the sign-ins could not be removed: {e}")));
                }
                Err(_) => {
                    attempts += 1;
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
            }
        }
    }

    fn build(self: &Arc<Self>, key: &Key, label: &str, url: Url) -> Result<WebviewWindow, Fail> {
        let new_tabs = Arc::downgrade(self);
        let tab_key = key.clone();
        let builder = WebviewWindowBuilder::new(&self.app, label, WebviewUrl::External(url))
            .title("Vizier browser")
            .inner_size(1000.0, 640.0)
            .visible(false)
            .focused(false)
            .skip_taskbar(true)
            .disable_drag_drop_handler()
            .data_directory(self.profiles_dir().join(safe_filename(&key.agent_id)))
            .initialization_script(page::driver_script(&self.driver))
            .on_navigation(guard::may_navigate)
            .on_new_window(move |url, _features| {
                if let Some(manager) = new_tabs.upgrade() {
                    let key = tab_key.clone();
                    // Building a window inside the webview's own callback would deadlock it.
                    tauri::async_runtime::spawn(async move { manager.page_opened_tab(&key, url) });
                }
                NewWindowResponse::Deny
            })
            .on_download(downloads::handler(Arc::downgrade(self), key.clone()));
        #[cfg(target_os = "macos")]
        let builder = builder.data_store_identifier(data_store(&key.agent_id));
        builder.build().map_err(|e| Fail::new("unsupported", format!("no browser window: {e}")))
    }

    /// A link or script of the page asked for a new window: it becomes a tab.
    fn page_opened_tab(self: &Arc<Self>, key: &Key, url: Url) {
        if !guard::may_navigate(&url) {
            return;
        }
        let previous = self.current_window(key).map(|(window, _)| window);
        let added = self.registry().add_tab(key);
        let tab = match added {
            Ok(tab) => tab,
            Err(e) => {
                tracing::info!("a page's new window was not opened: {e}");
                return;
            }
        };
        match self.build(key, &tab.label, url) {
            Ok(window) => {
                if !self.keep(key, &window) {
                    return;
                }
                let driving = self.registry().get(key).is_some_and(|browser| browser.hold == Hold::Driving);
                if driving {
                    let _ = window.set_skip_taskbar(false);
                    let _ = window.show();
                    let _ = window.set_focus();
                    if let Some(previous) = previous {
                        let _ = previous.hide();
                    }
                }
            }
            Err(e) => {
                tracing::warn!("could not open a page's new window: {e}");
                let _ = self.registry().close_tab(key, &tab.id);
            }
        }
    }

    pub fn publish_state(&self, key: &Key, page: Option<(&PageState, &str)>) {
        let Some((state, tabs, muted)) = self.registry().get(key).map(|b| (b.state(), b.tabs.len(), b.muted())) else {
            return;
        };
        let page = page.map(|(page, tab)| tools::page_json(page, tab));
        self.watchers.state(key, json!({ "kind": "state", "state": state, "page": page, "tabs": tabs, "muted": muted }));
    }

    /// `{ open, state, page, tabs, muted }` of the conversation's browser.
    pub async fn status(&self, key: &Key) -> Value {
        let Some((window, tab)) = self.current_window(key) else {
            return json!({ "open": false });
        };
        let page = page::state(&window, &self.driver).await.ok().map(|page| tools::page_json(&page, &tab));
        match self.registry().get(key) {
            Some(browser) => json!({
                "open": true,
                "state": browser.state(),
                "page": page,
                "tabs": browser.tabs.len(),
                "muted": browser.muted(),
            }),
            None => json!({ "open": false }),
        }
    }

    /// Run one browser tool.
    pub async fn call(self: &Arc<Self>, key: &Key, tool: &str, args: &Value, call_id: &str) -> Result<Done, Fail> {
        let turn = self
            .turns
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(key.clone())
            .or_default()
            .clone();
        let _turn = turn.lock().await;
        {
            let mut registry = self.registry();
            if let Some(browser) = registry.get_mut(key) {
                if browser.hold == Hold::Driving {
                    return Err(Fail::new("refused", "the person is using the browser; wait until they hand it back"));
                }
                // The agent carried on, so it is no longer waiting for the person.
                browser.hold = Hold::None;
            }
            registry.begin_call(key, Instant::now());
        }
        let result = self.run(key, tool, args, call_id).await;
        self.registry().end_call(key, Instant::now());
        let mut done = result?;
        self.hand_over_downloads(key, tool, &mut done);
        Ok(done)
    }

    async fn run(self: &Arc<Self>, key: &Key, tool: &str, args: &Value, call_id: &str) -> Result<Done, Fail> {
        match tool {
            "open" => self.open(key, tools::input(args)?).await,
            "go" => self.go(key, tools::input(args)?).await,
            "read" => self.read(key, tools::input(args)?).await,
            "act" => self.act(key, args, call_id).await,
            "wait" => self.wait(key, tools::input(args)?).await,
            "screenshot" => self.screenshot(key, tools::input(args)?).await,
            "tabs" => self.tabs(key, tools::input(args)?).await,
            "ask_person" => self.ask_person(key).await,
            "close" => {
                self.close(key);
                Ok(Done {
                    result: json!({ "closed": true }),
                    blobs: vec![],
                })
            }
            _ => Err(Fail::new("unsupported", format!("there is no browser tool called {tool}"))),
        }
    }

    fn window(&self, key: &Key) -> Result<(WebviewWindow, String), Fail> {
        self.current_window(key).ok_or_else(Fail::no_browser)
    }

    /// Keep a picture of the page on the result. A page that cannot be drawn still has its text,
    /// so a failure here is not the call's.
    async fn keep_picture(&self, window: &WebviewWindow, done: &mut Done) {
        match picture::take(window, picture::Format::Png).await {
            Ok(picture) => {
                let name = tools::picture_name();
                done.result["picture"] = json!(name);
                done.blobs.push(blob(name, picture, false));
            }
            Err(e) => tracing::warn!("{e}"),
        }
    }

    async fn open(self: &Arc<Self>, key: &Key, args: tools::OpenArgs) -> Result<Done, Fail> {
        let url = tools::address(&args.url)?;
        let unreachable = || Fail::new("unreachable", format!("{url} could not be loaded"));
        let (window, tab, new_tab, before) = match self.current_window(key) {
            None => {
                let (label, evicted) = {
                    let mut registry = self.registry();
                    let opened = registry.open(key, Instant::now())?;
                    registry.begin_call(key, Instant::now());
                    opened
                };
                if let Some((other, browser)) = evicted {
                    self.destroy(&other, &browser);
                }
                let window = self.build(key, &label, url.clone()).inspect_err(|_| self.close(key))?;
                if !self.keep(key, &window) {
                    return Err(Fail::no_browser());
                }
                (window, "t1".to_string(), None, None)
            }
            Some(_) if args.new_tab => {
                let tab = self.registry().add_tab(key)?;
                let window = self.build(key, &tab.label, url.clone()).inspect_err(|_| {
                    let _ = self.registry().close_tab(key, &tab.id);
                })?;
                if !self.keep(key, &window) {
                    return Err(Fail::no_browser());
                }
                (window, tab.id.clone(), Some(tab.id), None)
            }
            Some((window, tab)) => {
                let before = page::state(&window, &self.driver).await.ok().map(|page| page.doc);
                window.navigate(url.clone()).map_err(|e| Fail::new("unreachable", e.to_string()))?;
                (window, tab, None, before)
            }
        };
        let page = page::loaded(&window, &self.driver, before.as_deref(), SAME_DOCUMENT)
            .await
            .ok_or_else(unreachable)?;
        if page.failed_to_load() {
            return Err(unreachable());
        }
        let mut done = Done {
            result: tools::report(tools::page_json(&page, &tab), true, true, new_tab.as_deref()),
            blobs: vec![],
        };
        self.keep_picture(&window, &mut done).await;
        Ok(done)
    }

    async fn go(&self, key: &Key, args: tools::GoArgs) -> Result<Done, Fail> {
        let (window, tab) = self.window(key)?;
        let before = page::state(&window, &self.driver).await?;
        let moved = match args.to {
            Go::Back => window.eval("history.back()"),
            Go::Forward => window.eval("history.forward()"),
            Go::Reload => window.reload(),
        };
        moved.map_err(|e| Fail::new("unsupported", e.to_string()))?;
        let page = page::loaded(&window, &self.driver, Some(&before.doc), SAME_DOCUMENT)
            .await
            .ok_or_else(|| Fail::new("unreachable", "the page did not load"))?;
        if page.failed_to_load() {
            return Err(Fail::new("unreachable", "the page could not be loaded"));
        }
        let navigated = page.doc != before.doc || page.url != before.url;
        let mut done = Done {
            result: tools::report(tools::page_json(&page, &tab), navigated, navigated, None),
            blobs: vec![],
        };
        self.keep_picture(&window, &mut done).await;
        Ok(done)
    }

    async fn read(&self, key: &Key, args: tools::ReadArgs) -> Result<Done, Fail> {
        let (window, tab) = self.window(key)?;
        let from = self.registry().get(key).map(|browser| browser.next_ref).ok_or_else(Fail::no_browser)?;
        let mut snapshot: Value =
            page::call(&window, &self.driver, "snapshot", Some(&args.driver_options(from))).await?;
        if let (Some(next), Some(browser)) = (snapshot["next"].as_u64(), self.registry().get_mut(key)) {
            browser.next_ref = next;
        }
        let page = page::state(&window, &self.driver).await?;
        let mut result = tools::report(tools::page_json(&page, &tab), false, false, None);
        for field in ["page_content", "elements", "truncated"] {
            if let Some(value) = snapshot.get_mut(field) {
                result[field] = value.take();
            }
        }
        Ok(Done { result, blobs: vec![] })
    }

    async fn act(&self, key: &Key, args: &Value, call_id: &str) -> Result<Done, Fail> {
        let (window, tab) = self.window(key)?;
        let action = args
            .get("action")
            .and_then(Value::as_str)
            .ok_or_else(|| Fail::new("unsupported", "bad input: act needs an action"))?;
        let before = page::state(&window, &self.driver).await?;
        let acted: Value = page::call(&window, &self.driver, "act", Some(args)).await?;
        self.watchers.action(key, call_id, action, &acted["target"]);

        let settled = page::settle(&window, &self.driver, ACT_SETTLE).await.0;
        // A tab the action opened may still be on its way.
        let waiting = tokio::time::Instant::now();
        while self.registry().get(key).is_some_and(Browser::is_building) && waiting.elapsed() < ACT_SETTLE {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        // The action may have opened a new tab, or moved this one to another document.
        let (window, now_tab) = self.window(key)?;
        let new_tab = (now_tab != tab).then(|| now_tab.clone());
        let after = if new_tab.is_some() {
            page::loaded(&window, &self.driver, None, SAME_DOCUMENT).await
        } else if settled.as_ref().is_none_or(|page| page.doc != before.doc && page.ready != "complete") {
            page::loaded(&window, &self.driver, Some(&before.doc), Duration::ZERO).await
        } else {
            settled
        };
        let after = after.ok_or_else(|| Fail::new("timeout", "the page did not answer after the action"))?;

        let navigated = new_tab.is_some() || after.doc != before.doc || after.url != before.url;
        let changed = navigated
            || acted["changed"].as_bool().unwrap_or(false)
            || after.mutations != before.mutations
            || after.title != before.title
            || after.x != before.x
            || after.y != before.y;
        let mut done = Done {
            result: tools::report(tools::page_json(&after, &now_tab), changed, navigated, new_tab.as_deref()),
            blobs: vec![],
        };
        if navigated {
            self.keep_picture(&window, &mut done).await;
        }
        Ok(done)
    }

    async fn wait(&self, key: &Key, args: tools::WaitArgs) -> Result<Done, Fail> {
        let (window, tab) = self.window(key)?;
        let limit = args.timeout();
        let start = tokio::time::Instant::now();
        let timed_out = || Fail::new("timeout", format!("still waiting after {} ms", limit.as_millis()));
        let wanted = match args.wanted {
            WaitFor::Element | WaitFor::Text => {
                let value = args
                    .value
                    .as_deref()
                    .ok_or_else(|| Fail::new("unsupported", "bad input: this wait needs a value"))?;
                Some(if args.wanted == WaitFor::Text {
                    json!({ "text": value })
                } else {
                    json!({ "element": value })
                })
            }
            _ => None,
        };
        // A quick download is already on the result of the click that started it.
        let handed = match args.wanted {
            WaitFor::Download => self.registry().get(key).map(|b| b.handed.clone()).unwrap_or_default(),
            _ => vec![],
        };
        if args.wanted == WaitFor::Settle {
            if !page::settle(&window, &self.driver, limit).await.1 {
                return Err(timed_out());
            }
        } else {
            let before = page::state(&window, &self.driver).await.ok();
            loop {
                let there = match args.wanted {
                    WaitFor::Download => {
                        !handed.is_empty() || self.registry().get(key).is_some_and(|b| !b.downloads.is_empty())
                    }
                    WaitFor::Navigation => page::state(&window, &self.driver).await.is_ok_and(|page| {
                        page.ready == "complete"
                            && before.as_ref().is_none_or(|b| b.doc != page.doc || b.url != page.url)
                    }),
                    _ => match page::call::<bool>(&window, &self.driver, "has", wanted.as_ref()).await {
                        Ok(there) => there,
                        // A bad selector never appears; say so at once.
                        Err(e) if e.code == "no_element" => return Err(e),
                        Err(_) => false,
                    },
                };
                if there {
                    break;
                }
                if start.elapsed() >= limit {
                    return Err(timed_out());
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
        let page = page::state(&window, &self.driver).await?;
        let mut result = tools::report(tools::page_json(&page, &tab), false, false, None);
        result["waited_ms"] = json!(start.elapsed().as_millis() as u64);
        if !handed.is_empty() {
            result["downloads"] = json!(handed);
        }
        Ok(Done { result, blobs: vec![] })
    }

    async fn screenshot(&self, key: &Key, args: tools::ScreenshotArgs) -> Result<Done, Fail> {
        let (window, tab) = self.window(key)?;
        let page = page::state(&window, &self.driver).await?;
        let picture = picture::take(&window, picture::Format::Png).await?;
        let name = tools::picture_name();
        let mut result = tools::report(tools::page_json(&page, &tab), false, false, None);
        result["picture"] = json!(name);
        Ok(Done {
            result,
            blobs: vec![blob(name, picture, args.see.unwrap_or(true))],
        })
    }

    async fn tabs(&self, key: &Key, args: tools::TabsArgs) -> Result<Done, Fail> {
        self.window(key)?;
        let named = || {
            args.tab
                .as_deref()
                .ok_or_else(|| Fail::new("unsupported", "bad input: say which tab"))
        };
        match args.action {
            TabsAction::List => {}
            TabsAction::Switch => {
                self.registry().switch(key, named()?)?;
            }
            TabsAction::Close => {
                let (closed, last) = self.registry().close_tab(key, named()?)?;
                if let Some(window) = self.app.get_webview_window(&closed.label) {
                    let _ = window.destroy();
                }
                if last {
                    self.watchers.closed(key);
                    return Ok(Done {
                        result: json!({ "tabs": [], "closed": true }),
                        blobs: vec![],
                    });
                }
            }
        }
        let (tabs, current) = {
            let registry = self.registry();
            let browser = registry.get(key).ok_or_else(Fail::no_browser)?;
            (browser.tabs.clone(), browser.current().id.clone())
        };
        let mut listed = vec![];
        let mut here = Value::Null;
        for tab in tabs {
            let state = match self.app.get_webview_window(&tab.label) {
                Some(window) => page::state(&window, &self.driver).await.unwrap_or_default(),
                None => PageState::default(),
            };
            if tab.id == current {
                here = tools::page_json(&state, &tab.id);
            }
            listed.push(json!({ "tab": tab.id, "url": state.url, "title": state.title, "current": tab.id == current }));
        }
        let mut result = tools::report(here, args.action != TabsAction::List, false, None);
        result["tabs"] = json!(listed);
        Ok(Done { result, blobs: vec![] })
    }

    async fn ask_person(&self, key: &Key) -> Result<Done, Fail> {
        let (window, tab) = self.window(key)?;
        let page = page::state(&window, &self.driver).await?;
        if let Some(browser) = self.registry().get_mut(key) {
            browser.hold = Hold::Waiting;
        }
        let mut result = tools::report(tools::page_json(&page, &tab), false, false, None);
        result["status"] = json!("waiting");
        Ok(Done { result, blobs: vec![] })
    }

    /// Put the finished downloads on a result.
    fn hand_over_downloads(&self, key: &Key, tool: &str, done: &mut Done) {
        let finished = self
            .registry()
            .get_mut(key)
            .map(|browser| {
                let finished = std::mem::take(&mut browser.downloads);
                // What a wait itself received is not waited for a second time.
                browser.handed = match tool {
                    "wait" => vec![],
                    _ => finished.iter().map(|download| download.name.clone()).collect(),
                };
                finished
            })
            .unwrap_or_default();
        downloads::hand_over(finished, done);
    }
}

fn blob(name: String, picture: picture::Picture, see: bool) -> Blob {
    Blob {
        name,
        mime: picture.mime.into(),
        base64: base64::engine::general_purpose::STANDARD.encode(&picture.bytes),
        see,
    }
}

/// macOS keeps a webview's data in a named store rather than a folder.
#[cfg(target_os = "macos")]
fn data_store(agent_id: &str) -> [u8; 16] {
    let digest = ring::digest::digest(&ring::digest::SHA256, agent_id.as_bytes());
    let mut id = [0; 16];
    id.copy_from_slice(&digest.as_ref()[..16]);
    id
}
