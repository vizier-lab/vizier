//! The open browsers of the running app: their windows, their limits, and what each tool does.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use base64::Engine as _;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, webview::NewWindowResponse};

use super::{
    Browser, Hold, Key, Registry, Tab, Viewport, cancel::{Calls, Cancel}, downloads, guard, input, live::Watchers, page, scroll, sound,
    tools::{self, Blob, Done, Fail, Go, PageState, PersonTab, TabsAction, WaitFor},
};
use crate::{
    accounts::AccountKind,
    desktop::safe_filename,
    engine::Engine,
    sessions::Sessions,
};

const HOUSEKEEPING: Duration = Duration::from_secs(30);
/// Profiles of deleted agents are looked for every this many housekeeping rounds.
const PROFILE_SWEEP_EVERY: u32 = 10;
/// How long the calls under way get to end once the browser is turned off.
const ENDING: Duration = Duration::from_secs(5);
/// How long an action is given before what is on the page is reported.
const ACT_SETTLE: Duration = Duration::from_secs(3);
/// How long an address change inside one document is given.
const SAME_DOCUMENT: Duration = Duration::from_millis(1500);

/// How long a tab that is not on screen gets to say what it shows.
const TAB_LOOK: Duration = Duration::from_millis(200);

pub struct BrowserManager {
    pub(super) app: AppHandle,
    engine: Engine,
    /// The active account: its backend names the profiles and says which agents there are.
    sessions: Arc<Sessions>,
    registry: Mutex<Registry>,
    /// One tool call at a time per conversation.
    turns: Mutex<HashMap<Key, Arc<tokio::sync::Mutex<()>>>>,
    calls: Calls,
    pub watchers: Watchers,
    pub(super) staging: downloads::Staging,
    /// Each window's connection to its page, by window label.
    pages: Mutex<HashMap<String, Arc<page::Tab>>>,
}

impl BrowserManager {
    pub fn new(app: AppHandle, engine: Engine, sessions: Arc<Sessions>) -> Arc<Self> {
        Arc::new(Self {
            app,
            engine,
            sessions,
            registry: Default::default(),
            turns: Default::default(),
            calls: Default::default(),
            watchers: Default::default(),
            staging: Default::default(),
            pages: Default::default(),
        })
    }

    pub(super) fn registry(&self) -> std::sync::MutexGuard<'_, Registry> {
        self.registry.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Scratch space for the active account's browsers: the workspace's for This computer; the
    /// app's cache for a server, whose files never touch the workspace.
    fn runtime_dir(&self) -> PathBuf {
        if self.sessions.active_kind() == Some(AccountKind::Server)
            && let Ok(cache) = self.app.path().app_cache_dir()
        {
            return cache.join("server-runtime");
        }
        self.engine.settings().workspace.join(".runtime")
    }

    /// Chromium's own folder. It makes a profile only directly inside it, so each agent's
    /// sign-ins are a folder there, named for the workspace and the agent.
    fn profiles_dir(&self) -> PathBuf {
        match self.app.path().app_cache_dir() {
            Ok(cache) => cache.join("cef"),
            Err(e) => {
                tracing::warn!("no cache folder for the browser's sign-ins: {e}");
                self.runtime_dir().join("browser")
            }
        }
    }

    /// Where the WebKit build kept each agent's data store on macOS. Nowhere else had one.
    fn webkit_stores(&self) -> Option<PathBuf> {
        if !cfg!(target_os = "macos") {
            return None;
        }
        let identifier = &self.app.config().identifier;
        dirs::home_dir().map(|home| home.join("Library/WebKit").join(identifier).join("WebsiteDataStore"))
    }

    /// A short stable name for the active account (a workspace, or a person on a server), so
    /// two accounts' agents never share sign-ins.
    fn account_key(&self) -> String {
        self.sessions.backend().browser_profile_key()
    }

    fn profile_dir(&self, agent_id: &str) -> PathBuf {
        self.profiles_dir().join(profile_name(&self.account_key(), agent_id))
    }

    pub(super) fn downloads_dir(&self, key: &Key) -> PathBuf {
        self.runtime_dir().join("browser-downloads").join(safe_filename(&key.topic_id))
    }

    /// Close idle browsers, and drop what is kept for agents that no longer exist.
    pub fn start_housekeeping(self: &Arc<Self>) {
        // Downloads nobody collected before the app closed.
        let _ = std::fs::remove_dir_all(self.engine.settings().workspace.join(".runtime/browser-downloads"));
        if let Ok(cache) = self.app.path().app_cache_dir() {
            let _ = std::fs::remove_dir_all(cache.join("server-runtime"));
        }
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

    /// Removes the profiles of the active account's agents that are gone. Runs only for an account that answered: an unreachable server's profiles are kept.
    async fn sweep_profiles(&self) {
        let backend = self.sessions.backend();
        let Some(agents) = backend.agent_ids().await else { return };
        if self.sessions.active_kind() == Some(AccountKind::Local) {
            let workspace = self.engine.settings().workspace;
            let webkit_stores = self.webkit_stores();
            crate::old_signins::remove(&workspace, &agents, webkit_stores.as_deref());
        }
        for profile in deleted_profiles(&self.profiles_dir(), &backend.browser_profile_key(), &agents) {
            if let Err(e) = std::fs::remove_dir_all(profile) {
                tracing::warn!("could not remove the browser profile of a deleted agent: {e}");
            }
        }
    }

    fn allowed(&self) -> bool {
        self.engine.agent_access().browser
    }

    /// The person turned the browser off, which is saved already: ends every call and closes every
    /// browser. What the agents are signed in to is kept.
    pub async fn turned_off(&self) {
        self.calls.cancel_all();
        self.close_all();
        let started = tokio::time::Instant::now();
        while !self.calls.is_empty() && started.elapsed() < ENDING {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The window of the conversation's current tab, with the tab's id. A browser whose window
    /// is gone is forgotten; one whose first window is still being made is left alone.
    pub fn current_window(&self, key: &Key) -> Option<(WebviewWindow, String)> {
        let tab = self.registry().get(key).map(|browser| browser.current().clone())?;
        self.window_of(key, tab)
    }

    fn window_of(&self, key: &Key, tab: Tab) -> Option<(WebviewWindow, String)> {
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

    /// The conversation's current tab: its window, its page connection and its id.
    pub fn current(&self, key: &Key) -> Option<(WebviewWindow, Arc<page::Tab>, String)> {
        self.opened(key, Browser::current)
    }

    /// The same of the tab on screen, which is the person's own in a browser they share.
    pub fn shown(&self, key: &Key) -> Option<(WebviewWindow, Arc<page::Tab>, String)> {
        self.opened(key, Browser::shown)
    }

    fn opened(&self, key: &Key, which: fn(&Browser) -> &Tab) -> Option<(WebviewWindow, Arc<page::Tab>, String)> {
        let tab = self.registry().get(key).map(|browser| which(browser).clone())?;
        let label = tab.label.clone();
        let (window, id) = self.window_of(key, tab)?;
        let page = self.page(&label)?;
        Some((window, page, id))
    }

    pub fn share(&self, key: &Key, viewport: Option<Viewport>) {
        self.registry().share(key, viewport);
        self.apply_sound(key);
    }

    /// How a shared browser's page is laid out, once the person's window said.
    pub(super) fn viewport(&self, key: &Key) -> Option<Viewport> {
        self.registry().viewport(key)
    }

    /// Keep the row of tabs of a shared browser up to date. `shown` is known already; a tab that
    /// is slow to answer keeps what it was last seen with.
    pub(super) async fn look_at_tabs(&self, key: &Key, shown: &str, state: Option<&PageState>) {
        let tabs = {
            let mut registry = self.registry();
            let Some(browser) = registry.get(key).filter(|browser| browser.shared) else { return };
            let tabs = browser.tabs.clone();
            if let Some(state) = state {
                registry.saw(key, shown, &state.url, &state.title);
            }
            // Somebody is looking at it, so it is in use.
            registry.touch(key, Instant::now());
            tabs
        };
        let others = tabs.into_iter().filter(|tab| tab.id != shown).filter_map(|tab| Some((tab.id, self.page(&tab.label)?)));
        let looks = others.map(|(id, page)| async move { (id, tokio::time::timeout(TAB_LOOK, page.state()).await) });
        for (id, looked) in futures_util::future::join_all(looks).await {
            if let Ok(Ok(state)) = looked {
                self.registry().saw(key, &id, &state.url, &state.title);
            }
        }
    }

    fn page(&self, label: &str) -> Option<Arc<page::Tab>> {
        self.pages.lock().unwrap_or_else(|e| e.into_inner()).get(label).cloned()
    }

    /// Forget a window's page connection; calls still waiting on it fail.
    fn drop_page(&self, label: &str) {
        if let Some(page) = self.pages.lock().unwrap_or_else(|e| e.into_inner()).remove(label) {
            page.close();
        }
    }

    /// Record a finished window, or destroy it when its browser closed while it was being made.
    fn keep(&self, key: &Key, window: &WebviewWindow) -> bool {
        let kept = self.registry().built(key, window.label());
        if kept {
            self.watchers.moved();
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
        for tab in &browser.tabs {
            self.drop_page(&tab.label);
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

    /// The active account's agents that have a profile here, the last used first. Whether they are
    /// signed in anywhere is not known.
    pub async fn saved(&self) -> Result<Vec<Saved>, String> {
        let backend = self.sessions.backend();
        let agents = backend.agent_ids().await.ok_or("the account's agents could not be listed")?;
        let (profiles, workspace) = (self.profiles_dir(), backend.browser_profile_key());
        tokio::task::spawn_blocking(move || saved_profiles(&profiles, &workspace, agents)).await.map_err(|e| e.to_string())
    }

    /// Close the agent's browsers and delete what its pages kept, so it is signed out
    /// everywhere. Answers how many browsers were open.
    pub async fn forget_signins(&self, agent_id: &str) -> Result<usize, Fail> {
        let keys: Vec<Key> = self.registry().keys().into_iter().filter(|key| key.agent_id == agent_id).collect();
        for key in &keys {
            self.close(key);
        }
        let profile = self.profile_dir(agent_id);
        // The browser holds the folder for a moment after its last window closes.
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

    /// Make a tab's window and load `url` in it. The window starts blank so the page connection
    /// is in place before anything of the page runs.
    async fn build(self: &Arc<Self>, key: &Key, label: &str, url: Url) -> Result<WebviewWindow, Fail> {
        let new_tabs = Arc::downgrade(self);
        let tab_key = key.clone();
        let opener = label.to_string();
        let blank = Url::parse("about:blank").map_err(|e| Fail::new("unsupported", e.to_string()))?;
        let window = WebviewWindowBuilder::new(&self.app, label, WebviewUrl::External(blank))
            .title("Vizier browser")
            .inner_size(1000.0, 640.0)
            .visible(false)
            .focused(false)
            .skip_taskbar(true)
            .disable_drag_drop_handler()
            .data_directory(self.profile_dir(&key.agent_id))
            .on_navigation(guard::may_navigate)
            .on_new_window(move |url, _features| {
                if let Some(manager) = new_tabs.upgrade() {
                    let (key, opener) = (tab_key.clone(), opener.clone());
                    // Building a window inside the webview's own callback would deadlock it.
                    tauri::async_runtime::spawn(manager.page_opened_tab(key, opener, url));
                }
                NewWindowResponse::Deny
            })
            .on_download(downloads::handler(Arc::downgrade(self), key.clone()))
            .build()
            .map_err(|e| Fail::new("unsupported", format!("no browser window: {e}")))?;
        sound::keep_shown(&window);
        let connected = async {
            let page = page::Tab::attach(&window).await?;
            self.pages.lock().unwrap_or_else(|e| e.into_inner()).insert(label.to_string(), page.clone());
            page.navigate(url.as_str()).await
        };
        if let Err(e) = connected.await {
            self.drop_page(label);
            let _ = window.destroy();
            return Err(e);
        }
        Ok(window)
    }

    /// A link or script of the page asked for a new window: it becomes a tab.
    ///
    /// Boxed: it builds a window whose own new windows come back here.
    fn page_opened_tab(self: Arc<Self>, key: Key, opener: String, url: Url) -> std::pin::Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(async move { self.open_page_tab(&key, &opener, url).await })
    }

    async fn open_page_tab(self: &Arc<Self>, key: &Key, opener: &str, url: Url) {
        if !guard::may_navigate(&url) {
            return;
        }
        let added = {
            let mut registry = self.registry();
            // In a shared browser it belongs to whoever is acting in the tab it came from.
            let persons = registry.get(key).is_some_and(|b| b.shared && b.shown().label == opener && !b.agent_at_work_here());
            registry.add_tab(key, persons)
        };
        let tab = match added {
            Ok(tab) => tab,
            Err(e) => {
                tracing::info!("a page's new window was not opened: {e}");
                return;
            }
        };
        match self.build(key, &tab.label, url).await {
            // The card follows the new tab, whoever has the browser.
            Ok(window) => {
                self.keep(key, &window);
            }
            Err(e) => {
                tracing::warn!("could not open a page's new window: {e}");
                let _ = self.registry().close_tab(key, &tab.id);
            }
        }
    }

    pub fn publish_state(&self, key: &Key, page: Option<(&PageState, &str)>) {
        let end = page.is_some_and(|(page, _)| page.end);
        let page = page.map(|(page, tab)| tools::page_json(page, tab));
        let mut frame = match self.registry().get(key) {
            Some(browser) => about(browser),
            None => return,
        };
        frame["kind"] = json!("state");
        frame["end"] = json!(end);
        frame["page"] = json!(page);
        self.watchers.state(key, frame);
    }

    /// `{ open, state, page, tabs, muted }` of the conversation's browser.
    pub async fn status(&self, key: &Key) -> Value {
        let Some((_, page, tab)) = self.shown(key) else {
            return json!({ "open": false });
        };
        let page = page.state().await.ok().map(|page| tools::page_json(&page, &tab));
        match self.registry().get(key) {
            Some(browser) => {
                let mut status = about(browser);
                status["open"] = json!(true);
                status["page"] = json!(page);
                status
            }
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
        // Noted before it is asked whether the browser is on: turned off after that, this call is
        // one of those ended.
        let (cancel, _running) = self.calls.begin(key, call_id);
        if !self.allowed() {
            return Err(Fail::turned_off());
        }
        let _turn = cancel.race(turn.lock()).await.map_err(|e| self.why_ended(e))?;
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
        let result = self.run(key, tool, args, call_id, &cancel).await;
        self.registry().end_call(key, Instant::now());
        let mut done = result.map_err(|e| self.why_ended(e))?;
        self.hand_over_downloads(key, tool, &mut done);
        Ok(done)
    }

    /// A call that failed because the browser was turned off under it says so.
    fn why_ended(&self, e: Fail) -> Fail {
        if self.allowed() { e } else { Fail::turned_off() }
    }

    /// End a running call at its next wait.
    pub fn cancel(&self, key: &Key, call_id: &str) {
        self.calls.cancel(key, call_id);
    }

    async fn run(
        self: &Arc<Self>,
        key: &Key,
        tool: &str,
        args: &Value,
        call_id: &str,
        cancel: &Cancel,
    ) -> Result<Done, Fail> {
        match tool {
            "open" => self.open(key, tools::input(args)?, cancel).await,
            "go" => self.go(key, tools::input(args)?, cancel).await,
            "read" => cancel.race(self.read(key, tools::input(args)?)).await?,
            "act" => self.act(key, args, call_id, cancel).await,
            "wait" => cancel.race(self.wait(key, tools::input(args)?)).await?,
            "screenshot" => cancel.race(self.screenshot(key, tools::input(args)?)).await?,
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

    fn window(&self, key: &Key) -> Result<(Arc<page::Tab>, String), Fail> {
        self.current(key).map(|(_, page, tab)| (page, tab)).ok_or_else(Fail::no_browser)
    }

    /// Keep a picture of the page on the result. A page that cannot be drawn still has its text,
    /// so a failure here is not the call's.
    async fn keep_picture(&self, page: &page::Tab, done: &mut Done) {
        match page.picture("png").await {
            Ok(picture) => {
                let name = tools::picture_name();
                done.result["picture"] = json!(name);
                done.blobs.push(blob(name, &picture, false));
            }
            Err(e) => tracing::warn!("{e}"),
        }
    }

    async fn open(self: &Arc<Self>, key: &Key, args: tools::OpenArgs, cancel: &Cancel) -> Result<Done, Fail> {
        let url = tools::address(&args.url)?;
        let unreachable = || Fail::new("unreachable", format!("{url} could not be loaded"));
        let (page, tab, new_tab, before) = match self.current(key) {
            None => {
                let (label, evicted) = {
                    let mut registry = self.registry();
                    // Asked under the lock that closing them all takes, so none opens after that.
                    if !self.allowed() {
                        return Err(Fail::turned_off());
                    }
                    let opened = registry.open(key, Instant::now())?;
                    registry.begin_call(key, Instant::now());
                    opened
                };
                if let Some((other, browser)) = evicted {
                    self.destroy(&other, &browser);
                }
                let window = self.build(key, &label, url.clone()).await.inspect_err(|_| self.close(key))?;
                if !self.keep(key, &window) {
                    return Err(Fail::no_browser());
                }
                (self.page(&label).ok_or_else(Fail::no_browser)?, "t1".to_string(), None, None)
            }
            Some(_) if args.new_tab => {
                let tab = self.registry().add_tab(key, false)?;
                let window = self.build(key, &tab.label, url.clone()).await.inspect_err(|_| {
                    let _ = self.registry().close_tab(key, &tab.id);
                })?;
                if !self.keep(key, &window) {
                    return Err(Fail::no_browser());
                }
                (self.page(&tab.label).ok_or_else(Fail::no_browser)?, tab.id.clone(), Some(tab.id), None)
            }
            Some((_, page, tab)) => {
                let before = page.state().await.ok().map(|state| state.doc);
                page.navigate(url.as_str()).await?;
                (page, tab, None, before)
            }
        };
        let state = cancel.race(page.loaded(before.as_deref(), SAME_DOCUMENT)).await?.ok_or_else(unreachable)?;
        if state.failed_to_load() {
            return Err(unreachable());
        }
        let mut done = Done {
            result: tools::report(page_result(&page, &state, &tab).await, true, true, new_tab.as_deref()),
            blobs: vec![],
        };
        cancel.race(self.keep_picture(&page, &mut done)).await?;
        Ok(done)
    }

    async fn go(&self, key: &Key, args: tools::GoArgs, cancel: &Cancel) -> Result<Done, Fail> {
        let (page, tab) = self.window(key)?;
        let before = page.state().await?;
        let moved = match args.to {
            Go::Back => page.step(-1).await?,
            Go::Forward => page.step(1).await?,
            Go::Reload => page.reload().await.map(|()| true)?,
        };
        let state = if moved {
            cancel
                .race(page.loaded(Some(&before.doc), SAME_DOCUMENT))
                .await?
                .ok_or_else(|| Fail::new("unreachable", "the page did not load"))?
        } else {
            before.clone()
        };
        if state.failed_to_load() {
            return Err(Fail::new("unreachable", "the page could not be loaded"));
        }
        let navigated = state.doc != before.doc || state.url != before.url;
        let mut done = Done {
            result: tools::report(page_result(&page, &state, &tab).await, navigated, navigated, None),
            blobs: vec![],
        };
        cancel.race(self.keep_picture(&page, &mut done)).await?;
        Ok(done)
    }

    async fn read(&self, key: &Key, args: tools::ReadArgs) -> Result<Done, Fail> {
        let (page, tab) = self.window(key)?;
        let from = self.registry().get(key).map(|browser| browser.next_ref).ok_or_else(Fail::no_browser)?;
        let mut snapshot = page
            .read(from, args.within.as_deref(), args.text.unwrap_or(true), args.max_chars())
            .await?;
        if let (Some(next), Some(browser)) = (snapshot["next"].as_u64(), self.registry().get_mut(key)) {
            browser.next_ref = next;
        }
        let state = page.state().await?;
        let mut result = tools::report(page_result(&page, &state, &tab).await, false, false, None);
        for field in ["page_content", "elements", "truncated"] {
            if let Some(value) = snapshot.get_mut(field) {
                result[field] = value.take();
            }
        }
        Ok(Done { result, blobs: vec![] })
    }

    async fn act(&self, key: &Key, args: &Value, call_id: &str, cancel: &Cancel) -> Result<Done, Fail> {
        let (page, tab) = self.window(key)?;
        let action = args
            .get("action")
            .and_then(Value::as_str)
            .ok_or_else(|| Fail::new("unsupported", "bad input: act needs an action"))?;
        let before = page.state().await?;
        let acted = input::act(&page, args, cancel).await?;
        self.watchers.action(key, call_id, action, &acted["target"]);

        cancel.race(self.after_action(key, (page, tab, before), acted)).await?
    }

    /// What an action changed, once the page has settled.
    async fn after_action(
        &self,
        key: &Key,
        (page, tab, before): (Arc<page::Tab>, String, PageState),
        acted: Value,
    ) -> Result<Done, Fail> {
        let settled = page.settle(ACT_SETTLE).await.0;
        // A tab the action opened may still be on its way.
        let waiting = tokio::time::Instant::now();
        while self.registry().get(key).is_some_and(Browser::is_building) && waiting.elapsed() < ACT_SETTLE {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        // The action may have opened a new tab, or moved this one to another document.
        let (page, now_tab) = self.window(key)?;
        let new_tab = (now_tab != tab).then(|| now_tab.clone());
        let after = if new_tab.is_some() {
            page.loaded(None, SAME_DOCUMENT).await
        } else if settled.as_ref().is_none_or(|state| state.doc != before.doc && state.ready != "complete") {
            page.loaded(Some(&before.doc), Duration::ZERO).await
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
        let scrolled = match acted["wheel"].as_bool() {
            Some(true) if !navigated => scroll::after(&page).await,
            _ => None,
        };
        // A frame of another site cannot be measured: it may well have moved.
        let changed = changed || (acted["wheel"] == json!(true) && scrolled.as_ref().is_none_or(|s| s["moved"] == json!(true)));
        let mut done = Done {
            result: tools::report(page_result(&page, &after, &now_tab).await, changed, navigated, new_tab.as_deref()),
            blobs: vec![],
        };
        if let Some(scrolled) = scrolled {
            done.result["scrolled"] = scrolled;
        }
        if navigated {
            self.keep_picture(&page, &mut done).await;
        }
        Ok(done)
    }

    async fn wait(&self, key: &Key, args: tools::WaitArgs) -> Result<Done, Fail> {
        let (page, tab) = self.window(key)?;
        let limit = args.timeout();
        let start = tokio::time::Instant::now();
        let timed_out = || Fail::new("timeout", format!("still waiting after {} ms", limit.as_millis()));
        let wanted = match args.wanted {
            WaitFor::Element | WaitFor::Text => args
                .value
                .as_deref()
                .ok_or_else(|| Fail::new("unsupported", "bad input: this wait needs a value"))?,
            _ => "",
        };
        // A quick download is already on the result of the click that started it.
        let handed = match args.wanted {
            WaitFor::Download => self.registry().get(key).map(|b| b.handed.clone()).unwrap_or_default(),
            _ => vec![],
        };
        if args.wanted == WaitFor::Settle {
            if !page.settle(limit).await.1 {
                return Err(timed_out());
            }
        } else {
            let before = page.state().await.ok();
            loop {
                let there = match args.wanted {
                    WaitFor::Download => {
                        !handed.is_empty() || self.registry().get(key).is_some_and(|b| !b.downloads.is_empty())
                    }
                    WaitFor::Navigation => page.state().await.is_ok_and(|state| {
                        state.ready == "complete"
                            && before.as_ref().is_none_or(|b| b.doc != state.doc || b.url != state.url)
                    }),
                    WaitFor::Text => page.has_text(wanted).await.unwrap_or(false),
                    _ => match page.has_element(wanted).await {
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
        let state = page.state().await?;
        let mut result = tools::report(page_result(&page, &state, &tab).await, false, false, None);
        result["waited_ms"] = json!(start.elapsed().as_millis() as u64);
        if !handed.is_empty() {
            result["downloads"] = json!(handed);
        }
        Ok(Done { result, blobs: vec![] })
    }

    async fn screenshot(&self, key: &Key, args: tools::ScreenshotArgs) -> Result<Done, Fail> {
        let (page, tab) = self.window(key)?;
        let state = page.state().await?;
        let picture = page.picture("png").await?;
        let name = tools::picture_name();
        let mut result = tools::report(page_result(&page, &state, &tab).await, false, false, None);
        result["picture"] = json!(name);
        Ok(Done {
            result,
            blobs: vec![blob(name, &picture, args.see.unwrap_or(true))],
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
                if self.end_tab(key, named()?)? {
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
            let state = match self.page(&tab.label) {
                Some(page) => page.state().await.unwrap_or_default(),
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

    /// Close one tab and its window. True when it was the last, which closes the browser.
    fn end_tab(&self, key: &Key, tab: &str) -> Result<bool, Fail> {
        let (closed, last) = self.registry().close_tab(key, tab)?;
        if let Some(window) = self.app.get_webview_window(&closed.label) {
            let _ = window.destroy();
        }
        self.drop_page(&closed.label);
        if last {
            self.watchers.closed(key);
        }
        Ok(last)
    }

    /// What the person does with the tabs of a browser they share. It waits for nothing the agent
    /// does, and never moves the tab the agent is busy in.
    pub async fn person_tab(self: &Arc<Self>, key: &Key, change: PersonTab) -> Result<(), Fail> {
        if !self.allowed() {
            return Err(Fail::turned_off());
        }
        match change {
            PersonTab::Switch { tab } => {
                self.registry().show(key, &tab)?;
                self.watchers.moved();
                Ok(())
            }
            PersonTab::Close { tab } => {
                self.end_tab(key, &tab)?;
                self.watchers.moved();
                Ok(())
            }
            PersonTab::Open { url, new_tab } => {
                let url = tools::address(&url)?;
                if self.shown(key).is_none() {
                    // The agent may be opening the same browser.
                    let turn = self.turns.lock().unwrap_or_else(|e| e.into_inner()).entry(key.clone()).or_default().clone();
                    let _turn = turn.lock().await;
                    if self.shown(key).is_none() {
                        return self.person_opens(key, url).await;
                    }
                }
                let busy = self.registry().get(key).is_none_or(Browser::agent_at_work_here);
                if new_tab || busy {
                    let tab = self.registry().add_tab(key, true)?;
                    let window = self.build(key, &tab.label, url).await.inspect_err(|_| {
                        let _ = self.registry().close_tab(key, &tab.id);
                    })?;
                    return self.keep(key, &window).then_some(()).ok_or_else(Fail::no_browser);
                }
                let (_, page, _) = self.shown(key).ok_or_else(Fail::no_browser)?;
                match page.navigate(url.as_str()).await {
                    // The address was a download, or the page went elsewhere at once.
                    Err(e) if e.message.contains("ERR_ABORTED") => Ok(()),
                    done => done,
                }
            }
        }
    }

    /// The first tab of a shared browser, opened by the person.
    async fn person_opens(self: &Arc<Self>, key: &Key, url: Url) -> Result<(), Fail> {
        let (label, evicted) = {
            let mut registry = self.registry();
            // Asked under the lock that closing them all takes, so none opens after that.
            if !self.allowed() {
                return Err(Fail::turned_off());
            }
            registry.open(key, Instant::now())?
        };
        if let Some((other, browser)) = evicted {
            self.destroy(&other, &browser);
        }
        let window = self.build(key, &label, url).await.inspect_err(|_| self.close(key))?;
        self.keep(key, &window).then_some(()).ok_or_else(Fail::no_browser)
    }

    async fn ask_person(&self, key: &Key) -> Result<Done, Fail> {
        let (page, tab) = self.window(key)?;
        let state = page.state().await?;
        if let Some(browser) = self.registry().get_mut(key) {
            browser.hold = Hold::Waiting;
        }
        let mut result = tools::report(page_result(&page, &state, &tab).await, false, false, None);
        result["status"] = json!("waiting");
        Ok(Done { result, blobs: vec![] })
    }

    /// Replay what the person did on the card's page. Only while they drive, and one at a time,
    /// so a press and its release reach the page in order.
    pub async fn person_input(&self, key: &Key, input: &tools::PersonInput) -> Result<(), Fail> {
        // In a shared browser the agent may be busy in another tab, which is not waited for.
        let shared = self.registry().get(key).is_some_and(|browser| browser.shared);
        let turn = self.turns.lock().unwrap_or_else(|e| e.into_inner()).entry(key.clone()).or_default().clone();
        let _turn = if shared { None } else { Some(turn.lock().await) };
        {
            let mut registry = self.registry();
            match registry.get(key) {
                Some(browser) if browser.person_may_act() => {}
                Some(browser) if browser.shared => return Err(Fail::new("refused", "the agent is using this tab")),
                Some(_) => return Err(Fail::new("refused", "take the browser over first")),
                None => return Err(Fail::no_browser()),
            }
            registry.touch(key, Instant::now());
        }
        let (_, page, _) = self.shown(key).ok_or_else(Fail::no_browser)?;
        input::replay(&page, input).await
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

/// What the window is told about a browser, beside its page. Only a shared one has a row of tabs.
fn about(browser: &Browser) -> Value {
    let mut about = json!({ "state": browser.state(), "tabs": browser.tabs.len(), "muted": browser.muted() });
    if browser.shared {
        let tabs = browser.tabs.iter().filter(|tab| tab.built);
        about["shared"] = json!(true);
        about["shown"] = json!(browser.shown().id);
        about["agent_tab"] = json!(browser.current().id);
        about["list"] = tabs.map(|tab| json!({ "tab": tab.id, "url": tab.url, "title": tab.title })).collect();
    }
    about
}

/// The profile folder of an agent of a workspace, directly inside Chromium's folder.
fn profile_name(workspace: &str, agent_id: &str) -> String {
    format!("agent-{workspace}-{}", safe_filename(agent_id))
}

/// The agent a profile folder belongs to, when it is one of this workspace's.
fn profile_agent<'a>(name: &'a str, workspace: &str) -> Option<&'a str> {
    name.strip_prefix("agent-")?.strip_prefix(workspace)?.strip_prefix('-')
}

/// The profiles of `workspace` whose agent is not among `agents`. Chromium's own folders and other
/// workspaces' agents are left alone.
fn deleted_profiles(profiles: &Path, workspace: &str, agents: &[String]) -> Vec<PathBuf> {
    let kept: Vec<String> = agents.iter().map(|id| safe_filename(id)).collect();
    let Ok(entries) = std::fs::read_dir(profiles) else { return vec![] };
    entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            profile_agent(&name, workspace).is_some_and(|agent| !kept.iter().any(|kept| kept == agent))
        })
        .map(|entry| entry.path())
        .collect()
}

/// An agent with a browser profile on this computer.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Saved {
    pub agent_id: String,
    /// Unix milliseconds.
    pub last_used: u64,
}

/// Which of `agents` have a profile in this workspace, the last used first.
fn saved_profiles(profiles: &Path, workspace: &str, agents: Vec<String>) -> Vec<Saved> {
    let mut saved: Vec<Saved> = agents
        .into_iter()
        .filter_map(|agent_id| {
            let last_used = last_change(&profiles.join(profile_name(workspace, &agent_id)))?;
            Some(Saved { agent_id, last_used })
        })
        .collect();
    saved.sort_by(|a, b| b.last_used.cmp(&a.last_used).then_with(|| a.agent_id.cmp(&b.agent_id)));
    saved
}

/// The page as a tool result names it, with how far it is scrolled and whether more is below.
async fn page_result(page: &page::Tab, state: &PageState, tab: &str) -> Value {
    let mut result = tools::page_json(state, tab);
    if let Ok(view) = scroll::view(page).await {
        result["scroll"] = view;
    }
    result
}

/// When a profile folder last changed. Chromium writes to files inside it without touching the
/// folder's own time, so its direct children count too.
fn last_change(profile: &Path) -> Option<u64> {
    let millis = |meta: std::fs::Metadata| {
        let since = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
        u64::try_from(since.as_millis()).ok()
    };
    let meta = std::fs::metadata(profile).ok().filter(std::fs::Metadata::is_dir)?;
    let inside = std::fs::read_dir(profile).into_iter().flatten().flatten().filter_map(|entry| millis(entry.metadata().ok()?));
    Some(inside.chain(millis(meta)).max().unwrap_or(0))
}

fn blob(name: String, png: &[u8], see: bool) -> Blob {
    Blob {
        name,
        mime: "image/png".into(),
        base64: base64::engine::general_purpose::STANDARD.encode(png),
        see,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_are_named_for_their_workspace_and_agent() {
        let name = profile_name("777afa161485", "oz");
        assert_eq!(name, "agent-777afa161485-oz");
        assert_eq!(profile_agent(&name, "777afa161485"), Some("oz"));
        assert_eq!(profile_agent(&name, "000000000000"), None, "another workspace's");
        assert_eq!(profile_agent("Default", "777afa161485"), None, "Chromium's own");
    }
    #[test]
    fn only_a_deleted_agents_profile_goes() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["agent-w1-oz", "agent-w1-gone", "agent-w2-gone", "Default"] {
            std::fs::create_dir(dir.path().join(name)).unwrap();
        }
        // `oz` keeps its sign-ins whatever addons it has.
        assert_eq!(deleted_profiles(dir.path(), "w1", &["oz".into()]), [dir.path().join("agent-w1-gone")]);
        assert!(deleted_profiles(&dir.path().join("none"), "w1", &[]).is_empty());
    }

    #[test]
    fn saved_profiles_are_this_workspaces_existing_agents_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let at = |secs| std::time::UNIX_EPOCH + Duration::from_secs(secs);
        // Far ahead of now, so the folders' own times never count.
        for (name, secs) in [("agent-w1-oz", 5_000_000_000), ("agent-w1-ada", 6_000_000_000), ("agent-w1-gone", 7_000_000_000), ("agent-w2-linus", 8_000_000_000)] {
            let profile = dir.path().join(name);
            std::fs::create_dir(&profile).unwrap();
            std::fs::File::create(profile.join("Cookies")).unwrap().set_modified(at(secs)).unwrap();
        }
        let agents = ["linus", "oz", "ada"].map(String::from).to_vec();
        let saved = saved_profiles(dir.path(), "w1", agents);
        assert_eq!(saved, [("ada", 6_000_000_000_000), ("oz", 5_000_000_000_000)].map(|(id, last_used)| Saved { agent_id: id.into(), last_used }));
        assert!(saved_profiles(&dir.path().join("none"), "w1", vec!["oz".into()]).is_empty());
    }
}
