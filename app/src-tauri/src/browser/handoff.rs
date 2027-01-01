//! The person takes the browser over in the card, and hands it back. The browser's windows stay
//! hidden throughout: the card shows the page and replays the person's input on it.

use std::time::Instant;

use serde_json::{Value, json};
use tauri::Manager;

use super::{Hold, Key, manager::BrowserManager, tools};

pub fn take_over(manager: &BrowserManager, key: &Key) -> Result<(), tools::Fail> {
    manager.current_window(key).ok_or_else(tools::Fail::no_browser)?;
    {
        let mut registry = manager.registry();
        registry.touch(key, Instant::now());
        if let Some(browser) = registry.get_mut(key) {
            browser.drive();
        }
    }
    manager.apply_sound(key);
    Ok(())
}

/// Give the browser back to the agent.
fn release(manager: &BrowserManager, key: &Key) {
    {
        let mut registry = manager.registry();
        registry.touch(key, Instant::now());
        match registry.get_mut(key) {
            Some(browser) => {
                browser.hold = Hold::None;
                // What they ask about next is the page they are looking at.
                if browser.shared {
                    browser.follow_person();
                }
            }
            None => return,
        }
    }
    manager.apply_sound(key);
}

/// `{ page }` as the person left it. Also how a request to take over is declined.
pub async fn hand_back(manager: &BrowserManager, key: &Key) -> Value {
    release(manager, key);
    let page = match manager.current(key) {
        Some((_, page, tab)) => page.state().await.ok().map(|state| tools::page_json(&state, &tab)),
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
