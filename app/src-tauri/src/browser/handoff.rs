//! The person takes the browser over, inside the app or in the browser's own window, and hands
//! it back.

use std::{sync::Arc, time::Instant};

use serde_json::{Value, json};
use tauri::{Manager, WebviewWindow};

use super::{Hold, Key, dock, manager::BrowserManager, page, tools};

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
            browser.hold = Hold::Driving;
        }
    }
    // The app shows the window inside itself, once its panel says where.
    if dock::SUPPORTED {
        return Ok(());
    }
    let failed = |e: tauri::Error| tools::Fail::new("unsupported", e.to_string());
    window.set_skip_taskbar(false).map_err(failed)?;
    window.show().map_err(failed)?;
    window.unminimize().map_err(failed)?;
    window.set_focus().map_err(failed)
}

/// Show the browser the person is driving in the app's panel, or move it with the panel.
pub fn show_in(manager: &Arc<BrowserManager>, key: &Key, area: dock::Area) {
    let Some((window, _)) = manager.current_window(key) else { return };
    let (browsers, key) = (manager.clone(), key.clone());
    manager.dock.place(&manager.app, window.label().to_string(), area, move || {
        browsers.registry().get(&key).is_some_and(|browser| browser.hold == Hold::Driving)
    });
}

/// The panel closed: the window is hidden, and the person still has the browser.
pub fn hide(manager: &BrowserManager, key: &Key) {
    let tabs = manager.registry().get(key).map(|browser| browser.tabs.clone()).unwrap_or_default();
    for tab in tabs {
        manager.dock.release(&manager.app, Some(tab.label));
    }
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
    for tab in tabs {
        if let Some(window) = manager.app.get_webview_window(&tab.label) {
            manager.dock.release(&manager.app, Some(tab.label));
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
