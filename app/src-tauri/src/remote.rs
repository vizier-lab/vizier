//! Remote mode, as far as the shell has a part in it: who this computer is, whether it is kept
//! awake, and how many conversations it lends its tools to. The hosting itself is the window's.

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::awake::Awake;

const NAME_CHARS: usize = 64;

#[derive(Default)]
pub struct Remote {
    chats: AtomicUsize,
    awake: tokio::sync::Mutex<Option<Awake>>,
}

impl Remote {
    /// How many conversations use this computer now. Ending the app asks first unless it is none.
    pub fn chats(&self) -> usize {
        self.chats.load(Ordering::SeqCst)
    }

    pub fn set_chats(&self, chats: usize) {
        self.chats.store(chats, Ordering::SeqCst);
    }

    /// Hold the computer awake, or let it sleep again. `Err` says why the system refused.
    pub async fn keep_awake(&self, on: bool) -> Result<(), String> {
        let mut awake = self.awake.lock().await;
        if !on {
            *awake = None;
        } else if awake.is_none() {
            *awake = Some(crate::awake::hold().await?);
        }
        Ok(())
    }
}

/// This computer's name, as other devices show it.
pub fn computer_name() -> String {
    shown_name(&gethostname::gethostname().to_string_lossy())
}

fn shown_name(host: &str) -> String {
    let host = host.trim();
    let name: String = host
        .strip_suffix(".local")
        .unwrap_or(host)
        .chars()
        .filter(|c| !c.is_control())
        .take(NAME_CHARS)
        .collect();
    if name.trim().is_empty() { "My computer".into() } else { name }
}

#[cfg(feature = "shell")]
pub mod commands {
    use serde_json::{Value, json};
    use tauri::{State, Webview};

    use super::{Remote, computer_name};
    use crate::{browser::guard::MAIN, engine::Engine};

    /// The companion's window offers its own tools and hosts nothing.
    fn from_main_window(webview: &Webview) -> Result<(), String> {
        if webview.label() == MAIN { Ok(()) } else { Err("refused".into()) }
    }

    /// `{ host_id, name }`.
    #[tauri::command]
    pub fn remote_host(webview: Webview, engine: State<'_, Engine>) -> Result<Value, String> {
        from_main_window(&webview)?;
        Ok(json!({ "host_id": engine.remote_host_id(), "name": computer_name() }))
    }

    /// `{ held, reason? }`.
    #[tauri::command]
    pub async fn remote_awake(on: bool, webview: Webview, remote: State<'_, Remote>) -> Result<Value, String> {
        from_main_window(&webview)?;
        Ok(match remote.keep_awake(on).await {
            Ok(()) => json!({ "held": on }),
            Err(reason) => {
                tracing::warn!("the computer may go to sleep while remote mode is on: {reason}");
                json!({ "held": false, "reason": reason })
            }
        })
    }

    #[tauri::command]
    pub fn remote_hosting(chats: usize, webview: Webview, remote: State<'_, Remote>) -> Result<(), String> {
        from_main_window(&webview)?;
        remote.set_chats(chats);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_name_is_shown_without_what_only_the_network_needs() {
        assert_eq!(shown_name("Olives-MacBook-Pro.local"), "Olives-MacBook-Pro");
        assert_eq!(shown_name("DESKTOP-7\u{7}"), "DESKTOP-7");
        assert_eq!(shown_name(" \n"), "My computer");
        assert_eq!(shown_name(&"é".repeat(90)).chars().count(), NAME_CHARS);
    }
}
