//! What agents may do on this computer: use a web browser, and work with the person in Companion.
//! One choice for every account and agent, kept in the desktop settings and enforced here, in the
//! app; the page only shows it.

use serde::Deserialize;
use serde_json::Value;
use vizier_core::integrations::kinds::computer_use;

use crate::{
    backend::Backend,
    companion::Allowed,
    settings::{AgentAccess, Level},
};

/// What the person changed.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct Change {
    pub browser: Option<bool>,
    pub companion: Option<bool>,
    pub level: Option<Level>,
}

impl Change {
    pub fn apply(self, access: &mut AgentAccess) {
        access.browser = self.browser.unwrap_or(access.browser);
        access.companion = self.companion.unwrap_or(access.companion);
        access.level = self.level.or(access.level);
    }
}

impl From<Level> for Allowed {
    fn from(level: Level) -> Self {
        Self { click_and_type: level >= Level::Click, borrow_input: level == Level::Borrow }
    }
}

/// The level of someone who has not chosen one: the lowest that a Companion addon of the
/// account's agents allowed, back when each agent had its own, so that an update never allows
/// more. An error when the account can't say right now.
pub async fn first_level(backend: &dyn Backend) -> Result<Level, String> {
    let agents = backend.agent_ids().await.ok_or("the account did not answer")?;
    let mut lowest = Level::Borrow;
    for agent in agents {
        let agent: String = url::form_urlencoded::byte_serialize(agent.as_bytes()).collect();
        let path = format!("/agents/{agent}/integrations?family=addon");
        let reply = crate::ipc::api(backend, "GET", &path, None, vec![]).await.map_err(|e| e.message)?;
        match reply.status {
            200 => lowest = lowest.min(addon_level(&reply.body).unwrap_or(Level::Borrow)),
            // Gone meanwhile, or not this person's to see.
            403 | 404 => {}
            status => return Err(format!("the account answered {status}")),
        }
    }
    Ok(lowest)
}

/// What an agent's Companion addon allowed. One that was switched off limited nothing.
fn addon_level(body: &Value) -> Option<Level> {
    let data = &body["data"];
    let items = data["items"].as_array().or_else(|| data.as_array())?;
    let addon = items.iter().find(|i| i["kind"] == computer_use::ID && i["enabled"] == true)?;
    let on = |name: &str| addon["settings"][name].as_bool().unwrap_or(true);
    Some(match (on("click_and_type"), on("borrow_input")) {
        (false, _) => Level::Point,
        (true, false) => Level::Click,
        (true, true) => Level::Borrow,
    })
}

#[cfg(feature = "shell")]
pub mod commands {
    use std::sync::Arc;

    use serde_json::{Value, json};
    use tauri::{AppHandle, Emitter, Manager, State, Webview};

    use super::{Change, first_level};
    use crate::{
        browser::{
            guard::{ISLAND, MAIN, is_our_window},
            manager::BrowserManager,
        },
        companion,
        engine::Engine,
        sessions::Sessions,
        settings::{AgentAccess, Level},
    };

    pub struct Host {
        engine: Engine,
        sessions: Arc<Sessions>,
    }

    pub fn setup(app: &AppHandle, engine: Engine, sessions: Arc<Sessions>) {
        app.manage(Host { engine, sessions });
    }

    fn view(access: &AgentAccess) -> Value {
        json!({ "browser": access.browser, "companion": access.companion, "level": access.level })
    }

    fn announce(app: &AppHandle, access: &AgentAccess) {
        for window in [MAIN, ISLAND] {
            let _ = app.emit_to(window, "agent-access://changed", view(access));
        }
    }

    impl Host {
        pub fn companion_on(&self) -> bool {
            self.engine.agent_access().companion
        }

        /// The level, decided and kept if it was not yet.
        pub async fn level(&self, app: &AppHandle) -> Result<Level, String> {
            if let Some(level) = self.engine.agent_access().level {
                return Ok(level);
            }
            let account = self.sessions.active_id();
            let first = first_level(&*self.sessions.backend()).await?;
            if self.sessions.active_id() != account {
                return Err("the account was switched".into());
            }
            // The person may have chosen meanwhile.
            let kept = self.engine.set_agent_access(|a| a.level = a.level.or(Some(first))).map_err(|e| e.to_string())?;
            announce(app, &kept);
            Ok(kept.level.unwrap_or(first))
        }
    }

    fn from_us(webview: &Webview) -> Result<(), String> {
        if is_our_window(webview.label()) { Ok(()) } else { Err("refused".into()) }
    }

    /// Answers at once. A level that is not decided yet is asked for behind it, and announced.
    #[tauri::command]
    pub async fn agent_access_get(app: AppHandle, host: State<'_, Host>, webview: Webview) -> Result<Value, String> {
        from_us(&webview)?;
        let access = host.engine.agent_access();
        if access.level.is_none() {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = app.state::<Host>().level(&app).await {
                    tracing::debug!("Companion's level is not known yet: {e}");
                }
            });
        }
        Ok(view(&access))
    }

    /// Saves first, so what is turned off is off even when ending its use fails, and answers once
    /// that use is over.
    #[tauri::command]
    pub async fn agent_access_set(change: Change, app: AppHandle, host: State<'_, Host>, webview: Webview) -> Result<Value, String> {
        from_us(&webview)?;
        let access = host.engine.set_agent_access(|a| change.apply(a)).map_err(|e| format!("The settings could not be saved: {e}"))?;
        if !access.browser {
            app.state::<Arc<BrowserManager>>().turned_off().await;
        }
        let (h, level) = (app.clone(), access.level);
        let off = !access.companion;
        tauri::async_runtime::spawn_blocking(move || {
            if off {
                companion::commands::end(&h);
            } else if let Some(level) = level {
                h.state::<companion::commands::Host>().companion.limit(level.into());
            }
        })
        .await
        .map_err(|e| e.to_string())?;
        announce(&app, &access);
        Ok(view(&access))
    }

    /// The island's way to the page: it steps aside, and the main window comes forward on it.
    #[tauri::command]
    pub fn agent_access_open_settings(app: AppHandle, webview: Webview) -> Result<(), String> {
        from_us(&webview)?;
        companion::commands::end(&app);
        crate::shell::navigate(&app, "/settings/agent-access".into());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn each_level_allows_what_the_one_below_does_and_more() {
        let allowed = |level| Allowed::from(level);
        assert_eq!(allowed(Level::Point), Allowed::NOTHING);
        assert_eq!(allowed(Level::Click), Allowed { click_and_type: true, borrow_input: false });
        assert_eq!(allowed(Level::Borrow), Allowed { click_and_type: true, borrow_input: true });
    }

    #[test]
    fn a_change_leaves_the_rest_as_it_was() {
        let mut access = AgentAccess { browser: false, level: Some(Level::Click), ..Default::default() };
        Change { companion: Some(false), ..Default::default() }.apply(&mut access);
        assert_eq!((access.browser, access.companion, access.level), (false, false, Some(Level::Click)));
        Change { browser: Some(true), level: Some(Level::Point), ..Default::default() }.apply(&mut access);
        assert_eq!((access.browser, access.companion, access.level), (true, false, Some(Level::Point)));
    }

    #[test]
    fn an_old_addon_reads_as_a_level() {
        let level = |enabled: bool, settings: Value| {
            addon_level(&json!({ "data": { "items": [
                { "kind": "web_browser", "enabled": true, "settings": {} },
                { "kind": "computer_use", "enabled": enabled, "settings": settings },
            ] } }))
        };
        assert_eq!(level(true, json!({})), Some(Level::Borrow));
        assert_eq!(level(true, json!({ "borrow_input": false })), Some(Level::Click));
        assert_eq!(level(true, json!({ "click_and_type": false })), Some(Level::Point));
        assert_eq!(level(true, json!({ "click_and_type": false, "borrow_input": true })), Some(Level::Point));
        assert_eq!(level(false, json!({ "click_and_type": false })), None, "switched off, it limited nothing");
        assert_eq!(addon_level(&json!({ "data": { "items": [] } })), None);
    }
}
