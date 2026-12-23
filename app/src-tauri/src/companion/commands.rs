//! The commands behind the island and the main window's companion button.

use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, State, Webview, image::Image};

use super::{Allowed, Companion, Event, platform::Permission, shortcut, window};
use crate::{
    browser::{
        Key,
        guard::{ISLAND, is_our_window},
    },
    engine::Engine,
    sessions::Sessions,
};

/// What the island is asked to open. Without a conversation it starts a new one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wanted {
    pub agent_id: Option<String>,
    pub topic_id: Option<String>,
}

pub struct Host {
    pub companion: Arc<Companion>,
    engine: Engine,
    sessions: Arc<Sessions>,
    /// Kept until the island's page asks: it may still be loading.
    wanted: Mutex<Option<Wanted>>,
}

type Hosted<'a> = State<'a, Host>;

/// The tray's id, to put the sharing dot on its icon.
pub const TRAY: &str = "vizier";

pub fn setup(app: &AppHandle, engine: Engine, sessions: Arc<Sessions>) {
    let h = app.clone();
    let companion = Companion::new(
        super::platform::this_system(),
        Box::new(move |event| match event {
            Event::Changed(_) => announce(&h),
            Event::Marked(marks) => {
                if let Err(e) = window::keep_clear(&h, marks) {
                    tracing::debug!("the island did not move: {e}");
                }
            }
            Event::Ended => window::hide(&h),
        }),
    );
    app.manage(window::Place::default());
    app.manage(shortcut::Shortcuts::default());
    let keys = engine.settings().companion.shortcut;
    app.manage(Host { companion, engine, sessions, wanted: Mutex::default() });
    // Registering waits for the main thread, which is busy starting.
    let h = app.clone();
    std::thread::spawn(move || shortcut::start(&h, keys));
}

fn status(app: &AppHandle) -> Value {
    let host = app.state::<Host>();
    let mut status = host.companion.status();
    status["visible"] = json!(window::is_visible(app));
    status
}

fn announce(app: &AppHandle) {
    // The session exists before the windows do.
    if app.try_state::<Host>().is_none() {
        return;
    }
    let _ = app.emit("companion://changed", status(app));
    let sharing = app.state::<Host>().companion.is_sharing();
    let h = app.clone();
    let _ = app.run_on_main_thread(move || dot(&h, sharing));
}

/// The tray icon, with a green dot for as long as anything is shared.
fn dot(app: &AppHandle, sharing: bool) {
    let (Some(tray), Some(icon)) = (app.tray_by_id(TRAY), app.default_window_icon()) else { return };
    static SHOWN: Mutex<bool> = Mutex::new(false);
    let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    if *shown == sharing {
        return;
    }
    *shown = sharing;
    let icon = if sharing { with_dot(icon.rgba(), icon.width(), icon.height()) } else { icon.clone().to_owned() };
    let _ = tray.set_icon(Some(icon));
    let _ = tray.set_tooltip(Some(if sharing { "Vizier is sharing part of your screen with an agent" } else { "Vizier" }));
}

fn with_dot(rgba: &[u8], width: u32, height: u32) -> Image<'static> {
    let mut out = rgba.to_vec();
    let radius = f64::from(width.min(height)) * 0.22;
    let (cx, cy) = (f64::from(width) - radius - 1.0, f64::from(height) - radius - 1.0);
    for (i, pixel) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (f64::from(i as u32 % width), f64::from(i as u32 / width));
        if (x - cx).hypot(y - cy) <= radius {
            *pixel = [0x10, 0xB9, 0x81, 0xFF];
        }
    }
    Image::new_owned(out, width, height)
}

/// Opens the island for `wanted`, or as it was when that is `None`.
pub fn open(app: &AppHandle, wanted: Wanted) {
    let host = app.state::<Host>();
    *host.wanted.lock().unwrap_or_else(|e| e.into_inner()) = Some(wanted);
    if let Err(e) = window::summon(app) {
        tracing::error!("the island did not open: {e}");
        return;
    }
    if let Some((x, y)) = window::middle(app) {
        host.companion.desktop().use_screen_at(x, y);
    }
    let _ = app.emit_to(ISLAND, "companion://open", ());
    announce(app);
}

/// The shortcut and the tray: brings the island, or puts it away when it is in front.
pub fn toggle(app: &AppHandle) {
    let in_front = window::island(app).is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false));
    if in_front {
        window::hide(app);
        announce(app);
    } else {
        // A session that is open goes on; the page starts one when there is none.
        open(app, Wanted::default());
    }
}

/// Ends the session and puts the island away. For an account switch, sign-out and quitting too.
pub fn end(app: &AppHandle) {
    if let Some(host) = app.try_state::<Host>() {
        host.companion.end();
        window::hide(app);
        announce(app);
    }
}

fn from_us(webview: &Webview) -> Result<(), String> {
    if is_our_window(webview.label()) { Ok(()) } else { Err("refused".into()) }
}

fn from_island(webview: &Webview) -> Result<(), String> {
    if webview.label() == ISLAND { Ok(()) } else { Err("refused".into()) }
}

#[tauri::command]
pub async fn companion_status(app: AppHandle, webview: Webview) -> Result<Value, String> {
    from_us(&webview)?;
    Ok(status(&app))
}

#[tauri::command]
pub async fn companion_open(wanted: Option<Wanted>, app: AppHandle, webview: Webview) -> Result<(), String> {
    from_us(&webview)?;
    open(&app, wanted.unwrap_or_default());
    Ok(())
}

#[tauri::command]
pub async fn companion_end(app: AppHandle, webview: Webview) -> Result<(), String> {
    from_us(&webview)?;
    tauri::async_runtime::spawn_blocking(move || end(&app)).await.map_err(|e| e.to_string())
}

/// What the island was asked to open, once.
#[tauri::command]
pub async fn companion_wanted(host: Hosted<'_>, webview: Webview) -> Result<Option<Wanted>, String> {
    from_island(&webview)?;
    Ok(host.wanted.lock().map_err(|e| e.to_string())?.take())
}

/// Starts the session on a conversation. `false` when the agent has no Computer connection.
#[tauri::command]
pub async fn companion_begin(
    agent_id: String,
    topic_id: String,
    agent_name: String,
    host: Hosted<'_>,
    webview: Webview,
) -> Result<bool, String> {
    from_island(&webview)?;
    let account = host.sessions.active_id().unwrap_or_default();
    let Some(allowed) = Allowed::of(&*host.sessions.backend(), &agent_id).await? else { return Ok(false) };
    // The account may have been switched while its server answered.
    if host.sessions.active_id().unwrap_or_default() != account {
        return Ok(false);
    }
    host.companion.open(Key { agent_id, topic_id }, account, agent_name, allowed);
    Ok(true)
}

/// What this system lets companion mode do.
#[tauri::command]
pub async fn companion_abilities(host: Hosted<'_>, webview: Webview) -> Result<Value, String> {
    from_island(&webview)?;
    let desktop = host.companion.desktop().clone();
    let can = tauri::async_runtime::spawn_blocking(move || desktop.can()).await.map_err(|e| e.to_string())?;
    Ok(json!(can))
}

#[tauri::command]
pub async fn companion_windows(app: AppHandle, host: Hosted<'_>, webview: Webview) -> Result<Vec<Value>, String> {
    from_island(&webview)?;
    if let Some((x, y)) = window::middle(&app) {
        host.companion.desktop().use_screen_at(x, y);
    }
    host.companion.choices().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn companion_thumbnail(id: u64, host: Hosted<'_>, webview: Webview) -> Result<Option<String>, String> {
    from_island(&webview)?;
    host.companion.thumbnail(id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn companion_share(ids: Vec<u64>, host: Hosted<'_>, webview: Webview) -> Result<(), String> {
    from_island(&webview)?;
    host.companion.share_chosen(&ids).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn companion_unshare(id: String, host: Hosted<'_>, webview: Webview) -> Result<(), String> {
    from_island(&webview)?;
    host.companion.unshare(&id).await.map_err(|e| e.to_string())
}

/// `{ ok, blobs }`, or `{ error: "code: message" }` for the model to read.
#[tauri::command]
pub async fn companion_call(
    agent_id: String,
    topic_id: String,
    tool: String,
    args: Value,
    host: Hosted<'_>,
    webview: Webview,
) -> Result<Value, String> {
    from_island(&webview)?;
    // A late call of a conversation the island has left must not act in this one.
    if host.companion.key() != Some(Key { agent_id, topic_id }) {
        return Ok(json!({ "error": "ended: companion mode has ended for this conversation" }));
    }
    Ok(match host.companion.call(&tool, &args).await {
        Ok(done) => json!({ "ok": done.result, "blobs": done.blobs }),
        Err(fail) => json!({ "error": fail.to_string() }),
    })
}

#[tauri::command]
pub async fn companion_answer(question: u64, yes: bool, host: Hosted<'_>, webview: Webview) -> Result<bool, String> {
    from_island(&webview)?;
    Ok(host.companion.answer(question, yes))
}

/// Answers once nothing more can be done to the person's computer.
#[tauri::command]
pub async fn companion_stop(host: Hosted<'_>, webview: Webview) -> Result<(), String> {
    from_island(&webview)?;
    let companion = host.companion.clone();
    tauri::async_runtime::spawn_blocking(move || companion.stop()).await.map_err(|e| e.to_string())
}

/// The person sends a message. Reads the connection again and gives the note that goes with it.
#[tauri::command]
pub async fn companion_message(wants_control: bool, app: AppHandle, host: Hosted<'_>, webview: Webview) -> Result<Option<String>, String> {
    from_island(&webview)?;
    let Some(key) = host.companion.key() else { return Ok(None) };
    let Some(allowed) = Allowed::of(&*host.sessions.backend(), &key.agent_id).await? else {
        let _ = tauri::async_runtime::spawn_blocking(move || end(&app)).await;
        return Ok(None);
    };
    host.companion.set_allowed(allowed);
    if wants_control {
        host.companion.ask_control_again();
    }
    host.companion.resume();
    Ok(Some(host.companion.note().await))
}

#[tauri::command]
pub async fn companion_hide(app: AppHandle, webview: Webview) -> Result<(), String> {
    from_island(&webview)?;
    window::hide(&app);
    announce(&app);
    Ok(())
}

/// The agent finished or needs the person while the island was hidden.
#[tauri::command]
pub async fn companion_return(app: AppHandle, host: Hosted<'_>, webview: Webview) -> Result<(), String> {
    from_island(&webview)?;
    if host.companion.key().is_some() {
        window::show_quietly(&app).map_err(|e| e.to_string())?;
        announce(&app);
    }
    Ok(())
}

#[tauri::command]
pub async fn companion_size(width: f64, height: f64, app: AppHandle, webview: Webview) -> Result<(), String> {
    from_island(&webview)?;
    window::resize(&app, width, height).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn companion_permission(which: Permission, host: Hosted<'_>, webview: Webview) -> Result<(), String> {
    from_island(&webview)?;
    let desktop = host.companion.desktop().clone();
    tauri::async_runtime::spawn_blocking(move || desktop.ask_permission(which)).await.map_err(|e| e.to_string())
}

/// Brings the main window forward on the island's conversation.
#[tauri::command]
pub async fn companion_open_chat(app: AppHandle, host: Hosted<'_>, webview: Webview) -> Result<(), String> {
    from_island(&webview)?;
    let Some(key) = host.companion.key() else { return Ok(()) };
    let part = |s: &str| url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
    crate::shell::navigate(&app, format!("/{}/chat/{}", part(&key.agent_id), part(&key.topic_id)));
    Ok(())
}

#[tauri::command]
pub async fn companion_shortcut(app: AppHandle, webview: Webview) -> Result<Value, String> {
    from_us(&webview)?;
    Ok(json!(shortcut::status(&app)))
}

#[tauri::command]
pub async fn companion_shortcut_set(keys: String, app: AppHandle, webview: Webview) -> Result<Value, String> {
    from_us(&webview)?;
    let h = app.clone();
    let wanted = keys.clone();
    tauri::async_runtime::spawn_blocking(move || shortcut::set(&h, &wanted)).await.map_err(|e| e.to_string())??;
    app.state::<Host>().engine.set_companion_shortcut(keys);
    Ok(json!(shortcut::status(&app)))
}
