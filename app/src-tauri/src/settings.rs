//! Desktop-only settings, stored as `{app_config_dir}/desktop.json`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WebAccess {
    pub enabled: bool,
    pub allow_network: bool,
    pub port: u16,
}

impl Default for WebAccess {
    fn default() -> Self {
        Self {
            enabled: false,
            allow_network: false,
            port: 9999,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Updates {
    pub check_on_start: bool,
}

impl Default for Updates {
    fn default() -> Self {
        Self { check_on_start: true }
    }
}

/// How far Companion goes, from least to most.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Look at what is shared, and point.
    Point,
    /// Click and type through the program itself.
    Click,
    /// Borrow the mouse and the keyboard too.
    Borrow,
}

/// What agents may use on this computer, for every account and agent.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AgentAccess {
    pub browser: bool,
    pub companion: bool,
    /// Not decided yet when unset: see `agent_access::first_level`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<Level>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Default for AgentAccess {
    fn default() -> Self {
        Self { browser: true, companion: true, level: None, extra: serde_json::Map::new() }
    }
}

impl AgentAccess {
    /// For settings that can't be read: what the person chose is unknown, and it may have been off.
    fn off() -> Self {
        Self { browser: false, companion: false, ..Self::default() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DesktopSettings {
    pub workspace: PathBuf,
    /// workspace path -> bound owner user id
    pub bindings: HashMap<String, String>,
    pub close_to_tray: bool,
    pub web_access: WebAccess,
    pub updates: Updates,
    /// The public address people reach this Vizier at (`VizierConfig::base_url`). Nothing reads
    /// it yet; kept for sign-in redirects and push notifications. Applies at the next start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// The keys that open the companion from any program, as the WebUI writes them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub companion_shortcut: Option<String>,
    /// Names this installation to the conversations it lends its tools to in remote mode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote_host_id: Option<String>,
    /// The largest file, in MB, that may be attached on this computer; none by default, since
    /// the disk is the person's own. Set by hand in `desktop.json`; applies at the next start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_upload_mb: Option<u64>,
    pub agent_access: AgentAccess,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl DesktopSettings {
    pub fn defaults(app_data_dir: &Path) -> Self {
        Self {
            workspace: app_data_dir.join("workspace"),
            bindings: HashMap::new(),
            close_to_tray: true,
            web_access: WebAccess::default(),
            updates: Updates::default(),
            base_url: None,
            companion_shortcut: None,
            remote_host_id: None,
            max_upload_mb: None,
            agent_access: AgentAccess::default(),
            extra: serde_json::Map::new(),
        }
    }

    fn path(app_config_dir: &Path) -> PathBuf {
        app_config_dir.join("desktop.json")
    }

    /// Loads settings; a missing or unreadable file yields defaults. Only a missing one leaves
    /// agent access on.
    pub fn load(app_config_dir: &Path, app_data_dir: &Path) -> Self {
        let mut settings = Self::defaults(app_data_dir);
        match std::fs::read(Self::path(app_config_dir)) {
            Ok(bytes) => match serde_json::from_slice::<Self>(&bytes) {
                Ok(s) => settings = s,
                Err(err) => {
                    tracing::warn!("desktop.json is invalid, using defaults: {err}");
                    settings.agent_access = AgentAccess::off();
                }
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                tracing::warn!("cannot read desktop.json: {err}");
                settings.agent_access = AgentAccess::off();
            }
        }
        settings
    }

    /// Writes atomically (temp file + rename).
    pub fn save(&self, app_config_dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(app_config_dir)?;
        let path = Self::path(app_config_dir);
        let tmp = path.with_extension("json.tmp");
        let bytes = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, &path)
    }
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self::defaults(Path::new("."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loaded(file: Option<&str>) -> (tempfile::TempDir, DesktopSettings) {
        let dir = tempfile::tempdir().unwrap();
        if let Some(text) = file {
            std::fs::write(dir.path().join("desktop.json"), text).unwrap();
        }
        let settings = DesktopSettings::load(dir.path(), dir.path());
        (dir, settings)
    }

    #[test]
    fn agent_access_is_on_until_someone_turns_it_off() {
        for file in [None, Some("{}"), Some(r#"{ "agent_access": {} }"#)] {
            assert_eq!(loaded(file).1.agent_access, AgentAccess::default(), "{file:?}");
        }
        assert!(AgentAccess::default().browser && AgentAccess::default().companion);
        let chosen = loaded(Some(r#"{ "agent_access": { "browser": false, "level": "click" } }"#)).1.agent_access;
        assert_eq!((chosen.browser, chosen.companion, chosen.level), (false, true, Some(Level::Click)));
    }

    #[test]
    fn a_damaged_file_leaves_agent_access_off() {
        for file in ["{ \"agent_access\": { \"browser\"", "", r#"{ "agent_access": { "browser": "yes" } }"#] {
            let access = loaded(Some(file)).1.agent_access;
            assert!(!access.browser && !access.companion, "{file:?}");
        }
    }

    #[test]
    fn a_save_keeps_what_a_later_version_wrote() {
        let (dir, mut settings) = loaded(Some(r#"{ "later": 1, "agent_access": { "companion": false, "camera": true } }"#));
        settings.agent_access.browser = false;
        settings.save(dir.path()).unwrap();
        let written: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.path().join("desktop.json")).unwrap()).unwrap();
        assert_eq!(written["later"], 1);
        assert_eq!(written["agent_access"], serde_json::json!({ "browser": false, "companion": false, "camera": true }));
    }
}
