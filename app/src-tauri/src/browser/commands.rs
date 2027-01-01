//! The commands the desktop WebUI drives the browser with. Only the main window and
//! the companion's island may call them; agent windows are refused before any command runs.

use std::sync::Arc;

use serde_json::{Value, json};
use tauri::{State, Webview, ipc::Channel};

use super::{Key, handoff, live, manager::{BrowserManager, Saved}};

type Browsers<'a> = State<'a, Arc<BrowserManager>>;

fn from_our_window(webview: &Webview) -> Result<(), String> {
    if super::guard::is_our_window(webview.label()) {
        Ok(())
    } else {
        Err("refused".into())
    }
}

/// `{ ok, blobs }`, or `{ error: "code: message" }` for the model to read.
#[tauri::command]
pub async fn browser_call(
    agent_id: String,
    topic_id: String,
    tool: String,
    args: Value,
    call_id: String,
    webview: Webview,
    browsers: Browsers<'_>,
) -> Result<Value, String> {
    from_our_window(&webview)?;
    let key = Key { agent_id, topic_id };
    Ok(match browsers.inner().call(&key, &tool, &args, &call_id).await {
        Ok(done) => json!({ "ok": done.result, "blobs": done.blobs }),
        Err(fail) => json!({ "error": fail.to_string() }),
    })
}

/// End a running call, because the conversation no longer waits for it.
#[tauri::command]
pub fn browser_cancel(agent_id: String, topic_id: String, call_id: String, webview: Webview, browsers: Browsers<'_>) -> Result<(), String> {
    from_our_window(&webview)?;
    browsers.cancel(&Key { agent_id, topic_id }, &call_id);
    Ok(())
}

#[tauri::command]
pub async fn browser_watch(
    agent_id: String,
    topic_id: String,
    frames: Channel<Value>,
    width: Option<f64>,
    height: Option<f64>,
    webview: Webview,
    browsers: Browsers<'_>,
) -> Result<Value, String> {
    from_our_window(&webview)?;
    let key = Key { agent_id, topic_id };
    let size = width.zip(height).map(|(width, height)| live::Size::new(width, height));
    let watch = browsers
        .shown(&key)
        .map(|_| live::watch(browsers.inner().clone(), key, frames, size));
    Ok(json!({ "watching": watch.is_some(), "watch": watch }))
}

/// The card now draws the page at `width` × `height` device pixels.
#[tauri::command]
pub async fn browser_watch_size(
    agent_id: String,
    topic_id: String,
    watch: u64,
    width: f64,
    height: f64,
    webview: Webview,
    browsers: Browsers<'_>,
) -> Result<(), String> {
    from_our_window(&webview)?;
    browsers.watchers.resize(&Key { agent_id, topic_id }, watch, live::Size::new(width, height));
    Ok(())
}

#[tauri::command]
pub async fn browser_unwatch(
    agent_id: String,
    topic_id: String,
    watch: u64,
    webview: Webview,
    browsers: Browsers<'_>,
) -> Result<(), String> {
    from_our_window(&webview)?;
    browsers.watchers.end(&Key { agent_id, topic_id }, watch);
    Ok(())
}

#[tauri::command]
pub async fn browser_status(
    agent_id: String,
    topic_id: String,
    webview: Webview,
    browsers: Browsers<'_>,
) -> Result<Value, String> {
    from_our_window(&webview)?;
    Ok(browsers.status(&Key { agent_id, topic_id }).await)
}

#[tauri::command]
pub async fn browser_take_over(
    agent_id: String,
    topic_id: String,
    webview: Webview,
    browsers: Browsers<'_>,
) -> Result<Value, String> {
    from_our_window(&webview)?;
    handoff::take_over(&browsers, &Key { agent_id, topic_id }).map_err(|e| e.to_string())?;
    Ok(json!({ "driving": true }))
}

/// What the person did on the card's page while driving it.
#[tauri::command]
pub async fn browser_input(
    agent_id: String,
    topic_id: String,
    input: Value,
    webview: Webview,
    browsers: Browsers<'_>,
) -> Result<(), String> {
    from_our_window(&webview)?;
    let input = super::tools::input(&input).map_err(|e| e.to_string())?;
    browsers
        .person_input(&Key { agent_id, topic_id }, &input)
        .await
        .map_err(|e| e.to_string())
}

/// The person uses this conversation's browser as their own, beside the agent, with its page laid
/// out at `width` × `height` CSS pixels.
#[tauri::command]
pub async fn browser_share(
    agent_id: String,
    topic_id: String,
    width: Option<f64>,
    height: Option<f64>,
    webview: Webview,
    browsers: Browsers<'_>,
) -> Result<(), String> {
    from_our_window(&webview)?;
    let viewport = width.zip(height).map(|(width, height)| super::Viewport::new(width, height));
    browsers.share(&Key { agent_id, topic_id }, viewport);
    Ok(())
}

/// What the person does with the tabs of a browser they share.
#[tauri::command]
pub async fn browser_tab(
    agent_id: String,
    topic_id: String,
    change: Value,
    webview: Webview,
    browsers: Browsers<'_>,
) -> Result<(), String> {
    from_our_window(&webview)?;
    let change = super::tools::input(&change).map_err(|e| e.to_string())?;
    browsers.inner().person_tab(&Key { agent_id, topic_id }, change).await.map_err(|e| e.to_string())
}

/// What the person marked on the page, to quote it: `{ text, url, title }`.
#[tauri::command]
pub async fn browser_selection(agent_id: String, topic_id: String, webview: Webview, browsers: Browsers<'_>) -> Result<Value, String> {
    from_our_window(&webview)?;
    let Some((_, page, _)) = browsers.shown(&Key { agent_id, topic_id }) else { return Ok(Value::Null) };
    page.selection().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn browser_mute(
    agent_id: String,
    topic_id: String,
    muted: bool,
    webview: Webview,
    browsers: Browsers<'_>,
) -> Result<(), String> {
    from_our_window(&webview)?;
    browsers.set_muted(&Key { agent_id, topic_id }, muted);
    Ok(())
}

#[tauri::command]
pub async fn browser_hand_back(
    agent_id: String,
    topic_id: String,
    webview: Webview,
    browsers: Browsers<'_>,
) -> Result<Value, String> {
    from_our_window(&webview)?;
    Ok(handoff::hand_back(&browsers, &Key { agent_id, topic_id }).await)
}

#[tauri::command]
pub async fn browser_close(
    agent_id: String,
    topic_id: String,
    webview: Webview,
    browsers: Browsers<'_>,
) -> Result<(), String> {
    from_our_window(&webview)?;
    browsers.close(&Key { agent_id, topic_id });
    Ok(())
}

/// The active account's agents that have browsed here, the last one first.
#[tauri::command]
pub async fn browser_saved(webview: Webview, browsers: Browsers<'_>) -> Result<Vec<Saved>, String> {
    from_our_window(&webview)?;
    browsers.saved().await
}

#[tauri::command]
pub async fn browser_forget_signins(
    agent_id: String,
    webview: Webview,
    browsers: Browsers<'_>,
) -> Result<Value, String> {
    from_our_window(&webview)?;
    let closed = browsers.forget_signins(&agent_id).await.map_err(|e| e.message)?;
    Ok(json!({ "closed": closed }))
}
