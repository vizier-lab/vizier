//! The shortcut that summons the island from any program.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

pub const DEFAULT: &str = "Ctrl+Alt+Space";

/// What Settings shows about it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Status {
    pub keys: String,
    pub working: bool,
    /// Why it does not work, for the person.
    pub reason: Option<String>,
    /// The system chooses the keys, and Vizier only suggests them.
    pub by_system: bool,
}

#[derive(Default)]
pub struct Shortcuts {
    status: Mutex<Status>,
    #[cfg(target_os = "linux")]
    portal: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
}

fn note(app: &AppHandle, status: Status) {
    *app.state::<Shortcuts>().status.lock().unwrap_or_else(|e| e.into_inner()) = status;
}

pub fn status(app: &AppHandle) -> Status {
    app.state::<Shortcuts>().status.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// A combination that holds something down besides Shift, so that it is not taken from typing.
fn parse(keys: &str) -> Result<Shortcut, String> {
    use tauri_plugin_global_shortcut::Modifiers;
    let shortcut: Shortcut = keys.parse().map_err(|_| format!("{keys} is not a shortcut"))?;
    if !shortcut.mods.intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER) {
        return Err("Hold Ctrl, Alt or the system key with it".into());
    }
    Ok(shortcut)
}

/// Registers the saved shortcut when the app starts.
pub fn start(app: &AppHandle, keys: Option<String>) {
    let keys = keys.unwrap_or_else(|| DEFAULT.into());
    if let Err(reason) = set(app, &keys) {
        tracing::warn!("the companion's shortcut does not work: {reason}");
        note(app, Status { keys, working: false, reason: Some(reason), by_system: false });
    }
}

/// Uses `keys` from now on. On an error the shortcut in use stays.
pub fn set(app: &AppHandle, keys: &str) -> Result<(), String> {
    let shortcut = parse(keys)?;
    #[cfg(target_os = "linux")]
    if super::platform::linux::is_wayland() {
        portal::bind(app, keys.to_string(), &shortcut);
        return Ok(());
    }
    let before = status(app);
    if before.working && before.keys == keys {
        return Ok(());
    }
    let known = app.global_shortcut();
    known
        .on_shortcut(shortcut, |app, _, event| {
            if event.state == ShortcutState::Pressed {
                super::commands::toggle(app);
            }
        })
        .map_err(|e| {
            tracing::info!("the shortcut was refused: {e}");
            format!("Another app already uses {}", keys.replace('+', " + "))
        })?;
    if before.working
        && let Ok(old) = parse(&before.keys)
        && old != shortcut
    {
        let _ = known.unregister(old);
    }
    note(app, Status { keys: keys.into(), working: true, reason: None, by_system: false });
    Ok(())
}

/// Wayland: the desktop asks the person once and keeps the keys itself.
#[cfg(target_os = "linux")]
mod portal {
    use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
    use futures_util::StreamExt;
    use tauri::{AppHandle, Manager};
    use tauri_plugin_global_shortcut::{Modifiers, Shortcut};

    use super::{Shortcuts, Status, note};

    /// As the desktop entry specification writes it: `CTRL+ALT+space`.
    fn wanted(shortcut: &Shortcut) -> String {
        let mut out = String::new();
        for (held, name) in
            [(Modifiers::CONTROL, "CTRL+"), (Modifiers::ALT, "ALT+"), (Modifiers::SHIFT, "SHIFT+"), (Modifiers::SUPER, "LOGO+")]
        {
            if shortcut.mods.contains(held) {
                out.push_str(name);
            }
        }
        let key = shortcut.key.to_string();
        let key = key.strip_prefix("Key").or_else(|| key.strip_prefix("Digit")).unwrap_or(&key).to_ascii_lowercase();
        out + &key
    }

    pub fn bind(app: &AppHandle, keys: String, shortcut: &Shortcut) {
        let wanted = wanted(shortcut);
        let task = tauri::async_runtime::spawn({
            let app = app.clone();
            async move {
                if let Err(e) = listen(&app, &keys, &wanted).await {
                    tracing::info!("no shortcut from the desktop portal: {e}");
                    let reason = "This desktop does not let apps set a shortcut; use the tray icon".to_string();
                    note(&app, Status { keys, working: false, reason: Some(reason), by_system: true });
                }
            }
        });
        let state = app.state::<Shortcuts>();
        let mut running = state.portal.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(old) = running.replace(task) {
            old.abort();
        }
    }

    async fn listen(app: &AppHandle, keys: &str, wanted: &str) -> ashpd::Result<()> {
        let portal = GlobalShortcuts::new().await?;
        let session = portal.create_session(Default::default()).await?;
        let new = NewShortcut::new("companion", "Open the Vizier companion").preferred_trigger(wanted);
        let bound = portal.bind_shortcuts(&session, &[new], None, Default::default()).await?.response()?;
        let given = bound.shortcuts().first().map(|s| s.trigger_description().to_string()).filter(|t| !t.is_empty());
        note(app, Status { keys: given.unwrap_or_else(|| keys.to_string()), working: true, reason: None, by_system: true });
        let mut pressed = portal.receive_activated().await?;
        while let Some(event) = pressed.next().await {
            if event.shortcut_id() == "companion" {
                super::super::commands::toggle(app);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_never_takes_a_plain_key() {
        assert!(parse(DEFAULT).is_ok());
        assert!(parse("Super+Shift+K").is_ok());
        for keys in ["Space", "Shift+A", "", "Ctrl+", "Ctrl+Alt+Nonsense"] {
            assert!(parse(keys).is_err(), "{keys}");
        }
    }
}
