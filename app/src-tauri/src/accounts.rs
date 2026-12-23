//! The accounts the app can show: This computer and any number of server accounts, one shown at
//! a time. Kept in `{app_config_dir}/accounts.json`; a server account's session lives only in
//! the OS credential store (FR-007), never in this file or in the window.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

/// The id of This computer's account.
pub const LOCAL: &str = "local";

/// The credential store's service name; each entry is named by the account id.
pub const CREDENTIAL_SERVICE: &str = "rs.vizier.app";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    Local,
    Server,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub kind: AccountKind,
    /// The name shown in the account menu.
    pub label: String,
    /// Server accounts: scheme, host and port, normalized by [`normalize_address`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    /// The role seen at the last successful connect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// The page this account last showed, so switching lands where the person left.
    #[serde(default = "root")]
    pub last_route: String,
    /// Hex SHA-256 of a certificate the person chose to trust (FR-025).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_cert_sha256: Option<String>,
    /// `time::stored` text.
    pub added_at: String,
}

fn root() -> String {
    "/".into()
}

impl Account {
    pub fn local() -> Self {
        Self {
            id: LOCAL.into(),
            kind: AccountKind::Local,
            label: "This computer".into(),
            base_url: None,
            username: None,
            user_id: None,
            role: None,
            last_route: root(),
            pinned_cert_sha256: None,
            added_at: vizier_core::time::stored_now(),
        }
    }

    pub fn server(base_url: String, username: String, user_id: String, role: Option<String>) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            kind: AccountKind::Server,
            label: host_of(&base_url).to_owned(),
            base_url: Some(base_url),
            username: Some(username),
            user_id: Some(user_id),
            role,
            last_route: root(),
            pinned_cert_sha256: None,
            added_at: vizier_core::time::stored_now(),
        }
    }

    /// `host[:port]` of a server account; empty for This computer.
    pub fn host(&self) -> &str {
        self.base_url.as_deref().map(host_of).unwrap_or_default()
    }
}

fn host_of(base_url: &str) -> &str {
    base_url.split_once("://").map_or(base_url, |(_, rest)| rest)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccountsFile {
    pub version: u32,
    /// The account shown at start; `None` on a fresh install, which shows the first-run choice.
    #[serde(default)]
    pub active: Option<String>,
    /// Menu order.
    #[serde(default)]
    pub order: Vec<String>,
    #[serde(default)]
    pub accounts: BTreeMap<String, Account>,
}

impl Default for AccountsFile {
    fn default() -> Self {
        Self { version: 1, active: None, order: vec![], accounts: BTreeMap::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountsError {
    /// The same server and username is already an account.
    Exists(String),
    Invalid(String),
    NotFound,
}

impl std::fmt::Display for AccountsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Exists(id) => write!(f, "that account is already saved ({id})"),
            Self::Invalid(why) => f.write_str(why),
            Self::NotFound => f.write_str("no such account"),
        }
    }
}

impl AccountsFile {
    fn path(config_dir: &Path) -> PathBuf {
        config_dir.join("accounts.json")
    }

    /// Loads the file. Without one, an install from before accounts existed (it has
    /// `desktop.json` or a workspace) gets This computer as its only, active account, so an
    /// upgrade lands where the person was (#82). A fresh install gets none.
    pub fn load(config_dir: &Path, workspace: &Path) -> Self {
        match std::fs::read(Self::path(config_dir)) {
            Ok(bytes) => match serde_json::from_slice::<Self>(&bytes) {
                Ok(file) => return file.repaired(),
                Err(e) => tracing::warn!("accounts.json is invalid, starting from the first run: {e}"),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => tracing::warn!("cannot read accounts.json: {e}"),
        }
        let mut file = Self::default();
        if config_dir.join("desktop.json").exists() || workspace.exists() {
            file.add_local();
            file.active = Some(LOCAL.into());
            // A failed write is retried at the next start; the upgrade is redone the same way.
            if let Err(e) = file.save(config_dir) {
                tracing::warn!("cannot save accounts.json after upgrading: {e}");
            }
        }
        file
    }

    /// Order and active point only at accounts that exist, and every account is in the order.
    fn repaired(mut self) -> Self {
        self.order.retain(|id| self.accounts.contains_key(id));
        for id in self.accounts.keys() {
            if !self.order.contains(id) {
                self.order.push(id.clone());
            }
        }
        if self.active.as_ref().is_some_and(|a| !self.accounts.contains_key(a)) {
            self.active = self.order.first().cloned();
        }
        self
    }

    /// Writes atomically (temp file + rename).
    pub fn save(&self, config_dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(config_dir)?;
        let path = Self::path(config_dir);
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?)?;
        std::fs::rename(&tmp, &path)
    }

    pub fn get(&self, id: &str) -> Option<&Account> {
        self.accounts.get(id)
    }

    pub fn active_account(&self) -> Option<&Account> {
        self.active.as_deref().and_then(|id| self.accounts.get(id))
    }

    pub fn has_local(&self) -> bool {
        self.accounts.contains_key(LOCAL)
    }

    /// Adds This computer, first in the menu. Adding it twice changes nothing.
    pub fn add_local(&mut self) {
        if !self.has_local() {
            self.accounts.insert(LOCAL.into(), Account::local());
            self.order.insert(0, LOCAL.into());
        }
    }

    /// Adds a server account, last in the menu; one per server and username (US5-6).
    pub fn add_server(&mut self, account: Account) -> Result<(), AccountsError> {
        if let Some(existing) = self.accounts.values().find(|a| {
            a.kind == AccountKind::Server && a.base_url == account.base_url && a.username == account.username
        }) {
            return Err(AccountsError::Exists(existing.id.clone()));
        }
        self.order.push(account.id.clone());
        self.accounts.insert(account.id.clone(), account);
        Ok(())
    }

    pub fn set_active(&mut self, id: &str) -> Result<(), AccountsError> {
        if !self.accounts.contains_key(id) {
            return Err(AccountsError::NotFound);
        }
        self.active = Some(id.into());
        Ok(())
    }

    /// The account to show instead of `leaving`: This computer first, then the next in the menu.
    pub fn fallback_from(&self, leaving: &str) -> Option<String> {
        if leaving != LOCAL && self.has_local() {
            return Some(LOCAL.into());
        }
        self.order.iter().find(|id| id.as_str() != leaving).cloned()
    }

    /// Removes an account, moving `active` first when it was this one. Removing This computer
    /// forgets the entry only; the workspace stays on disk.
    pub fn remove(&mut self, id: &str) -> Result<Account, AccountsError> {
        if self.active.as_deref() == Some(id) {
            self.active = self.fallback_from(id);
        }
        self.order.retain(|o| o != id);
        self.accounts.remove(id).ok_or(AccountsError::NotFound)
    }

    pub fn rename(&mut self, id: &str, label: &str) -> Result<(), AccountsError> {
        let label = label.trim();
        if label.is_empty() || label.chars().count() > 64 {
            return Err(AccountsError::Invalid("a name is 1 to 64 characters".into()));
        }
        let account = self.accounts.get_mut(id).ok_or(AccountsError::NotFound)?;
        account.label = label.to_owned();
        Ok(())
    }

    pub fn remember_route(&mut self, id: &str, route: &str) {
        if let Some(account) = self.accounts.get_mut(id)
            && route.starts_with('/')
        {
            account.last_route = route.to_owned();
        }
    }
}

/// A server address as typed, made into the base address the app talks to: scheme, host and
/// port, with any path, trailing slash or `/api/v1` dropped. Without a scheme, `https`, except
/// on this machine, where a server is plain HTTP (`just run` on `localhost:9999`).
pub fn normalize_address(input: &str) -> Result<String, AccountsError> {
    let input = input.trim();
    if input.is_empty() {
        return Err(AccountsError::Invalid("enter the server's address".into()));
    }
    let with_scheme = if input.contains("://") {
        input.to_owned()
    } else {
        let host = input.split(['/', '?']).next().unwrap_or_default();
        let host = host.rsplit_once(':').filter(|(h, p)| !h.ends_with(':') && p.chars().all(|c| c.is_ascii_digit())).map_or(host, |(h, _)| h);
        let host = host.trim_start_matches('[').trim_end_matches(']');
        let local = host.eq_ignore_ascii_case("localhost")
            || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback());
        format!("{}://{input}", if local { "http" } else { "https" })
    };
    let url = url::Url::parse(&with_scheme)
        .map_err(|_| AccountsError::Invalid(format!("{input} is not an address, like vizier.example.com")))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(AccountsError::Invalid("the address starts with https:// or http://".into()));
    }
    let host = url.host_str().filter(|h| !h.is_empty()).ok_or_else(|| {
        AccountsError::Invalid(format!("{input} has no server name, like vizier.example.com"))
    })?;
    let host = if host.contains(':') && !host.starts_with('[') { format!("[{host}]") } else { host.to_owned() };
    Ok(match url.port() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    })
}

/// Whether `base_url` is plain HTTP to another machine, where the password would cross the
/// network unencrypted (FR-026).
pub fn insecure_http(base_url: &str) -> bool {
    let Ok(url) = url::Url::parse(base_url) else { return false };
    if url.scheme() != "http" {
        return false;
    }
    match url.host() {
        Some(url::Host::Domain(d)) => !d.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => !ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => !ip.is_loopback(),
        None => true,
    }
}

/// What the shell knows about an account right now. Never saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountStatus {
    Ready,
    Starting,
    SignedOut,
    Unreachable,
    Incompatible,
    CertificateChanged,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Capabilities {
    pub apps: bool,
    pub features: Vec<String>,
    pub version: String,
}

/// One account as the window sees it (contracts/ipc-accounts.md).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AccountView {
    pub id: String,
    pub kind: AccountKind,
    pub label: String,
    pub host: Option<String>,
    /// Where people open this server in a browser, for links meant to leave the app.
    pub base_url: Option<String>,
    pub username: Option<String>,
    pub role: Option<String>,
    pub status: AccountStatus,
    pub reason: Option<String>,
    pub capabilities: Option<Capabilities>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AccountsView {
    pub active: Option<String>,
    pub accounts: Vec<AccountView>,
}

/// The live part of an account, kept beside the file.
#[derive(Debug, Clone, PartialEq)]
pub struct Live {
    pub status: AccountStatus,
    pub reason: Option<String>,
    pub capabilities: Option<Capabilities>,
}

impl Default for Live {
    fn default() -> Self {
        Self { status: AccountStatus::Starting, reason: None, capabilities: None }
    }
}

impl AccountsFile {
    pub fn view(&self, live: impl Fn(&str) -> Live) -> AccountsView {
        let accounts = self
            .order
            .iter()
            .filter_map(|id| self.accounts.get(id))
            .map(|a| {
                let Live { status, reason, capabilities } = live(&a.id);
                AccountView {
                    id: a.id.clone(),
                    kind: a.kind,
                    label: a.label.clone(),
                    host: (a.kind == AccountKind::Server).then(|| a.host().to_owned()),
                    base_url: a.base_url.clone(),
                    username: a.username.clone(),
                    role: a.role.clone(),
                    status,
                    reason,
                    capabilities,
                }
            })
            .collect();
        AccountsView { active: self.active.clone(), accounts }
    }
}

/// The OS credential store, one entry per account. Every call blocks briefly, so callers on the
/// async runtime wrap it in `spawn_blocking`.
pub mod credentials {
    use super::CREDENTIAL_SERVICE;

    fn entry(id: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(CREDENTIAL_SERVICE, id).map_err(|e| e.to_string())
    }

    pub fn get(id: &str) -> Result<Option<String>, String> {
        match entry(id)?.get_password() {
            Ok(token) => Ok(Some(token)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn set(id: &str, token: &str) -> Result<(), String> {
        entry(id)?.set_password(token).map_err(|e| e.to_string())
    }

    pub fn delete(id: &str) -> Result<(), String> {
        match entry(id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(n: &str, user: &str) -> Account {
        Account::server(format!("https://{n}.example.com"), user.into(), format!("u-{user}"), None)
    }

    #[test]
    fn addresses_are_normalized() {
        for (typed, base) in [
            ("vizier.example.com", "https://vizier.example.com"),
            ("vizier.example.com/", "https://vizier.example.com"),
            ("https://vizier.example.com/api/v1", "https://vizier.example.com"),
            ("http://home.lan:9999/chat/x?y=1", "http://home.lan:9999"),
            ("  localhost:9999 ", "http://localhost:9999"),
            ("127.0.0.1:9999/api/v1", "http://127.0.0.1:9999"),
            ("https://localhost:9999", "https://localhost:9999"),
            ("HTTPS://Vizier.Example.com", "https://vizier.example.com"),
            ("http://[::1]:8080", "http://[::1]:8080"),
        ] {
            assert_eq!(normalize_address(typed).as_deref(), Ok(base), "{typed}");
        }
        for bad in ["", "   ", "ftp://x", "https://"] {
            assert!(normalize_address(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn only_plain_http_off_this_machine_is_insecure() {
        assert!(insecure_http("http://home.lan:9999"));
        assert!(insecure_http("http://192.168.1.4"));
        assert!(!insecure_http("http://localhost:9999"));
        assert!(!insecure_http("http://127.0.0.1:9999"));
        assert!(!insecure_http("http://[::1]:9999"));
        assert!(!insecure_http("https://team.example.com"));
    }

    #[test]
    fn a_fresh_install_has_no_account_and_an_upgrade_has_this_computer() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().join("workspace");
        let fresh = AccountsFile::load(dir.path(), &workspace);
        assert_eq!(fresh.active, None);
        assert!(fresh.accounts.is_empty());
        assert!(!dir.path().join("accounts.json").exists(), "a fresh install writes nothing yet");

        std::fs::write(dir.path().join("desktop.json"), "{}").unwrap();
        let upgraded = AccountsFile::load(dir.path(), &workspace);
        assert_eq!(upgraded.active.as_deref(), Some(LOCAL));
        assert_eq!(upgraded.order, vec![LOCAL.to_owned()]);
        assert_eq!(AccountsFile::load(dir.path(), &workspace), upgraded, "saved, so it loads the same");
    }

    #[test]
    fn one_account_per_server_and_username() {
        let mut file = AccountsFile::default();
        let sam = server("team", "sam");
        file.add_server(sam.clone()).unwrap();
        file.add_server(server("team", "olive")).unwrap();
        assert_eq!(file.add_server(server("team", "sam")), Err(AccountsError::Exists(sam.id)));
        assert_eq!(file.order.len(), 2);
    }

    #[test]
    fn leaving_the_active_account_goes_to_this_computer_then_the_next() {
        let mut file = AccountsFile::default();
        let (a, b) = (server("a", "sam"), server("b", "sam"));
        file.add_server(a.clone()).unwrap();
        file.add_server(b.clone()).unwrap();
        file.add_local();
        assert_eq!(file.order[0], LOCAL, "This computer leads the menu");

        file.set_active(&a.id).unwrap();
        file.remove(&a.id).unwrap();
        assert_eq!(file.active.as_deref(), Some(LOCAL));

        file.remove(LOCAL).unwrap();
        assert_eq!(file.active.as_deref(), Some(b.id.as_str()));
        file.remove(&b.id).unwrap();
        assert_eq!(file.active, None, "with none left, the first-run choice");
    }

    #[test]
    fn routes_and_names_are_per_account() {
        let mut file = AccountsFile::default();
        file.add_local();
        let a = server("a", "sam");
        file.add_server(a.clone()).unwrap();
        file.remember_route(LOCAL, "/agents/atlas");
        file.remember_route(&a.id, "/settings/desktop");
        file.remember_route(&a.id, "https://elsewhere");
        assert_eq!(file.get(LOCAL).unwrap().last_route, "/agents/atlas");
        assert_eq!(file.get(&a.id).unwrap().last_route, "/settings/desktop");

        file.rename(&a.id, "  Work  ").unwrap();
        assert_eq!(file.get(&a.id).unwrap().label, "Work");
        assert!(file.rename(&a.id, " ").is_err());
        assert!(file.rename(&a.id, &"x".repeat(65)).is_err());
    }

    #[test]
    fn a_hand_edited_file_is_repaired_on_load() {
        let dir = tempfile::tempdir().unwrap();
        let a = server("a", "sam");
        let file = AccountsFile {
            version: 1,
            active: Some("gone".into()),
            order: vec!["gone".into()],
            accounts: [(a.id.clone(), a.clone())].into(),
        };
        file.save(dir.path()).unwrap();
        let loaded = AccountsFile::load(dir.path(), dir.path());
        assert_eq!(loaded.order, vec![a.id.clone()]);
        assert_eq!(loaded.active, Some(a.id));
    }

    #[test]
    fn the_view_follows_menu_order_and_names_the_host() {
        let mut file = AccountsFile::default();
        file.add_server(Account::server("http://home.lan:9999".into(), "sam".into(), "u".into(), Some("member".into())))
            .unwrap();
        file.add_local();
        let view = file.view(|_| Live { status: AccountStatus::Ready, ..Live::default() });
        assert_eq!(view.accounts[0].id, LOCAL);
        assert_eq!(view.accounts[0].host, None);
        assert_eq!(view.accounts[1].host.as_deref(), Some("home.lan:9999"));
        assert_eq!(view.accounts[1].label, "home.lan:9999");
        let json = serde_json::to_value(&view).unwrap();
        assert_eq!(json["accounts"][1]["status"], "ready");
        assert_eq!(json["accounts"][1]["kind"], "server");
    }
}
