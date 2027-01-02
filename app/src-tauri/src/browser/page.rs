//! One tab's connection to its page, over the DevTools protocol: setting it up before the first
//! load, its out-of-process frames, its state, settling, navigation and pictures.
//!
//! State and text are read by a fixed script in an isolated world. It shares the page's DOM
//! but not its JavaScript, so nothing a page defines can change what is read.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

use base64::Engine as _;
use serde_json::{Value, json};
use tauri::WebviewWindow;
use tauri_runtime_cef::{DevToolsProtocol, WebviewCefExt, allocate_devtools_message_id};

use super::{
    cdp::{Cdp, Event},
    outline::{FrameRead, Target, outline},
    settle::{Activity, Stillness, origin},
    tools::{Fail, PageState},
};

/// How long a page is given to load before what is there is reported.
pub const LOAD_LIMIT: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(100);
const WORLD: &str = "vizier";

/// A frame's visible text.
const FRAME_TEXT: &str = "(()=>{const b=document.body;return b?''+b.innerText:''})()";

/// Counts the page's changes, scrolling included so that a glide has ended before it is measured, in the isolated world, from the start of every document.
const COUNTER: &str = "(()=>{if(globalThis.__vz)return;const s={m:0};globalThis.__vz=s;const b=()=>{s.m++};\
new MutationObserver(b).observe(document,{subtree:true,childList:true,attributes:true,characterData:true});\
document.addEventListener('input',b,true);document.addEventListener('change',b,true);\
document.addEventListener('scroll',b,true);})()";

const STATE: &str = "(()=>{const s=globalThis.__vz;return{url:''+location.href,title:(''+document.title).slice(0,300),\
ready:document.readyState,m:s?s.m:0,x:Math.round(scrollX||0),y:Math.round(scrollY||0),w:innerWidth,h:innerHeight,\
end:scrollY+innerHeight>=(document.scrollingElement||document.documentElement).scrollHeight-2}})()";

const MAX_SELECTION_CHARS: usize = 4000;

/// The session of the Vizier window itself, for pictures of it; a window has one observer, so
/// it is made once.
pub fn window_session(window: &WebviewWindow) -> Result<Arc<Cdp>, Fail> {
    static SESSION: OnceLock<Arc<Cdp>> = OnceLock::new();
    if let Some(cdp) = SESSION.get() {
        return Ok(cdp.clone());
    }
    let wire = window.clone();
    let cdp = Cdp::new(
        Arc::new(move |bytes: Vec<u8>| wire.send_dev_tools_message(&bytes).map_err(|e| e.to_string())),
        Arc::new(|| allocate_devtools_message_id().ok()),
    );
    let observed = cdp.clone();
    window
        .on_dev_tools_protocol(move |protocol| {
            if let DevToolsProtocol::Message(raw) = protocol {
                observed.deliver(&raw);
            }
        })
        .map_err(|e| Fail::new("unsupported", format!("the window cannot be pictured: {e}")))?;
    Ok(SESSION.get_or_init(|| cdp).clone())
}

/// A PNG of one rectangle of the window, in CSS pixels, as base64.
pub async fn window_picture(window: &WebviewWindow, x: f64, y: f64, width: f64, height: f64) -> Result<String, Fail> {
    let clip = json!({ "x": x, "y": y, "width": width, "height": height, "scale": 1 });
    let answer = window_session(window)?
        .call("Page.captureScreenshot", json!({ "format": "png", "clip": clip }), None)
        .await?;
    answer["data"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| Fail::new("unsupported", "no picture of the window"))
}

/// A tab's live connection: its protocol session and what its events say.
pub struct Tab {
    pub cdp: Arc<Cdp>,
    activity: Mutex<Activity>,
    /// What the last read's refs point at. Older refs are stale, as the model is told.
    refs: Mutex<HashMap<String, Target>>,
}

impl Tab {
    #[cfg(test)]
    pub(super) fn for_tests(cdp: Arc<Cdp>) -> Self {
        Self { cdp, activity: Mutex::new(Activity::new(Instant::now())), refs: Mutex::default() }
    }

    fn activity(&self) -> std::sync::MutexGuard<'_, Activity> {
        self.activity.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_refs(&self, refs: Vec<(String, Target)>) {
        *self.refs.lock().unwrap_or_else(|e| e.into_inner()) = refs.into_iter().collect();
    }

    pub fn target(&self, reference: &str) -> Result<Target, Fail> {
        self.refs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(reference)
            .cloned()
            .ok_or_else(|| Fail::new("stale_ref", format!("{reference} is from an older read; read the page again")))
    }

    /// Out-of-process frames: session → its current address.
    pub fn frames(&self) -> Vec<(String, String, String)> {
        self.activity()
            .frames
            .iter()
            .map(|(session, (target, url))| (session.clone(), target.clone(), url.clone()))
            .collect()
    }

    /// Connect to a window still showing `about:blank`. Its first page is loaded after this,
    /// so nothing of it runs before the counter is in place.
    pub async fn attach(window: &WebviewWindow) -> Result<Arc<Self>, Fail> {
        let wire_window = window.clone();
        let cdp = Cdp::new(
            Arc::new(move |bytes: Vec<u8>| wire_window.send_dev_tools_message(&bytes).map_err(|e| e.to_string())),
            Arc::new(|| allocate_devtools_message_id().ok()),
        );
        let observed = cdp.clone();
        window
            .on_dev_tools_protocol(move |protocol| {
                if let DevToolsProtocol::Message(raw) = protocol {
                    observed.deliver(&raw);
                }
            })
            .map_err(|e| Fail::new("unsupported", format!("the browser cannot be driven: {e}")))?;
        let tab = Arc::new(Self {
            cdp: cdp.clone(),
            activity: Mutex::new(Activity::new(Instant::now())),
            refs: Mutex::default(),
        });
        tab.follow();
        for method in ["Page.enable", "Network.enable", "DOM.enable", "Runtime.enable", "Accessibility.enable"] {
            cdp.call(method, json!({}), None).await?;
        }
        cdp.call("Page.setLifecycleEventsEnabled", json!({ "enabled": true }), None).await?;
        cdp.call(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({ "source": COUNTER, "worldName": WORLD, "runImmediately": true }),
            None,
        )
        .await?;
        cdp.call(
            "Target.setAutoAttach",
            json!({ "autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true }),
            None,
        )
        .await?;
        Ok(tab)
    }

    /// Keep [`Activity`] up to date, and set up each out-of-process frame as it attaches.
    fn follow(self: &Arc<Self>) {
        let mut events = self.cdp.events();
        let tab = Arc::downgrade(self);
        tauri::async_runtime::spawn(async move {
            loop {
                let event = match events.recv().await {
                    Ok(event) => event,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                };
                let Some(tab) = tab.upgrade() else { break };
                tab.activity().on_event(&event, Instant::now());
                if event.method == "Target.attachedToTarget" && event.params["targetInfo"]["type"] == "iframe" {
                    tab.set_up_frame(&event);
                }
            }
        });
    }

    fn set_up_frame(self: &Arc<Self>, attached: &Event) {
        let Some(session) = attached.params["sessionId"].as_str().map(str::to_string) else { return };
        let cdp = self.cdp.clone();
        tauri::async_runtime::spawn(async move {
            for (method, params) in [
                ("Network.enable", json!({})),
                ("Accessibility.enable", json!({})),
                ("Target.setAutoAttach", json!({ "autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true })),
                ("Runtime.runIfWaitingForDebugger", json!({})),
            ] {
                if let Err(e) = cdp.call(method, params, Some(&session)).await {
                    tracing::debug!("a frame of an agent's page was not set up ({method}): {e}");
                }
            }
        });
    }

    /// The main frame's id and current document.
    async fn main_frame(&self) -> Result<(String, String), Fail> {
        let tree = self.cdp.call("Page.getFrameTree", json!({}), None).await?;
        let frame = &tree["frameTree"]["frame"];
        Ok((
            frame["id"].as_str().unwrap_or("").to_string(),
            frame["loaderId"].as_str().unwrap_or("").to_string(),
        ))
    }

    /// Evaluate one of this module's fixed scripts in the isolated world of `frame`.
    async fn evaluate(&self, frame: &str, expression: &str, session: Option<&str>) -> Result<Value, Fail> {
        let world = self
            .cdp
            .call("Page.createIsolatedWorld", json!({ "frameId": frame, "worldName": WORLD }), session)
            .await?;
        let answer = self
            .cdp
            .call(
                "Runtime.evaluate",
                json!({ "expression": expression, "contextId": world["executionContextId"], "returnByValue": true }),
                session,
            )
            .await?;
        if answer.get("exceptionDetails").is_some() {
            return Err(Fail::new("unsupported", "the page could not be read"));
        }
        Ok(answer["result"]["value"].clone())
    }

    /// Evaluate a fixed script on the page itself.
    pub async fn probe(&self, expression: &str) -> Result<Value, Fail> {
        let (frame, _) = self.main_frame().await?;
        self.evaluate(&frame, expression, None).await
    }

    pub async fn state(&self) -> Result<PageState, Fail> {
        let (frame, loader) = self.main_frame().await?;
        let v = self.evaluate(&frame, STATE, None).await?;
        Ok(PageState {
            url: v["url"].as_str().unwrap_or("").to_string(),
            title: v["title"].as_str().unwrap_or("").to_string(),
            ready: v["ready"].as_str().unwrap_or("").to_string(),
            doc: loader,
            mutations: v["m"].as_u64().unwrap_or(0),
            x: v["x"].as_f64().unwrap_or(0.0),
            y: v["y"].as_f64().unwrap_or(0.0),
            w: v["w"].as_f64().unwrap_or(0.0),
            h: v["h"].as_f64().unwrap_or(0.0),
            end: v["end"].as_bool().unwrap_or(false),
        })
    }

    /// The marked text of the page itself; frames keep theirs.
    pub async fn selection(&self) -> Result<Value, Fail> {
        let (frame, _) = self.main_frame().await?;
        let expression = format!("({{text:(''+getSelection()).trim().slice(0,{MAX_SELECTION_CHARS}),url:location.href,title:document.title}})");
        self.evaluate(&frame, &expression, None).await
    }

    /// The page's text: the whole page, or one element's.
    pub async fn text(&self, within: Option<&Target>) -> Result<String, Fail> {
        let Some(target) = within else {
            let (frame, _) = self.main_frame().await?;
            let mut text = self
                .evaluate(&frame, "(()=>{const b=document.body||document.documentElement;return b?''+b.innerText:''})()", None)
                .await?
                .as_str()
                .unwrap_or("")
                .to_string();
            // Frames are other documents; their text follows the page's. Those sharing the page's
            // process are in its frame tree, the others answer on their own sessions.
            let tree = self.cdp.call("Page.getFrameTree", json!({}), None).await?;
            let mut stack: Vec<&Value> = tree["frameTree"]["childFrames"].as_array().into_iter().flatten().collect();
            let page_origin = origin(&self.state().await.map(|s| s.url).unwrap_or_default());
            while let Some(node) = stack.pop() {
                stack.extend(node["childFrames"].as_array().into_iter().flatten());
                let (Some(id), url) = (node["frame"]["id"].as_str(), node["frame"]["url"].as_str().unwrap_or("")) else { continue };
                // A frame in another process has no world here, and is read below.
                if let Ok(inner) = self.evaluate(id, FRAME_TEXT, None).await
                    && let Some(inner) = inner.as_str().filter(|s| !s.trim().is_empty())
                {
                    let from = origin(url).filter(|o| Some(o) != page_origin.as_ref()).unwrap_or_else(|| url.to_string());
                    text.push_str(&format!("\n\n[frame {from}]\n{inner}"));
                }
            }
            for (session, _, url) in self.frames() {
                let Ok(tree) = self.cdp.call("Page.getFrameTree", json!({}), Some(&session)).await else { continue };
                let Some(id) = tree["frameTree"]["frame"]["id"].as_str() else { continue };
                if let Ok(inner) = self.evaluate(id, FRAME_TEXT, Some(&session)).await
                    && let Some(inner) = inner.as_str().filter(|s| !s.trim().is_empty())
                {
                    text.push_str(&format!("\n\n[frame {}]\n{inner}", origin(&url).unwrap_or(url)));
                }
            }
            return Ok(text);
        };
        let object = self.resolve(target).await?;
        let answer = self
            .cdp
            .call(
                "Runtime.callFunctionOn",
                json!({ "objectId": object, "functionDeclaration": "function(){return ''+(this.innerText!=null?this.innerText:this.textContent)}", "returnByValue": true }),
                target.session.as_deref(),
            )
            .await?;
        Ok(answer["result"]["value"].as_str().unwrap_or("").to_string())
    }

    /// A handle on the element `target` names, in the isolated world.
    pub async fn resolve(&self, target: &Target) -> Result<String, Fail> {
        let answer = self
            .cdp
            .call(
                "DOM.resolveNode",
                json!({ "backendNodeId": target.backend, "objectGroup": WORLD }),
                target.session.as_deref(),
            )
            .await
            .map_err(|_| Fail::new("stale_ref", "that element is gone; read the page again"))?;
        answer["object"]["objectId"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| Fail::new("stale_ref", "that element is gone; read the page again"))
    }

    /// The page's accessibility trees and DOM, by frame, for an outline.
    pub async fn trees(&self) -> Result<Vec<FrameTrees>, Fail> {
        let mut out = vec![];
        let page_dom = self.cdp.call("DOM.getDocument", json!({ "depth": -1, "pierce": true }), None).await?;
        let page_index = super::outline::index_dom(&page_dom["root"]);
        let page_origin = origin(&self.state().await.map(|s| s.url).unwrap_or_default());
        // The page and the frames that share its process.
        let tree = self.cdp.call("Page.getFrameTree", json!({}), None).await?;
        let mut stack = vec![(&tree["frameTree"], true)];
        while let Some((node, main)) = stack.pop() {
            let id = node["frame"]["id"].as_str().unwrap_or("");
            let params = if main { json!({}) } else { json!({ "frameId": id }) };
            if let Ok(ax) = self.cdp.call("Accessibility.getFullAXTree", params, None).await {
                let frame_origin = node["frame"]["url"].as_str().and_then(origin);
                out.push(FrameTrees {
                    session: None,
                    origin: if main || frame_origin == page_origin { None } else { frame_origin },
                    ax: ax["nodes"].as_array().cloned().unwrap_or_default(),
                    dom: page_index.clone(),
                });
            }
            if let Some(children) = node["childFrames"].as_array() {
                stack.extend(children.iter().rev().map(|child| (child, false)));
            }
        }
        for (session, _, url) in self.frames() {
            let ax = self.cdp.call("Accessibility.getFullAXTree", json!({}), Some(&session)).await;
            let dom = self.cdp.call("DOM.getDocument", json!({ "depth": -1, "pierce": true }), Some(&session)).await;
            if let (Ok(ax), Ok(dom)) = (ax, dom) {
                out.push(FrameTrees {
                    session: Some(session),
                    origin: origin(&url),
                    ax: ax["nodes"].as_array().cloned().unwrap_or_default(),
                    dom: super::outline::index_dom(&dom["root"]),
                });
            }
        }
        Ok(out)
    }

    /// What `browser_read` answers: the elements to act on, numbered from `from`, and the
    /// page's text unless `text` is false. The refs of earlier reads go stale.
    pub async fn read(&self, from: u64, within: Option<&str>, text: bool, max_chars: usize) -> Result<Value, Fail> {
        let within = within.map(|reference| self.target(reference)).transpose()?;
        let trees = self.trees().await?;
        let frames: Vec<FrameRead<'_>> = trees
            .iter()
            .map(|t| FrameRead {
                session: t.session.clone(),
                origin: t.origin.clone(),
                ax: &t.ax,
                dom: &t.dom,
            })
            .collect();
        let outline = outline(&frames, from, within.as_ref());
        self.set_refs(outline.refs);
        let mut result = json!({ "elements": outline.elements, "next": outline.next, "truncated": outline.truncated });
        if text {
            let (content, cut) = page_content(&self.text(within.as_ref()).await?, max_chars);
            result["page_content"] = json!(content);
            if cut {
                result["truncated"] = json!(true);
            }
        }
        Ok(result)
    }

    /// Whether the page shows `text`, its frames included.
    pub async fn has_text(&self, text: &str) -> Result<bool, Fail> {
        Ok(self.text(None).await?.to_lowercase().contains(&text.to_lowercase()))
    }

    /// Whether the element a ref or CSS selector names is on the page and visible.
    pub async fn has_element(&self, wanted: &str) -> Result<bool, Fail> {
        if wanted.starts_with("ref_") {
            let Ok(target) = self.target(wanted) else { return Ok(false) };
            let quads = self
                .cdp
                .call("DOM.getContentQuads", json!({ "backendNodeId": target.backend }), target.session.as_deref())
                .await;
            return Ok(quads.is_ok_and(|q| q["quads"].as_array().is_some_and(|q| !q.is_empty())));
        }
        let selector = serde_json::to_string(wanted).unwrap_or_default();
        let probe = format!(
            "(()=>{{let e;try{{e=document.querySelector({selector})}}catch(x){{return 'bad'}}if(!e)return false;\
const r=e.getBoundingClientRect(),s=getComputedStyle(e);return r.width>0&&r.height>0&&s.visibility!=='hidden'}})()"
        );
        let (frame, _) = self.main_frame().await?;
        match self.evaluate(&frame, &probe, None).await? {
            Value::String(_) => Err(Fail::new("no_element", format!("\"{wanted}\" is not a ref or a CSS selector"))),
            there => Ok(there == json!(true)),
        }
    }

    /// The window is gone.
    pub fn close(&self) {
        self.cdp.close();
    }

    pub async fn navigate(&self, url: &str) -> Result<(), Fail> {
        let answer = self.cdp.call("Page.navigate", json!({ "url": url }), None).await?;
        match answer["errorText"].as_str().filter(|e| !e.is_empty()) {
            Some(error) => Err(Fail::new("unreachable", format!("{url} could not be loaded ({error})"))),
            None => Ok(()),
        }
    }

    /// Back or forward in the tab's history. False when there is nowhere to go.
    pub async fn step(&self, by: i64) -> Result<bool, Fail> {
        let history = self.cdp.call("Page.getNavigationHistory", json!({}), None).await?;
        let at = history["currentIndex"].as_i64().unwrap_or(0) + by;
        let entry = usize::try_from(at).ok().and_then(|at| history["entries"].as_array()?.get(at));
        let Some(entry) = entry else { return Ok(false) };
        self.cdp
            .call("Page.navigateToHistoryEntry", json!({ "entryId": entry["id"] }), None)
            .await?;
        Ok(true)
    }

    pub async fn reload(&self) -> Result<(), Fail> {
        self.cdp.call("Page.reload", json!({}), None).await.map(|_| ())
    }

    pub async fn picture(&self, format: &str) -> Result<Vec<u8>, Fail> {
        let answer = self
            .cdp
            .call("Page.captureScreenshot", json!({ "format": format }), None)
            .await
            .map_err(|e| Fail::new("unsupported", format!("no picture of the page: {e}")))?;
        base64::engine::general_purpose::STANDARD
            .decode(answer["data"].as_str().unwrap_or(""))
            .map_err(|e| Fail::new("unsupported", format!("no picture of the page: {e}")))
    }

    /// Wait until a document other than `before` has loaded. `at_least` is how long an address
    /// change inside the same document is given to settle. Answers what is there when the limit
    /// runs out, or `None` when the page never answered.
    pub async fn loaded(&self, before: Option<&str>, at_least: Duration) -> Option<PageState> {
        let start = Instant::now();
        let mut last = None;
        while start.elapsed() < LOAD_LIMIT {
            if let Ok(page) = self.state().await {
                let fresh = before.is_none_or(|doc| page.doc != doc);
                let loaded = page.ready == "complete" && (self.activity().loaded || page.url == "about:blank");
                if loaded && (fresh || start.elapsed() >= at_least) && page.url != "about:blank" {
                    return Some(page);
                }
                // A page that keeps loading something is usable once its document is parsed.
                if fresh && page.ready == "interactive" && start.elapsed() >= Duration::from_secs(8) {
                    return Some(page);
                }
                last = Some(page);
            }
            tokio::time::sleep(POLL).await;
        }
        last
    }

    /// Wait until the network is quiet and the page has stopped changing, for at most `limit`.
    /// Answers the page and whether it settled.
    pub async fn settle(&self, limit: Duration) -> (Option<PageState>, bool) {
        let start = Instant::now();
        let mut still = Stillness::default();
        let mut last = None;
        while start.elapsed() < limit {
            tokio::time::sleep(POLL).await;
            // A read fails while one document replaces another.
            let Ok(page) = self.state().await else { continue };
            let now = Instant::now();
            let quiet = still.look(&page.doc, page.mutations, now)
                && page.ready == "complete"
                && self.activity().network_quiet(now);
            last = Some(page);
            if quiet {
                return (last, true);
            }
        }
        (last, false)
    }
}

/// One frame's trees, owned, for [`super::outline::outline`].
pub struct FrameTrees {
    pub session: Option<String>,
    pub origin: Option<String>,
    pub ax: Vec<Value>,
    pub dom: HashMap<i64, super::outline::NodeInfo>,
}

/// The page's text with runs of blank lines collapsed, cut to `limit` characters. Answers
/// whether it was cut.
fn page_content(text: &str, limit: usize) -> (String, bool) {
    let mut out = String::with_capacity(text.len().min(limit));
    let mut newlines = 0;
    for c in text.trim().chars() {
        newlines = if c == '\n' { newlines + 1 } else { 0 };
        if newlines <= 2 {
            out.push(c);
        }
    }
    match out.char_indices().nth(limit) {
        Some((cut, _)) => (out[..cut].to_string(), true),
        None => (out, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_text_is_tidied_and_cut() {
        assert_eq!(page_content("  a\n\n\n\nb  ", 100), ("a\n\nb".to_string(), false));
        assert_eq!(page_content("héllo", 3), ("hél".to_string(), true));
    }
}
