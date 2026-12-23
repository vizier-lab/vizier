//! The one shortcut that works from any program: it opens the companion. Its keys are written as
//! the WebUI writes them (`mod+shift+space`) and kept in the desktop settings; the person chooses
//! them, since they are taken from every other program.

/// The keys as the system's library reads them, or `None` for keys it can't be given.
pub fn accelerator(keys: &str) -> Option<String> {
    let mut parts: Vec<&str> = keys.split('+').collect();
    let key = parts.pop().filter(|k| !k.is_empty())?;
    let mut out = String::new();
    for held in parts {
        out.push_str(match held {
            "mod" => "CommandOrControl+",
            "ctrl" => "Control+",
            "win" => "Super+",
            "alt" => "Alt+",
            "shift" => "Shift+",
            _ => return None,
        });
    }
    out.push_str(if key == "plus" { "Equal" } else { key });
    Some(out)
}

/// The agent and topic of the conversation at a page of the WebUI. An app's conversation, opened
/// with its channel, is not one the companion can go on with.
pub fn chat_at(route: &str) -> Option<(&str, &str)> {
    let (path, query) = route.split_once('?').unwrap_or((route, ""));
    if query.contains("channel=") {
        return None;
    }
    let mut parts = path.strip_prefix('/')?.split('/');
    match (parts.next()?, parts.next()?, parts.next()?, parts.next()) {
        (agent, "chat", topic, None) if !agent.is_empty() && !topic.is_empty() && topic != "read" => Some((agent, topic)),
        _ => None,
    }
}

#[cfg(feature = "shell")]
pub use host::{Host, open_companion, setup};

#[cfg(feature = "shell")]
pub mod host {
    use std::sync::Mutex;

    use serde::Serialize;
    use tauri::{AppHandle, Manager, State, Webview};
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

    use super::{accelerator, chat_at};
    use crate::{
        browser::guard::is_our_window,
        companion::commands::{self as companion, Wanted},
        engine::Engine,
        sessions::Sessions,
    };

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Problem {
        /// Another program has the keys.
        Taken,
        /// Wayland gives no program keys that work outside its own windows.
        Unsupported,
    }

    #[derive(Debug, Clone, Serialize)]
    pub struct Status {
        keys: Option<String>,
        problem: Option<Problem>,
    }

    pub struct Host {
        engine: Engine,
        sessions: std::sync::Arc<Sessions>,
        /// Held while the keys change, so two changes don't cross.
        problem: Mutex<Option<Problem>>,
    }

    pub fn setup(app: &AppHandle, engine: Engine, sessions: std::sync::Arc<Sessions>) {
        let keys = engine.settings().companion_shortcut;
        app.manage(Host { engine, sessions, problem: Mutex::default() });
        let app = app.clone();
        // The library waits for the main thread, which is still setting up.
        tauri::async_runtime::spawn_blocking(move || listen(&app, keys.as_deref()));
    }

    fn on_wayland() -> bool {
        cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
    }

    /// Gives up the keys held before and asks the system for these. Never on the main thread.
    fn listen(app: &AppHandle, keys: Option<&str>) {
        let host = app.state::<Host>();
        let mut problem = host.problem.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = app.global_shortcut().unregister_all() {
            tracing::warn!("the global shortcut was not given up: {e}");
        }
        *problem = None;
        let Some(shortcut) = keys.and_then(accelerator).and_then(|a| a.parse::<Shortcut>().ok()) else { return };
        if on_wayland() {
            *problem = Some(Problem::Unsupported);
            return;
        }
        let pressed = app.global_shortcut().on_shortcut(shortcut, |app, _, event| {
            if event.state == ShortcutState::Pressed {
                open_companion(app);
            }
        });
        if let Err(e) = pressed {
            tracing::warn!("the global shortcut does not work: {e}");
            *problem = Some(Problem::Taken);
        }
    }

    /// Brings the open companion back, or opens it on the conversation the main window shows.
    /// Without either, the island asks which agent.
    pub fn open_companion(app: &AppHandle) {
        let host = app.state::<Host>();
        let shown = app
            .get_webview_window("main")
            .is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false));
        let route = host.sessions.active_id().and_then(|id| host.sessions.account(&id)).map(|a| a.last_route);
        let wanted = match route.as_deref().and_then(chat_at) {
            Some((agent, topic)) if shown && !companion::is_open(app) => Wanted { agent_id: Some(agent.into()), topic_id: Some(topic.into()) },
            _ => Wanted::default(),
        };
        companion::open(app, wanted);
    }

    fn status(host: &Host) -> Status {
        Status { keys: host.engine.settings().companion_shortcut, problem: *host.problem.lock().unwrap_or_else(|e| e.into_inner()) }
    }

    fn from_us(webview: &Webview) -> Result<(), String> {
        if is_our_window(webview.label()) { Ok(()) } else { Err("refused".into()) }
    }

    #[tauri::command]
    pub async fn desktop_shortcut_get(host: State<'_, Host>, webview: Webview) -> Result<Status, String> {
        from_us(&webview)?;
        Ok(status(&host))
    }

    /// Keeps the keys even where they don't work now, which the answer says: the other program
    /// may be gone the next time Vizier starts.
    #[tauri::command]
    pub async fn desktop_shortcut_set(keys: Option<String>, app: AppHandle, host: State<'_, Host>, webview: Webview) -> Result<Status, String> {
        from_us(&webview)?;
        if let Some(keys) = &keys
            && accelerator(keys).and_then(|a| a.parse::<Shortcut>().ok()).is_none()
        {
            return Err("These keys can’t be used outside Vizier. Choose other keys.".into());
        }
        host.engine.set_companion_shortcut(keys.clone());
        let h = app.clone();
        tauri::async_runtime::spawn_blocking(move || listen(&h, keys.as_deref())).await.map_err(|e| e.to_string())?;
        Ok(status(&host))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_library_reads_the_keys_the_page_writes() {
            for keys in ["mod+shift+space", "mod+alt+o", "ctrl+arrowup", "win+shift+1", "alt+/", "mod+,", "mod+plus", "f9"] {
                let written = accelerator(keys).unwrap();
                assert!(written.parse::<Shortcut>().is_ok(), "{keys} as {written}");
            }
            assert!(accelerator("mod+é").unwrap().parse::<Shortcut>().is_err());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_written_for_the_system() {
        assert_eq!(accelerator("mod+shift+space").as_deref(), Some("CommandOrControl+Shift+space"));
        assert_eq!(accelerator("mod+plus").as_deref(), Some("CommandOrControl+Equal"));
        assert_eq!(accelerator(""), None);
        assert_eq!(accelerator("hyper+a"), None);
    }

    #[test]
    fn only_an_agents_own_conversation_is_one_to_go_on_with() {
        assert_eq!(chat_at("/atlas/chat/q4"), Some(("atlas", "q4")));
        assert_eq!(chat_at("/atlas/chat/q4?at=u1"), Some(("atlas", "q4")));
        for other in ["/", "/atlas/chat", "/atlas/chat/read", "/atlas/chat/q4?channel=app__x", "/atlas/memory/q4", "/settings/desktop", "/apps/x/q4"] {
            assert_eq!(chat_at(other), None, "{other}");
        }
    }
}
