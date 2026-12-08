//! The person takes the browser over in its own window, and hands it back.

use std::time::Instant;

use serde_json::{Value, json};
use tauri::{Manager, WebviewWindow};

use super::{Hold, Key, manager::BrowserManager, page, tools};

fn put_away(window: &WebviewWindow) {
    let _ = window.hide();
    let _ = window.set_skip_taskbar(true);
}

pub fn take_over(manager: &BrowserManager, key: &Key) -> Result<(), tools::Fail> {
    let (window, _) = manager.current_window(key).ok_or_else(tools::Fail::no_browser)?;
    {
        let mut registry = manager.registry();
        registry.touch(key, Instant::now());
        if let Some(browser) = registry.get_mut(key) {
            browser.drive();
        }
    }
    manager.apply_sound(key);
    let failed = |e: tauri::Error| tools::Fail::new("unsupported", e.to_string());
    window.set_skip_taskbar(false).map_err(failed)?;
    window.show().map_err(failed)?;
    window.unminimize().map_err(failed)?;
    window.set_focus().map_err(failed)
}

/// Hide the browser's windows and give it back to the agent.
fn release(manager: &BrowserManager, key: &Key) {
    let tabs = {
        let mut registry = manager.registry();
        registry.touch(key, Instant::now());
        match registry.get_mut(key) {
            Some(browser) => {
                browser.hold = Hold::None;
                browser.tabs.clone()
            }
            None => return,
        }
    };
    manager.apply_sound(key);
    for tab in tabs {
        if let Some(window) = manager.app.get_webview_window(&tab.label) {
            put_away(&window);
        }
    }
}

/// `{ page }` as the person left it. Also how a request to take over is declined.
pub async fn hand_back(manager: &BrowserManager, key: &Key) -> Value {
    release(manager, key);
    let page = match manager.current_window(key) {
        Some((window, tab)) => page::state(&window, &manager.driver)
            .await
            .ok()
            .map(|page| tools::page_json(&page, &tab)),
        None => None,
    };
    json!({ "page": page })
}

/// The person closed a browser window by hand: that hands it back. The window stays, hidden.
pub fn closed_by_person(manager: &BrowserManager, window: &str) {
    let key = manager.registry().key_of_window(window);
    match key {
        Some(key) => release(manager, &key),
        None => {
            if let Some(window) = manager.app.get_webview_window(window) {
                let _ = window.destroy();
            }
        }
    }
}
