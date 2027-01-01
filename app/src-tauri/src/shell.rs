//! The Tauri glue: window, tray, plugins, commands and the `vizier-asset` scheme. All logic
//! lives in the modules next to it; this file only translates. It is compiled only with the
//! `shell` feature and was written against the Tauri 2 API without being built where there
//! are no webview libraries (see tasks.md T056 for the on-device check).

use std::{borrow::Cow, sync::Arc};

use serde_json::{Value, json};
use tauri::{
    AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder, WindowEvent,
    ipc::{Channel, InvokeBody, Request},
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::UpdaterExt;

use crate::{
    agent_access,
    accounts::{Account, AccountKind, LOCAL},
    local_inbox::{Announce, LocalInbox},
    sessions::{AccountError, Keychain, Sessions},
    apps::{self, host::AppsHost},
    browser::{self, guard::{ISLAND, MAIN}, manager::BrowserManager},
    companion,
    desktop::{self, Navigator},
    engine::{CommandError, Engine, SettingsPatch},
    ipc::{self, AssetReply, Inboxes, IpcError, Topics},
    projects::{self, host::ProjectsHost},
    remote::{self, Remote},
    settings::DesktopSettings,
    shortcut, speech,
    uploads::{self, Uploads},
};

struct Shell {
    engine: Engine,
    /// The saved accounts and the active one's backend; every request reads it once.
    sessions: Arc<Sessions>,
    topics: Arc<Topics>,
    inboxes: Arc<Inboxes>,
    nav: Arc<Navigator>,
    /// This computer's inbox, announced while a server account is active.
    local_inbox: Arc<LocalInbox>,
    /// The apps kept on this machine.
    apps: Arc<AppsHost>,
    /// The folders on this machine that agents work in.
    projects: Arc<ProjectsHost>,
    /// A file opened with the app, kept until the WebUI asks for it.
    import: std::sync::Mutex<Option<std::path::PathBuf>>,
    quitting: std::sync::atomic::AtomicBool,
    /// Files the window is sending.
    uploads: Arc<Uploads>,
    /// Files being saved, which the window may call off.
    saves: desktop::Saves,
}

impl Shell {
    /// Ends what the window has open on the running engine or the active account.
    fn close_streams(&self) {
        self.topics.close_all();
        self.inboxes.close_all();
        self.uploads.close_all();
    }
}

fn focus_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Announces This computer's inbox exactly while a server account is active (research R6).
fn sync_local_inbox(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(shell) = app.try_state::<Shell>() else { return };
        let wanted = shell.sessions.has_local() && shell.sessions.active_kind() == Some(AccountKind::Server);
        let h = app.clone();
        let announce: Announce = Arc::new(move |title, body| {
            let _ = h.notification().builder().title(title).body(body).show();
        });
        shell.local_inbox.sync(wanted, &shell.engine, announce).await;
    });
}

/// A local notification was answered from a server account: back to This computer, then its
/// notifications, held until the reloaded window listens.
fn answer_local_notification(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let shell = app.state::<Shell>();
        leave_account(&app, &shell);
        match shell.sessions.switch(LOCAL).await {
            Ok(route) => {
                shell.nav.reload("/notifications".into());
                let _ = app.emit_to(MAIN, "desktop://reload", json!({ "route": route }));
            }
            Err(e) => tracing::warn!("could not switch to This computer: {}", e.message),
        }
    });
}

/// Shows the window and sends the WebUI to `href` (held until it is listening).
pub(crate) fn navigate(app: &AppHandle, href: String) {
    focus_main(app);
    let shell = app.state::<Shell>();
    if let Some(href) = shell.nav.request(href) {
        let _ = app.emit_to(MAIN, "desktop://navigate", json!({ "href": href }));
    }
}

/// Sent by a second launch to bring the running app forward; it navigates nowhere.
const FOCUS_LINK: &str = "vizier://focus";

fn handle_urls<'a>(app: &AppHandle, urls: impl IntoIterator<Item = &'a str>) {
    for url in urls {
        if url.trim_end_matches('/') == FOCUS_LINK {
            focus_main(app);
        } else if let Some(href) = desktop::deep_link_href(url) {
            navigate(app, href);
        }
    }
}

/// A `.vz` or Vizierfile opened with the app: kept, and the WebUI sent to ask for it, where it
/// takes the same steps as the rail's Import agent.
fn open_import(app: &AppHandle, path: std::path::PathBuf) {
    let shell = app.state::<Shell>();
    match shell.import.lock() {
        Ok(mut held) => *held = Some(path),
        Err(_) => return,
    }
    navigate(app, desktop::IMPORT_HREF.to_string());
}

/// Files named on a command line: this launch's, or one the single-instance plugin forwarded.
fn handle_paths<'a>(app: &AppHandle, args: impl IntoIterator<Item = &'a str>) {
    for arg in args {
        if arg.starts_with('-') || arg.starts_with("vizier://") {
            continue;
        }
        let path = std::path::PathBuf::from(arg);
        if desktop::import_target(&path) {
            open_import(app, path);
        }
    }
}

#[derive(serde::Serialize)]
struct OpenedFile {
    name: String,
    /// Base64: an event's payload is JSON.
    bytes: String,
}

/// The file opened with the app, once; `None` when there is none.
#[tauri::command]
async fn desktop_take_import(shell: State<'_, Shell>) -> Result<Option<OpenedFile>, String> {
    let Some(path) = shell.import.lock().map_err(|e| e.to_string())?.take() else { return Ok(None) };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let bytes = tauri::async_runtime::spawn_blocking(move || std::fs::read(&path))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("can't read {name}: {e}"))?;
    use base64::Engine as _;
    Ok(Some(OpenedFile { name, bytes: base64::engine::general_purpose::STANDARD.encode(bytes) }))
}

/// Browsers and companion mode belong to the running workspace's agents, so they close with it.
fn close_agent_windows(app: &AppHandle) {
    companion::commands::end(app);
    app.state::<Arc<BrowserManager>>().close_all();
}

async fn quit(app: AppHandle) {
    let shell = app.state::<Shell>();
    shell.quitting.store(true, std::sync::atomic::Ordering::SeqCst);
    shell.close_streams();
    close_agent_windows(&app);
    shell.engine.shutdown().await;
    app.exit(0);
}

/// Quits, or first asks in the window while other devices use this computer. Asked for again before
/// the window answers, it quits: the page may be unable to show the question.
fn ask_to_quit(app: &AppHandle) {
    let remote = app.state::<Remote>();
    if remote.quit_needs_asking() {
        focus_main(app);
        let _ = app.emit_to(MAIN, "desktop://quit-asked", ());
        return;
    }
    tauri::async_runtime::spawn(quit(app.clone()));
}

/// The person's answer to `desktop://quit-asked`.
#[tauri::command]
async fn desktop_quit(yes: bool, app: AppHandle, remote: State<'_, Remote>) -> Result<(), ()> {
    remote.quit_answered();
    if yes {
        quit(app).await;
    }
    Ok(())
}

// ---------------------------------------------------------------- commands: api, assets, topics

#[tauri::command]
async fn api(request: Request<'_>, app: AppHandle, shell: State<'_, Shell>) -> Result<Value, IpcError> {
    let header = |name: &str| {
        request.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string)
    };
    let method = header("x-method").unwrap_or_else(|| "GET".into());
    let path = header("x-path").unwrap_or_default();
    let body = match request.body() {
        InvokeBody::Raw(bytes) => bytes.clone(),
        InvokeBody::Json(value) if value.is_null() => vec![],
        InvokeBody::Json(value) => value.to_string().into_bytes(),
    };
    // `invoke` labels a raw body `application/octet-stream` and the browser merges that with a
    // `content-type` we set, so the WebUI sends the real type in its own header.
    let content_type = header("x-content-type").or_else(|| header("content-type"));
    // Apps live on this machine, whichever account is active.
    let reply = if apps::routes::is_apps_path(&path) {
        let answer = shell.apps.api(&*shell.sessions.backend(), &method, &path, body).await?;
        if let Some(changed) = answer.changed {
            let _ = app.emit("apps://changed", json!({ "app_id": changed.app_id, "what": changed.what }));
        }
        answer.reply
    } else if projects::routes::is_projects_path(&path) {
        let (host, account) = (shell.projects.clone(), shell.sessions.backend().browser_profile_key());
        tauri::async_runtime::spawn_blocking(move || projects::routes::handle(&host, &account, &method, &path, &body))
            .await
            .map_err(|e| IpcError::other(e.to_string()))?
    } else {
        ipc::api(&*shell.sessions.backend(), &method, &path, content_type.as_deref(), body).await?
    };
    Ok(json!({ "status": reply.status, "body": reply.body }))
}

/// Starts sending a file in parts; the page then hands over the bytes with `upload_part`.
#[tauri::command]
async fn upload_begin(file: uploads::Begin, shell: State<'_, Shell>) -> Result<u64, IpcError> {
    shell.uploads.begin(shell.sessions.backend(), file)
}

#[tauri::command]
async fn upload_part(request: Request<'_>, shell: State<'_, Shell>) -> Result<(), IpcError> {
    let id = request.headers().get("x-upload-id").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
    let (Some(id), InvokeBody::Raw(bytes)) = (id, request.body()) else {
        return Err(IpcError::other("a part is raw bytes with an x-upload-id"));
    };
    shell.uploads.part(id, bytes.clone()).await
}

#[tauri::command]
async fn upload_finish(id: u64, shell: State<'_, Shell>) -> Result<Value, IpcError> {
    let reply = shell.uploads.finish(id).await?;
    Ok(json!({ "status": reply.status, "body": reply.body }))
}

#[tauri::command]
fn upload_cancel(id: u64, shell: State<'_, Shell>) {
    shell.uploads.cancel(id);
}

#[tauri::command]
fn app_file_begin(size: u64, shell: State<'_, Shell>) -> Result<String, String> {
    shell.apps.incoming.begin(size).map_err(|e| e.to_string())
}

#[tauri::command]
fn app_file_part(request: Request<'_>, shell: State<'_, Shell>) -> Result<(), String> {
    let id = request.headers().get("x-upload-id").and_then(|v| v.to_str().ok());
    let (Some(id), InvokeBody::Raw(bytes)) = (id, request.body()) else {
        return Err("a part is raw bytes with an x-upload-id".into());
    };
    shell.apps.incoming.append(id, bytes).map_err(|e| e.to_string())
}

/// What an app file holds, checked without running any of it.
#[tauri::command]
async fn app_file_inspect(id: String, shell: State<'_, Shell>) -> Result<Value, String> {
    let apps = shell.apps.clone();
    let preview = tauri::async_runtime::spawn_blocking(move || apps.inspect_file(&id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    serde_json::to_value(preview).map_err(|e| e.to_string())
}

#[tauri::command]
async fn app_file_add(id: String, driver: Option<String>, app: AppHandle, shell: State<'_, Shell>) -> Result<Value, String> {
    let (detail, changed) = shell.apps.add_file(&*shell.sessions.backend(), &id, driver).await?;
    let _ = app.emit("apps://changed", json!({ "app_id": changed.app_id, "what": changed.what }));
    Ok(detail)
}

#[tauri::command]
fn app_file_discard(id: String, shell: State<'_, Shell>) {
    shell.apps.incoming.discard(&id);
}

#[tauri::command]
async fn app_tool_declarations(app_id: String, shell: State<'_, Shell>) -> Result<Value, IpcError> {
    apps::commands::declarations(&shell.apps, &*shell.sessions.backend(), &app_id).await
}

#[tauri::command]
async fn app_tool_call(
    app_id: String,
    agent_id: String,
    topic_id: String,
    tool: String,
    args: Value,
    app: AppHandle,
    shell: State<'_, Shell>,
) -> Result<Value, IpcError> {
    let request = apps::commands::CallRequest {
        app_id,
        agent_id,
        topic_id,
        tool,
        args,
    };
    let (result, changed) = apps::commands::call(&shell.apps, &*shell.sessions.backend(), request).await?;
    if let Some(changed) = changed {
        let _ = app.emit("apps://changed", json!({ "app_id": changed.app_id, "what": changed.what }));
    }
    Ok(result)
}

/// `{tools, category, notes}` for the requests of a project's conversation.
#[tauri::command]
async fn project_tools(project_id: String, topic_id: String, shell: State<'_, Shell>) -> Result<Value, IpcError> {
    let account = shell.sessions.backend().browser_profile_key();
    shell.projects.declarations(&account, &project_id, &topic_id).await.map_err(|e| IpcError::other(e.to_string()))
}

#[tauri::command]
async fn project_tool_call(project_id: String, topic_id: String, call_id: String, tool: String, args: Value, shell: State<'_, Shell>) -> Result<Value, IpcError> {
    let backend = shell.sessions.backend();
    let account = backend.browser_profile_key();
    let reviewer = projects::review::OnServer(backend);
    Ok(shell.projects.call(&account, &reviewer, projects::host::CallRequest { project_id, topic_id, call_id, tool, args }).await)
}

#[tauri::command]
fn project_tool_cancel(call_id: String, shell: State<'_, Shell>) {
    shell.projects.cancel(&call_id);
}

/// The folder the person chose, or none.
#[tauri::command]
async fn project_pick_folder(app: AppHandle) -> Result<Option<String>, IpcError> {
    let picked = tauri::async_runtime::spawn_blocking(move || app.dialog().file().blocking_pick_folder())
        .await
        .map_err(|e| IpcError::other(e.to_string()))?;
    Ok(picked.and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().into_owned()))
}

/// A picture of the app under test: one rectangle of this window, as a base64 PNG.
#[tauri::command]
async fn app_test_picture(x: f64, y: f64, width: f64, height: f64, app: AppHandle) -> Result<String, IpcError> {
    let window = app.get_webview_window("main").ok_or_else(|| IpcError::other("the window is closed".to_string()))?;
    crate::browser::page::window_picture(&window, x, y, width, height)
        .await
        .map_err(|e| IpcError::other(e.message))
}

#[tauri::command]
async fn topic_open(
    agent_id: String,
    channel_id: String,
    topic_id: String,
    frames: Channel<Value>,
    shell: State<'_, Shell>,
) -> Result<Value, Value> {
    match shell
        .topics
        .open(&*shell.sessions.backend(), &agent_id, &channel_id, &topic_id, move |frame| {
            let _ = frames.send(frame);
        })
        .await
    {
        Ok(id) => Ok(json!({ "id": id })),
        Err(refused) => Err(json!({ "status": refused.status })),
    }
}

#[tauri::command]
async fn topic_send(id: u64, frame: Value, shell: State<'_, Shell>) -> Result<(), ()> {
    shell.topics.send(id, frame).await;
    Ok(())
}

#[tauri::command]
fn topic_close(id: u64, shell: State<'_, Shell>) {
    shell.topics.close(id);
}

/// Opens the inbox stream: notifications, read state and
/// setup progress as the frames `GET /api/v1/inbox/stream` pushes, the `hello` first. `category`
/// is that route's.
#[tauri::command]
async fn inbox_open(category: Option<String>, frames: Channel<Value>, shell: State<'_, Shell>) -> Result<Value, Value> {
    match shell
        .inboxes
        .open(&*shell.sessions.backend(), category.as_deref(), move |frame| {
            let _ = frames.send(frame);
        })
        .await
    {
        Ok(id) => Ok(json!({ "id": id })),
        Err(refused) => Err(json!({ "status": refused.status })),
    }
}

#[tauri::command]
fn inbox_close(id: u64, shell: State<'_, Shell>) {
    shell.inboxes.close(id);
}

// ---------------------------------------------------------------- commands: desktop shell

// ---------------------------------------------------------------- commands: accounts

#[tauri::command]
fn desktop_accounts(shell: State<'_, Shell>) -> Value {
    json!(shell.sessions.view())
}

#[tauri::command]
async fn desktop_account_probe(address: String, shell: State<'_, Shell>) -> Result<Value, AccountError> {
    Ok(json!(shell.sessions.probe(&address).await))
}

/// Closes what the window has open on the account it leaves, so nothing streams across.
fn leave_account(app: &AppHandle, shell: &Shell) {
    shell.close_streams();
    close_agent_windows(app);
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn desktop_account_add(
    base_url: String,
    username: String,
    password: String,
    trust_sha256: Option<String>,
    allow_insecure_http: Option<bool>,
    app: AppHandle,
    shell: State<'_, Shell>,
) -> Result<Value, AccountError> {
    // Checked before anything is closed: the current account stays until sign-in succeeds.
    let probe = shell.sessions.probe(&base_url).await;
    if !probe.is_ok() && probe.code() != Some("certificate_untrusted") {
        let detail = serde_json::to_value(&probe).ok();
        let message = detail.as_ref().and_then(|d| d["message"].as_str()).unwrap_or_default().to_owned();
        return Err(AccountError { detail, ..AccountError::new(probe.code().unwrap_or("unreachable"), message) });
    }
    leave_account(&app, &shell);
    let view = shell
        .sessions
        .add(&base_url, &username, &password, trust_sha256, allow_insecure_http.unwrap_or(false))
        .await;
    if view.is_err() {
        // Nothing changed: the window reopens what it had.
        shell.sessions.activate().await;
    }
    Ok(json!(view?))
}

#[tauri::command]
async fn desktop_account_sign_in(
    id: String,
    password: String,
    trust_sha256: Option<String>,
    shell: State<'_, Shell>,
) -> Result<Value, AccountError> {
    Ok(json!(shell.sessions.sign_in(&id, &password, trust_sha256).await?))
}

#[tauri::command]
async fn desktop_account_switch(id: String, app: AppHandle, shell: State<'_, Shell>) -> Result<Value, AccountError> {
    if shell.sessions.active_id().as_deref() == Some(id.as_str()) {
        // Already open: an account that can't serve right now is connected again ("Try now").
        shell.sessions.reconnect_active().await;
        return Ok(json!({ "route": null }));
    }
    leave_account(&app, &shell);
    let route = shell.sessions.switch(&id).await?;
    Ok(json!({ "route": route }))
}

#[tauri::command]
fn desktop_account_remember_route(route: String, shell: State<'_, Shell>) {
    shell.sessions.remember_route(&route);
}

#[tauri::command]
async fn desktop_account_sign_out(id: String, app: AppHandle, shell: State<'_, Shell>) -> Result<(), AccountError> {
    if shell.sessions.active_id().as_deref() == Some(id.as_str()) {
        leave_account(&app, &shell);
    }
    shell.sessions.sign_out(&id).await
}

#[tauri::command]
async fn desktop_account_remove(id: String, app: AppHandle, shell: State<'_, Shell>) -> Result<(), AccountError> {
    if shell.sessions.active_id().as_deref() == Some(id.as_str()) {
        leave_account(&app, &shell);
    }
    let removed = shell.sessions.remove(&id).await?;
    // Signing out keeps the account's apps; removing it deletes them.
    if let Some(key) = apps_key(&removed)
        && let Err(e) = shell.apps.forget(&key)
    {
        tracing::warn!("could not delete the removed account's apps: {e:#}");
    }
    // Only what is kept about its projects: the folders are the person's.
    if let Some(key) = apps_key(&removed)
        && let Err(e) = shell.projects.forget(&key)
    {
        tracing::warn!("could not forget the removed account's projects: {e:#}");
    }
    Ok(())
}

/// Where a server account's apps are kept. This computer's stay with its workspace.
fn apps_key(account: &Account) -> Option<String> {
    let (base_url, user_id) = (account.base_url.as_deref()?, account.user_id.as_deref()?);
    Some(crate::backend::remote::profile_key(base_url, user_id))
}

/// The names of the apps that removing account `id` would delete.
#[tauri::command]
fn desktop_account_apps(id: String, shell: State<'_, Shell>) -> Vec<String> {
    shell
        .sessions
        .account(&id)
        .as_ref()
        .and_then(apps_key)
        .and_then(|key| shell.apps.app_names(&key).ok())
        .unwrap_or_default()
}

#[tauri::command]
fn desktop_account_rename(id: String, label: String, shell: State<'_, Shell>) -> Result<(), AccountError> {
    shell.sessions.rename(&id, &label)
}

#[tauri::command]
fn desktop_account_trust_forget(id: String, shell: State<'_, Shell>) -> Result<(), AccountError> {
    shell.sessions.trust_forget(&id)
}

/// The certificates trusted for server accounts, for Settings › Desktop.
#[tauri::command]
fn desktop_account_certificates(shell: State<'_, Shell>) -> Value {
    let pins: Vec<Value> = shell
        .sessions
        .pinned()
        .into_iter()
        .map(|(id, host, sha256)| json!({ "id": id, "host": host, "sha256": sha256 }))
        .collect();
    json!(pins)
}

/// Sets up This computer on a server-only install (or the first run's "On this computer"):
/// starts the engine on its workspace and makes it the active account.
#[tauri::command]
async fn desktop_local_setup(app: AppHandle, shell: State<'_, Shell>) -> Result<(), AccountError> {
    leave_account(&app, &shell);
    if !shell.engine.state().is_serving() {
        shell.engine.start().await;
    }
    shell.sessions.setup_local().await;
    Ok(())
}

#[tauri::command]
fn desktop_state(shell: State<'_, Shell>) -> Value {
    shell.engine.state().to_json()
}

/// Paint the window frame in the app shell's colour, so the title bar reads as part of the rail
/// rather than a separate slab above it. The WebUI calls this whenever its theme changes; the
/// Windows 10 caption (which ignores `DWMWA_CAPTION_COLOR`) still gets dark mode. `frame` is the
/// scheme's `--vz-shell`, so the bar follows the colour scheme and not only light or dark.
#[tauri::command]
#[allow(unused_variables)]
fn desktop_theme(appearance: String, frame: Option<String>, window: tauri::WebviewWindow) -> Result<(), String> {
    #[cfg(windows)]
    paint_caption(&window, appearance != "light", frame.as_deref()).map_err(|e| e.to_string())?;
    #[cfg(target_os = "macos")]
    paint_title_bar(&window, appearance != "light", frame.as_deref()).map_err(|e| e.to_string())?;
    Ok(())
}

/// Vizier's own `--vz-shell`, until the WebUI says which scheme is in use.
#[cfg(any(windows, target_os = "macos"))]
const SHELL_DARK: [u8; 3] = [0x07, 0x07, 0x08];
#[cfg(any(windows, target_os = "macos"))]
const SHELL_LIGHT: [u8; 3] = [0xF1, 0xF1, 0xF3];

/// `#rrggbb` as its three channels. Anything else is None.
#[cfg(any(windows, target_os = "macos"))]
fn rgb(hex: &str) -> Option<[u8; 3]> {
    let digits = hex.strip_prefix('#')?;
    if digits.len() != 6 || !digits.is_ascii() {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

#[cfg(any(windows, target_os = "macos"))]
fn shell_color(dark: bool, frame: Option<&str>) -> [u8; 3] {
    frame.and_then(rgb).unwrap_or(if dark { SHELL_DARK } else { SHELL_LIGHT })
}

/// macOS: the title bar is transparent over the window's background, so painting the background
/// in the shell's colour paints the bar. The theme keeps the title and buttons readable on it.
#[cfg(target_os = "macos")]
fn paint_title_bar(window: &tauri::WebviewWindow, dark: bool, frame: Option<&str>) -> tauri::Result<()> {
    let [r, g, b] = shell_color(dark, frame);
    window.set_theme(Some(if dark { tauri::Theme::Dark } else { tauri::Theme::Light }))?;
    window.set_background_color(Some(tauri::window::Color(r, g, b, 255)))
}

#[cfg(windows)]
fn paint_caption(window: &tauri::WebviewWindow, dark: bool, frame: Option<&str>) -> tauri::Result<()> {    use windows::Win32::Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
        DwmSetWindowAttribute,
    };
    let hwnd = window.hwnd()?;
    // A COLORREF is 0x00BBGGRR.
    let [r, g, b] = shell_color(dark, frame);
    let color = u32::from(b) << 16 | u32::from(g) << 8 | u32::from(r);
    let immersive: i32 = i32::from(dark);
    // Unsupported attributes (a Windows 10 caption) return an error that is safe to ignore.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &immersive as *const _ as *const _,
            4,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            &color as *const _ as *const _,
            4,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &color as *const _ as *const _,
            4,
        );
    }
    Ok(())
}

#[tauri::command]
async fn desktop_setup_owner(username: String, password: Option<String>, shell: State<'_, Shell>) -> Result<(), CommandError> {
    shell.engine.setup_owner(&username, password.as_deref()).await
}

#[tauri::command]
async fn desktop_choose_owner(user_id: String, shell: State<'_, Shell>) -> Result<(), CommandError> {
    shell.engine.choose_owner(&user_id).await
}

#[tauri::command]
async fn desktop_open_workspace(path: Option<String>, app: AppHandle, shell: State<'_, Shell>) -> Result<(), CommandError> {
    let chosen = match path {
        Some(p) => Some(std::path::PathBuf::from(p)),
        None => {
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                app.dialog().file().blocking_pick_folder().and_then(|p| p.into_path().ok())
            })
            .await
            .map_err(|e| CommandError::new("dialog", e.to_string()))?
        }
    };
    let Some(path) = chosen else { return Ok(()) };
    shell.close_streams();
    close_agent_windows(&app);
    shell.engine.open_workspace(path).await;
    Ok(())
}

#[tauri::command]
async fn runtime_restart(app: AppHandle, shell: State<'_, Shell>) -> Result<(), ()> {
    shell.close_streams();
    close_agent_windows(&app);
    shell.engine.restart().await;
    Ok(())
}

#[tauri::command]
fn desktop_settings_get(shell: State<'_, Shell>) -> Value {
    let s = shell.engine.settings();
    json!({ "workspace": s.workspace, "close_to_tray": s.close_to_tray, "web_access": s.web_access, "updates": s.updates, "base_url": s.base_url })
}

#[tauri::command]
async fn desktop_settings_set(patch: SettingsPatch, shell: State<'_, Shell>) -> Result<Value, CommandError> {
    let s = shell.engine.settings_set(patch).await?;
    Ok(json!({ "workspace": s.workspace, "close_to_tray": s.close_to_tray, "web_access": s.web_access, "updates": s.updates, "base_url": s.base_url }))
}

#[tauri::command]
fn desktop_ready(app: AppHandle, shell: State<'_, Shell>) {
    if let Some(href) = shell.nav.ready() {
        let _ = app.emit_to(MAIN, "desktop://navigate", json!({ "href": href }));
    }
}

#[cfg(debug_assertions)]
#[tauri::command]
async fn runtime_debug_stop_scheduler(shell: State<'_, Shell>) -> Result<bool, ()> {
    Ok(shell.engine.run_debug_stop("scheduler").await)
}

/// Saves pictures of the WebUI's screens for `scripts/parity-compare.mjs`; returns the folder.
#[cfg(debug_assertions)]
#[tauri::command]
async fn desktop_parity_capture(agent_id: String, window: tauri::WebviewWindow, shell: State<'_, Shell>) -> Result<String, String> {
    let workspace = shell.engine.settings().workspace.clone();
    desktop::parity::capture(&window, &workspace, &agent_id).await.map(|dir| dir.display().to_string())
}

#[tauri::command]
async fn save_file(
    path: String,
    filename: String,
    body: Option<String>,
    ticket: String,
    app: AppHandle,
    shell: State<'_, Shell>,
) -> Result<desktop::Saved, String> {
    let ticket = shell.saves.ticket(ticket);
    let picker = app.clone();
    let name = desktop::safe_filename(&filename);
    let dest = tauri::async_runtime::spawn_blocking(move || {
        picker.dialog().file().set_file_name(name).blocking_save_file().and_then(|p| p.into_path().ok())
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(dest) = dest else {
        shell.saves.forget(ticket);
        return Ok(desktop::Saved::cancelled());
    };
    let backend = shell.sessions.backend();
    let work = async {
        if let Some(json) = body {
            let refused = desktop::save_posted(&*backend, &path, json, &dest).await?;
            return Ok(refused.map(desktop::Saved::Refused));
        }
        let (apps, key, asked, to) = (shell.apps.clone(), backend.browser_profile_key(), path.clone(), dest.clone());
        // Dropped with this future, which is how a save called off reaches the blocking write.
        let stop = SetOnDrop::default();
        let cancelled = stop.0.clone();
        let local = tauri::async_runtime::spawn_blocking(move || apps.download(&key, &asked, &to, &cancelled))
            .await
            .map_err(|e| e.to_string())?;
        match local {
            Some(saved) => saved.map_err(|e| e.to_string())?,
            None => desktop::save_file(&*backend, &path, &dest).await?,
        }
        Ok::<_, String>(None)
    };
    Ok(match shell.saves.run(ticket, work).await {
        Some(refused) => refused?.unwrap_or_else(|| desktop::Saved::done(&dest)),
        None => desktop::Saved::cancelled(),
    })
}

#[derive(Default)]
struct SetOnDrop(Arc<std::sync::atomic::AtomicBool>);

impl Drop for SetOnDrop {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Release);
    }
}

/// Calls off the save that was started with this ticket.
#[tauri::command]
fn save_cancel(ticket: String, shell: State<'_, Shell>) {
    shell.saves.cancel(&ticket);
}

/// Saves text the WebUI made itself (an exported theme), which has no server path for `save_file`.
#[tauri::command]
async fn save_text(text: String, filename: String, app: AppHandle) -> Result<(), String> {
    let name = desktop::safe_filename(&filename);
    tauri::async_runtime::spawn_blocking(move || {
        match app.dialog().file().set_file_name(name).blocking_save_file().and_then(|p| p.into_path().ok()) {
            Some(dest) => std::fs::write(dest, text).map_err(|e| e.to_string()),
            None => Ok(()),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn open_file(path: String, filename: String, app: AppHandle, shell: State<'_, Shell>) -> Result<(), String> {
    let file = desktop::open_file_path(&*shell.sessions.backend(), &path, &filename).await?;
    app.opener().open_path(file.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn notify(title: String, body: String, href: String, app: AppHandle, shell: State<'_, Shell>) -> Result<(), String> {
    // Desktop platforms do not report a click on a notification, so remember it and open the
    // notifications panel when the window next gains focus.
    let _ = href;
    shell.nav.note_notification();
    app.notification().builder().title(title).body(body).show().map_err(|e| e.to_string())
}

#[tauri::command]
async fn update_check(app: AppHandle) -> Result<Value, String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    match updater.check().await.map_err(|e| e.to_string())? {
        Some(update) => Ok(json!({ "available": true, "version": update.version, "notes": update.body })),
        None => Ok(json!({ "available": false })),
    }
}

/// Downloads, installs and relaunches, telling `progress` each stage so the window can show it:
/// `{ stage: "downloading", downloaded, total? }`, then `installing`, then `restarting`.
#[tauri::command]
async fn update_install(progress: Channel<Value>, app: AppHandle, shell: State<'_, Shell>) -> Result<(), String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    let Some(update) = updater.check().await.map_err(|e| e.to_string())? else { return Ok(()) };
    let mut downloaded: u64 = 0;
    // The updater reports every chunk; a few updates a second are enough to move a bar.
    let mut last_sent: Option<std::time::Instant> = None;
    let finished = progress.clone();
    update
        .download_and_install(
            |chunk, total| {
                downloaded += chunk as u64;
                let due = last_sent.is_none_or(|at| at.elapsed() >= std::time::Duration::from_millis(100));
                if due || total == Some(downloaded) {
                    last_sent = Some(std::time::Instant::now());
                    let _ = progress.send(json!({ "stage": "downloading", "downloaded": downloaded, "total": total }));
                }
            },
            move || {
                let _ = finished.send(json!({ "stage": "installing" }));
            },
        )
        .await
        .map_err(|e| e.to_string())?;
    let _ = progress.send(json!({ "stage": "restarting" }));
    shell.close_streams();
    close_agent_windows(&app);
    shell.engine.shutdown().await;
    app.restart();
}

// ---------------------------------------------------------------- the vizier-asset:// scheme

fn asset_response(status: u16, headers: Vec<(String, String)>, body: Vec<u8>) -> tauri::http::Response<Cow<'static, [u8]>> {
    let mut builder = tauri::http::Response::builder().status(status);
    // Only when the engine sent none: a second value reads as `*, *`, which fails every CORS
    // check, so an app frame's module scripts would not load.
    if !headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("access-control-allow-origin")) {
        builder = builder.header("access-control-allow-origin", "*");
    }
    for (name, value) in headers {
        builder = builder.header(name, value);
    }
    builder.body(Cow::Owned(body)).unwrap_or_else(|_| tauri::http::Response::new(Cow::Owned(vec![])))
}

/// For a web page in an agent's browser asking for the app's own content.
fn refused() -> tauri::http::Response<Cow<'static, [u8]>> {
    tauri::http::Response::builder()
        .status(403)
        .body(Cow::Borrowed(&b"refused"[..]))
        .unwrap_or_else(|_| tauri::http::Response::new(Cow::Borrowed(&[][..])))
}

// ---------------------------------------------------------------- entry point

/// The bundled Chromium. Its defaults are what the app wants: the sandbox wherever the platform
/// allows one, no remote debugging port (DevTools messages stay inside the process), and the
/// profile root at `{user cache}/rs.vizier.app/cef`, under which the agents' profiles live.
/// The agents' pages live in windows nobody sees while the card shows them. Chromium would
/// throttle a hidden page's timers and stop drawing its video, which freezes the card.
fn chromium() -> tauri_runtime_cef::Cef {
    tauri_runtime_cef::Cef::default().command_line_args([
        ("--disable-renderer-backgrounding", None::<String>),
        ("--disable-background-timer-throttling", None),
        ("--disable-backgrounding-occluded-windows", None),
    ])
}

/// Whether another Vizier holds Chromium's profile. Chromium allows one browser per profile: a
/// second launch hands its command line to the first and fails to start, and the runtime reports
/// that as a missing webview runtime. A lock left by a crash does not stop a launch, so a lock
/// here means a live instance.
fn already_running(identifier: &str) -> bool {
    let Some(root) = dirs::cache_dir().map(|cache| cache.join(identifier).join("cef")) else {
        return false;
    };
    // `SingletonLock` is a symlink on macOS and Linux; Windows holds `lockfile` open.
    ["SingletonLock", "lockfile"]
        .iter()
        .any(|name| std::fs::symlink_metadata(root.join(name)).is_ok())
}

/// This launch went to the running instance. A `vizier://` link reached it as an opened URL; a
/// plain launch did nothing there, so it is sent again as a link that brings the window forward.
/// On macOS a launch from the Dock or Finder reactivates the running app and never gets here.
#[cfg(not(target_os = "macos"))]
fn hand_over_launch() {
    let plain = !std::env::args().skip(1).any(|arg| arg.starts_with("vizier://"));
    if plain && let Err(e) = tauri_plugin_opener::open_url(FOCUS_LINK, None::<&str>) {
        tracing::warn!("could not bring the running Vizier forward: {e}");
    }
}

pub fn run() {
    let mut builder = tauri::Builder::default()
        .runtime(chromium())
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            focus_main(app);
            handle_urls(app, argv.iter().map(String::as_str));
            handle_paths(app, argv.iter().skip(1).map(String::as_str));
        }))
        .plugin(tauri_plugin_dialog::init())
        // The plugin's page script takes over every `target=_blank` click, in the agent's browser
        // too, where its command is refused and the link does nothing. The main window opens
        // such links from `on_new_window`.
        .plugin(tauri_plugin_opener::Builder::new().open_js_links_on_click(false).build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build());

    builder = builder.register_asynchronous_uri_scheme_protocol("vizier-asset", |ctx, request, responder| {
        if browser::guard::is_agent_window(ctx.webview_label()) {
            return responder.respond(refused());
        }
        let app = ctx.app_handle().clone();
        tauri::async_runtime::spawn(async move {
            let shell = app.state::<Shell>();
            let path = request
                .uri()
                .path_and_query()
                .map(|p| p.as_str().to_string())
                .unwrap_or_default();
            let range = request.headers().get("range").and_then(|v| v.to_str().ok()).map(str::to_string);
            let response = match ipc::asset(&*shell.sessions.backend(), request.method().as_str(), &path, range.as_deref()).await {
                Ok(reply) => asset_response(reply.status, reply.headers, reply.body),
                Err(_) => asset_response(503, vec![], b"engine_not_ready".to_vec()),
            };
            responder.respond(response);
        });
    });

    // An app's frame and its files, each frame under a folder of its own ticket.
    builder = builder.register_asynchronous_uri_scheme_protocol("vizier-app", |ctx, request, responder| {
        if browser::guard::is_agent_window(ctx.webview_label()) {
            return responder.respond(refused());
        }
        let app = ctx.app_handle().clone();
        tauri::async_runtime::spawn(async move {
            let shell = app.state::<Shell>();
            let path = request.uri().path().to_string();
            let range = request.headers().get("range").and_then(|v| v.to_str().ok()).map(str::to_string);
            let backend = shell.sessions.backend();
            let method = request.method().as_str();
            let reply = if method.eq_ignore_ascii_case("GET") {
                let (apps, key) = (shell.apps.clone(), backend.browser_profile_key());
                let (path, range) = (path.clone(), range.clone());
                tauri::async_runtime::spawn_blocking(move || apps.frame(&key, &path, range.as_deref()))
                    .await
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| AssetReply { status: 404, headers: vec![], body: vec![] })
            } else {
                AssetReply { status: 405, headers: vec![("allow".into(), "GET".into())], body: vec![] }
            };
            responder.respond(asset_response(reply.status, reply.headers, reply.body));
        });
    });

    // An HTML file of a project, with what it loads from there: in our own window, and in the browser.
    use crate::projects::frame::In;
    for (scheme, shown_in) in [("vizier-project", In::Frame), ("vizier-page", In::Browser)] {
        builder = builder.register_asynchronous_uri_scheme_protocol(scheme, move |ctx, request, responder| {
            // Each serves the windows it is for, so a framed page can't shed its policy.
            if browser::guard::is_agent_window(ctx.webview_label()) != (shown_in == In::Browser) {
                return responder.respond(refused());
            }
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn(async move {
                let shell = app.state::<Shell>();
                if !request.method().as_str().eq_ignore_ascii_case("GET") {
                    return responder.respond(asset_response(405, vec![("allow".into(), "GET".into())], vec![]));
                }
                let (projects, account, path) = (shell.projects.clone(), shell.sessions.backend().browser_profile_key(), request.uri().path().to_string());
                let reply = tauri::async_runtime::spawn_blocking(move || projects.frame(shown_in, &account, &path)).await.ok().flatten();
                responder.respond(reply.map_or_else(|| asset_response(404, vec![], vec![]), |r| asset_response(r.status, r.headers, r.body)));
            });
        });
    }

    #[cfg(debug_assertions)]
    let handler: Box<dyn Fn(tauri::ipc::Invoke<tauri::DynRuntime>) -> bool + Send + Sync> = Box::new(tauri::generate_handler![
        api, upload_begin, upload_part, upload_finish, upload_cancel, app_file_begin, app_file_part, app_file_inspect, app_file_add, app_file_discard, app_tool_declarations, app_tool_call, app_test_picture, project_tools, project_tool_call, project_tool_cancel, project_pick_folder, topic_open, topic_send, topic_close, inbox_open, inbox_close, desktop_state, desktop_accounts, desktop_account_probe, desktop_account_add,
        desktop_account_sign_in, desktop_account_switch, desktop_account_remember_route, desktop_account_sign_out,
        desktop_account_remove, desktop_account_apps, desktop_account_rename, desktop_account_trust_forget, desktop_account_certificates,
        desktop_local_setup, desktop_setup_owner,
        desktop_choose_owner, desktop_open_workspace, runtime_restart, desktop_quit,
        desktop_theme, desktop_settings_get,
        desktop_settings_set, shortcut::host::desktop_shortcut_get, shortcut::host::desktop_shortcut_set, desktop_ready, desktop_take_import, save_file, save_cancel, save_text, open_file, notify, update_check,
        update_install, runtime_debug_stop_scheduler, desktop_parity_capture,
        remote::commands::remote_host, remote::commands::remote_awake, remote::commands::remote_hosting,
        browser::commands::browser_call, browser::commands::browser_cancel, browser::commands::browser_watch, browser::commands::browser_watch_size, browser::commands::browser_unwatch,
        browser::commands::browser_status, browser::commands::browser_take_over,
        browser::commands::browser_hand_back, browser::commands::browser_close, browser::commands::browser_mute,
        browser::commands::browser_saved, browser::commands::browser_forget_signins, browser::commands::browser_input, browser::commands::browser_selection, browser::commands::browser_share, browser::commands::browser_tab,
        companion::commands::companion_status, companion::commands::companion_open, companion::commands::companion_end, companion::commands::companion_wanted,
        companion::commands::companion_begin, companion::commands::companion_abilities, companion::commands::companion_windows, companion::commands::companion_thumbnail,
        companion::commands::companion_share, companion::commands::companion_unshare, companion::commands::companion_call, companion::commands::companion_cancel, companion::commands::companion_answer,
        companion::commands::companion_stop, companion::commands::companion_message, companion::commands::companion_hide, companion::commands::companion_return,
        companion::commands::companion_size, companion::commands::companion_permission, companion::commands::companion_open_chat,
        agent_access::commands::agent_access_get, agent_access::commands::agent_access_set, agent_access::commands::agent_access_open_settings,
        speech::commands::speech_models, speech::commands::speech_status, speech::commands::speech_download, speech::commands::speech_cancel,
        speech::commands::speech_delete, speech::commands::speech_keep, speech::commands::speech_transcribe, speech::commands::speech_say
    ]);
    #[cfg(not(debug_assertions))]
    let handler: Box<dyn Fn(tauri::ipc::Invoke<tauri::DynRuntime>) -> bool + Send + Sync> = Box::new(tauri::generate_handler![
        api, upload_begin, upload_part, upload_finish, upload_cancel, app_file_begin, app_file_part, app_file_inspect, app_file_add, app_file_discard, app_tool_declarations, app_tool_call, app_test_picture, project_tools, project_tool_call, project_tool_cancel, project_pick_folder, topic_open, topic_send, topic_close, inbox_open, inbox_close, desktop_state, desktop_accounts, desktop_account_probe, desktop_account_add,
        desktop_account_sign_in, desktop_account_switch, desktop_account_remember_route, desktop_account_sign_out,
        desktop_account_remove, desktop_account_apps, desktop_account_rename, desktop_account_trust_forget, desktop_account_certificates,
        desktop_local_setup, desktop_setup_owner,
        desktop_choose_owner, desktop_open_workspace, runtime_restart, desktop_quit,
        desktop_theme, desktop_settings_get,
        desktop_settings_set, shortcut::host::desktop_shortcut_get, shortcut::host::desktop_shortcut_set, desktop_ready, desktop_take_import, save_file, save_cancel, save_text, open_file, notify, update_check,
        update_install,
        remote::commands::remote_host, remote::commands::remote_awake, remote::commands::remote_hosting,
        browser::commands::browser_call, browser::commands::browser_cancel, browser::commands::browser_watch, browser::commands::browser_watch_size, browser::commands::browser_unwatch,
        browser::commands::browser_status, browser::commands::browser_take_over,
        browser::commands::browser_hand_back, browser::commands::browser_close, browser::commands::browser_mute,
        browser::commands::browser_saved, browser::commands::browser_forget_signins, browser::commands::browser_input, browser::commands::browser_selection, browser::commands::browser_share, browser::commands::browser_tab,
        companion::commands::companion_status, companion::commands::companion_open, companion::commands::companion_end, companion::commands::companion_wanted,
        companion::commands::companion_begin, companion::commands::companion_abilities, companion::commands::companion_windows, companion::commands::companion_thumbnail,
        companion::commands::companion_share, companion::commands::companion_unshare, companion::commands::companion_call, companion::commands::companion_cancel, companion::commands::companion_answer,
        companion::commands::companion_stop, companion::commands::companion_message, companion::commands::companion_hide, companion::commands::companion_return,
        companion::commands::companion_size, companion::commands::companion_permission, companion::commands::companion_open_chat,
        agent_access::commands::agent_access_get, agent_access::commands::agent_access_set, agent_access::commands::agent_access_open_settings,
        speech::commands::speech_models, speech::commands::speech_status, speech::commands::speech_download, speech::commands::speech_cancel,
        speech::commands::speech_delete, speech::commands::speech_keep, speech::commands::speech_transcribe, speech::commands::speech_say
    ]);

    let builder = builder
        .invoke_handler(move |invoke| {
            // Pages the agent visits get none of the app's commands.
            if browser::guard::is_agent_window(invoke.message.webview_ref().label()) {
                invoke.resolver.reject("refused");
                return true;
            }
            handler(invoke)
        })
        .setup(|app| {
            let handle = app.handle().clone();
            let config_dir = app.path().app_config_dir()?;
            let data_dir = app.path().app_data_dir()?;
            let settings = DesktopSettings::load(&config_dir, &data_dir);
            let engine = Engine::new(config_dir.clone(), settings.clone());
            let sessions = Sessions::new(config_dir, engine.clone(), Box::new(Keychain));
            let h = handle.clone();
            sessions.on_change(Box::new(move |view| {
                let _ = h.emit("desktop://accounts", view);
                sync_local_inbox(&h);
            }));
            app.manage(Shell {
                engine: engine.clone(),
                sessions: sessions.clone(),
                topics: Arc::new(Topics::default()),
                inboxes: Arc::new(Inboxes::default()),
                nav: Arc::new(Navigator::default()),
                local_inbox: Arc::new(LocalInbox::default()),
                apps: Arc::new(AppsHost::new(data_dir.clone())),
                projects: Arc::new(ProjectsHost::new(data_dir.clone(), {
                    let h = handle.clone();
                    Box::new(move |event| {
                        let _ = h.emit("projects://changed", event);
                    })
                })),
                import: Default::default(),
                quitting: Default::default(),
                uploads: Arc::default(),
                saves: Default::default(),
            });

            // Engine state and web access changes go to the window as events.
            let (h, mut states) = (handle.clone(), engine.subscribe_state());
            tauri::async_runtime::spawn(async move {
                while let Ok(state) = states.recv().await {
                    let _ = h.emit("desktop://state", state.to_json());
                    sync_local_inbox(&h);
                }
            });
            let (h, mut web) = (handle.clone(), engine.subscribe_web_access());
            tauri::async_runtime::spawn(async move {
                while let Ok(status) = web.recv().await {
                    let _ = h.emit("desktop://web-access", &status);
                }
            });
            let browsers = BrowserManager::new(handle.clone(), engine.clone(), sessions.clone());
            browsers.start_housekeeping();
            app.manage(browsers);
            app.manage(engine.clone());
            app.manage(Remote::default());
            agent_access::commands::setup(&handle, engine.clone(), sessions.clone());
            companion::commands::setup(&handle, sessions.clone());
            speech::commands::setup(&handle, speech::library(&data_dir, &settings.workspace));
            shortcut::setup(&handle, engine.clone(), sessions.clone());
            // The engine runs only once This computer is set up (FR-004a); it keeps running while
            // a server account is active (FR-004).
            tauri::async_runtime::spawn(async move {
                if sessions.has_local() {
                    engine.start().await;
                }
                sessions.activate().await;
            });

            // Deep links: `vizier://…` focuses the window and navigates.
            #[cfg(any(target_os = "linux", all(debug_assertions, windows)))]
            let _ = app.deep_link().register_all();
            let h = handle.clone();
            app.deep_link().on_open_url(move |event| {
                let urls: Vec<String> = event.urls().iter().map(|u| u.to_string()).collect();
                handle_urls(&h, urls.iter().map(String::as_str));
            });

            // A file the app was opened with, on Windows and Linux.
            let args: Vec<String> = std::env::args().skip(1).collect();
            handle_paths(&handle, args.iter().map(String::as_str));

            // The main window is built here, not in tauri.conf.json, to guard navigation.
            let navigation_opener = handle.clone();
            let new_window_opener = handle.clone();
            let dev_url = app.config().build.dev_url.as_ref().map(|u| u.to_string());
            // Only Windows reads it back, to paint the caption (as in `desktop_theme`).
            let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::default());
            // The title bar shows the window's background, painted in the shell's colour.
            #[cfg(target_os = "macos")]
            let builder = builder
                .title_bar_style(tauri::TitleBarStyle::Transparent)
                .theme(Some(tauri::Theme::Dark))
                .background_color(tauri::window::Color(SHELL_DARK[0], SHELL_DARK[1], SHELL_DARK[2], 255));
            #[allow(unused_variables)]
            let window = builder
                .title("Vizier")
                .inner_size(1280.0, 800.0)
                .min_inner_size(900.0, 600.0)
                .disable_drag_drop_handler()
                .on_navigation(move |url| {
                    if desktop::navigation_allowed(url.as_str(), dev_url.as_deref()) {
                        return true;
                    }
                    if matches!(url.scheme(), "http" | "https" | "mailto") {
                        let _ = navigation_opener.opener().open_url(url.as_str(), None::<&str>);
                    }
                    false
                })
                .on_new_window(move |url, _features| {
                    if matches!(url.scheme(), "http" | "https" | "mailto" | "tel") {
                        let _ = new_window_opener.opener().open_url(url.as_str(), None::<&str>);
                    }
                    tauri::webview::NewWindowResponse::Deny
                })
                .build()?;
            // The default look is the dark shell; the WebUI repaints this if its theme is light.
            #[cfg(windows)]
            let _ = paint_caption(&window, true, None);

            // Tray: Open / Companion / Quit; a left click shows the window.
            let open = MenuItem::with_id(app, "open", "Open Vizier", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let companion_item = MenuItem::with_id(app, "companion", "Companion", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &companion_item, &quit_item])?;
            let mut tray = TrayIconBuilder::with_id(companion::commands::TRAY)
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" => focus_main(app),
                    "companion" => shortcut::open_companion(app),
                    "quit" => ask_to_quit(app),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                        focus_main(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            // Built ahead, hidden, so that summoning it only has to show it.
            companion::window::build(&handle)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            let app = window.app_handle();
            // An agent's browser window closing must not close the app or its streams.
            if browser::guard::is_agent_window(window.label()) {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    browser::handoff::closed_by_person(&app.state::<Arc<BrowserManager>>(), window.label());
                }
                return;
            }
            // The island closing must not close the app or the main window's streams either.
            if window.label() == ISLAND {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    companion::commands::end(app);
                }
                return;
            }
            let shell = app.state::<Shell>();
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    if shell.engine.settings().close_to_tray {
                        api.prevent_close();
                        let _ = window.hide();
                    } else {
                        api.prevent_close();
                        ask_to_quit(app);
                    }
                }
                WindowEvent::Focused(true) => {
                    if shell.local_inbox.answered() && shell.sessions.active_kind() == Some(AccountKind::Server) {
                        answer_local_notification(app);
                    } else if let Some(href) = shell.nav.on_focus() {
                        let _ = app.emit_to(MAIN, "desktop://navigate", json!({ "href": href }));
                    }
                }
                WindowEvent::Destroyed => {
                    shell.close_streams();
                }
                _ => {}
            }
        });
    let context = tauri::generate_context!();
    let identifier = context.config().identifier.clone();
    let app = match builder.build(context) {
        Ok(app) => app,
        Err(tauri::Error::Runtime(tauri_runtime::Error::WebviewRuntimeNotInstalled)) if already_running(&identifier) => {
            tracing::info!("Vizier is already running; this launch was handed to it");
            #[cfg(not(target_os = "macos"))]
            hand_over_launch();
            return;
        }
        Err(e) => panic!("error while building the vizier app: {e}"),
    };

    app.run(|app, event| {
        // macOS hands a file opened with the app over as an event, not an argument.
        #[cfg(target_os = "macos")]
        if let RunEvent::Opened { urls } = &event {
            for url in urls {
                if let Ok(path) = url.to_file_path()
                    && desktop::import_target(&path)
                {
                    open_import(app, path);
                }
            }
        }
        if let RunEvent::ExitRequested { api, .. } = event {
            let shell = app.state::<Shell>();
            // Closing the last window must not quit while close-to-tray keeps the engine up.
            if !shell.quitting.load(std::sync::atomic::Ordering::SeqCst) {
                api.prevent_exit();
            }
        }
    });
}

#[cfg(all(test, any(windows, target_os = "macos")))]
mod caption_tests {
    use super::{SHELL_DARK, rgb, shell_color};

    #[test]
    fn reads_rrggbb() {
        assert_eq!(rgb("#070708"), Some([0x07, 0x07, 0x08]));
        assert_eq!(rgb("#f1f1f3"), Some([0xF1, 0xF1, 0xF3]));
        assert_eq!(rgb("#1D2021"), Some([0x1D, 0x20, 0x21]));
    }

    #[test]
    fn refuses_anything_else() {
        for bad in ["", "#fff", "070708", "#07070g", "#0707080", "red", "#é70708"] {
            assert_eq!(rgb(bad), None, "{bad}");
        }
        assert_eq!(shell_color(true, Some("red")), SHELL_DARK);
    }
}

#[cfg(test)]
mod tests {
    use super::asset_response;

    #[test]
    fn a_reply_allows_any_origin_exactly_once() {
        let forwarded = vec![("access-control-allow-origin".to_string(), "*".to_string())];
        for headers in [forwarded, vec![]] {
            let response = asset_response(200, headers, vec![]);
            let values: Vec<_> = response.headers().get_all("access-control-allow-origin").iter().collect();
            assert_eq!(values, ["*"]);
        }
    }
}
