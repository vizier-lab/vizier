//! The accounts in use: the saved list, what each one's status is right now, and the backend of
//! the active one. The shell's `desktop_account_*` commands are thin wrappers over this; it has
//! no Tauri types, so it is tested on its own.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex, Weak},
    time::Duration,
};

use serde::Serialize;

use crate::{
    accounts::{
        self, Account, AccountKind, AccountStatus, AccountView, AccountsError, AccountsFile, AccountsView, Capabilities,
        LOCAL, Live, credentials,
    },
    backend::{
        ActiveBackend, Backend, Unavailable,
        remote::{self, Probe, Remote},
        tls::Trust,
    },
    engine::Engine,
};

/// A refusal from an account command: `{ code, message, detail? }` (contracts/ipc-accounts.md).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AccountError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<serde_json::Value>,
}

impl AccountError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self { code: code.into(), message: message.into(), detail: None }
    }
}

impl From<AccountsError> for AccountError {
    fn from(e: AccountsError) -> Self {
        match &e {
            AccountsError::Exists(id) => Self {
                detail: Some(serde_json::json!({ "id": id })),
                ..Self::new("account_exists", "You've already added this account")
            },
            AccountsError::Invalid(_) => Self::new("invalid", e.to_string()),
            AccountsError::NotFound => Self::new("not_found", e.to_string()),
        }
    }
}

/// Where a session token is kept. The OS credential store in the app; a map in tests.
pub trait TokenStore: Send + Sync {
    fn get(&self, id: &str) -> Result<Option<String>, String>;
    fn set(&self, id: &str, token: &str) -> Result<(), String>;
    fn delete(&self, id: &str) -> Result<(), String>;
}

/// The OS credential store (FR-007).
pub struct Keychain;

impl TokenStore for Keychain {
    fn get(&self, id: &str) -> Result<Option<String>, String> {
        credentials::get(id)
    }
    fn set(&self, id: &str, token: &str) -> Result<(), String> {
        credentials::set(id, token)
    }
    fn delete(&self, id: &str) -> Result<(), String> {
        credentials::delete(id)
    }
}

/// Called with the new list whenever any account's status, name or order changes.
pub type OnChange = Box<dyn Fn(AccountsView) + Send + Sync>;

pub struct Sessions {
    me: Weak<Sessions>,
    config_dir: PathBuf,
    engine: Engine,
    file: Mutex<AccountsFile>,
    live: Mutex<HashMap<String, Live>>,
    /// Sessions the credential store refused to keep: this run only.
    unsaved: Mutex<HashMap<String, String>>,
    tokens: Box<dyn TokenStore>,
    active: ActiveBackend,
    on_change: Mutex<Option<OnChange>>,
    /// Accounts with a reconnect loop running, so a burst of failures starts only one.
    watching: Mutex<HashSet<String>>,
}

/// How long the reconnect loop waits between tries: quick at first, then every 30 s, close to the
/// WebUI's own socket backoff so the account and its streams come back together.
const RECONNECT: [u64; 6] = [1, 2, 3, 5, 10, 30];

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Sessions {
    pub fn new(config_dir: PathBuf, engine: Engine, tokens: Box<dyn TokenStore>) -> Arc<Self> {
        let file = AccountsFile::load(&config_dir, &engine.settings().workspace);
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            config_dir,
            engine,
            file: Mutex::new(file),
            live: Mutex::new(HashMap::new()),
            unsaved: Mutex::new(HashMap::new()),
            tokens,
            active: ActiveBackend::new(Arc::new(Unavailable)),
            on_change: Mutex::new(None),
            watching: Mutex::new(HashSet::new()),
        })
    }

    pub fn on_change(&self, f: OnChange) {
        *lock(&self.on_change) = Some(f);
    }

    /// The active account's backend. Every request reads it once.
    pub fn backend(&self) -> Arc<dyn Backend> {
        self.active.get()
    }

    pub fn has_local(&self) -> bool {
        lock(&self.file).has_local()
    }

    pub fn active_id(&self) -> Option<String> {
        lock(&self.file).active.clone()
    }

    pub fn active_kind(&self) -> Option<AccountKind> {
        lock(&self.file).active_account().map(|a| a.kind)
    }

    /// The account list as the window sees it. This computer's status follows the engine's.
    pub fn view(&self) -> AccountsView {
        let live = lock(&self.live).clone();
        let engine = self.engine.state();
        lock(&self.file).view(|id| {
            if id == LOCAL {
                let json = engine.to_json();
                let status = match json["state"].as_str() {
                    Some("ready") => AccountStatus::Ready,
                    Some("failed" | "locked") => AccountStatus::Unavailable,
                    _ => AccountStatus::Starting,
                };
                let reason = match json["state"].as_str() {
                    Some("failed") => Some(
                        json["detail"]["error"].as_str().map_or("Vizier on this computer stopped".into(), |e| {
                            format!("Vizier on this computer stopped: {e}")
                        }),
                    ),
                    Some("locked") => Some("This computer's workspace is open in another Vizier".into()),
                    _ => None,
                };
                return Live { status, reason, capabilities: None };
            }
            live.get(id).cloned().unwrap_or_default()
        })
    }

    pub fn account_view(&self, id: &str) -> Option<AccountView> {
        self.view().accounts.into_iter().find(|a| a.id == id)
    }

    fn changed(&self) {
        let view = self.view();
        if let Some(f) = lock(&self.on_change).as_ref() {
            f(view);
        }
    }

    fn set_live(&self, id: &str, status: AccountStatus, reason: Option<String>, capabilities: Option<Capabilities>) {
        let mut live = lock(&self.live);
        let entry = live.entry(id.to_owned()).or_default();
        entry.status = status;
        entry.reason = reason;
        if capabilities.is_some() {
            entry.capabilities = capabilities;
        }
        drop(live);
        self.changed();
    }

    fn save(&self, file: &AccountsFile) {
        // A failed write keeps working in memory and is retried with the next change.
        if let Err(e) = file.save(&self.config_dir) {
            tracing::warn!("cannot save accounts.json: {e}");
        }
    }

    fn token(&self, id: &str) -> Option<String> {
        if let Some(token) = lock(&self.unsaved).get(id) {
            return Some(token.clone());
        }
        match self.tokens.get(id) {
            Ok(token) => token,
            Err(e) => {
                tracing::warn!("the credential store could not be read: {e}");
                None
            }
        }
    }

    fn keep_token(&self, id: &str, token: &str) -> Option<String> {
        match self.tokens.set(id, token) {
            Ok(()) => None,
            Err(e) => {
                tracing::warn!("the credential store refused the session: {e}");
                lock(&self.unsaved).insert(id.to_owned(), token.to_owned());
                Some("This computer can't remember the sign-in, so you'll be asked for the password next time".into())
            }
        }
    }

    fn forget_token(&self, id: &str) {
        lock(&self.unsaved).remove(id);
        if let Err(e) = self.tokens.delete(id) {
            tracing::warn!("the credential store could not forget a session: {e}");
        }
    }

    /// The session behind `id` ended on the server: forget it and mark the account signed out.
    pub fn signed_out(&self, id: &str) {
        self.forget_token(id);
        self.set_live(id, AccountStatus::SignedOut, None, None);
    }

    /// Connects the active account and makes its backend the one requests go to. This computer
    /// is the engine; a server account is checked (version, certificate, session) first, and an
    /// account that can't serve gets a backend that answers `503`.
    pub async fn activate(&self) {
        let Some(account) = lock(&self.file).active_account().cloned() else {
            self.active.set(Arc::new(Unavailable));
            return;
        };
        match account.kind {
            AccountKind::Local => self.active.set(Arc::new(self.engine.clone())),
            AccountKind::Server => {
                let backend = self.connect(&account).await;
                // Only if it is still the active one: a switch may have happened meanwhile.
                if self.active_id().as_deref() == Some(account.id.as_str()) {
                    self.active.set(backend);
                    if self.status(&account.id) == AccountStatus::Unreachable {
                        self.watch(&account.id);
                    }
                }
            }
        }
    }

    async fn connect(&self, account: &Account) -> Arc<dyn Backend> {
        let id = account.id.clone();
        let Some(base_url) = account.base_url.clone() else { return Arc::new(Unavailable) };
        self.set_live(&id, AccountStatus::Starting, None, None);
        let probe = remote::probe(&base_url, account.pinned_cert_sha256.clone()).await;
        let capabilities = match probe {
            Probe::Ok { version, apps, features, .. } => Capabilities { apps, features, version },
            Probe::Refused(r) => {
                let status = match r.code {
                    "incompatible_server" => AccountStatus::Incompatible,
                    "certificate_changed" => AccountStatus::CertificateChanged,
                    _ => AccountStatus::Unreachable,
                };
                self.set_live(&id, status, Some(r.message), None);
                return Arc::new(Unavailable);
            }
        };
        let Some(token) = self.token(&id) else {
            self.set_live(&id, AccountStatus::SignedOut, None, Some(capabilities));
            return Arc::new(Unavailable);
        };
        let trust = match Trust::new(account.pinned_cert_sha256.clone()) {
            Ok(t) => t,
            Err(e) => {
                self.set_live(&id, AccountStatus::Unreachable, Some(e), Some(capabilities));
                return Arc::new(Unavailable);
            }
        };
        let me = remote::client(&trust).map_err(|message| remote::SignInError { code: "unreachable", message });
        let me = match me {
            Ok(http) => remote::who(&http, &base_url, &token).await,
            Err(e) => Err(e),
        };
        match me {
            Ok(me) => {
                {
                    let mut file = lock(&self.file);
                    if let Some(a) = file.accounts.get_mut(&id) {
                        a.role = me.role;
                    }
                    self.save(&file);
                }
                let weak = self.me.clone();
                let on_401 = {
                    let id = id.clone();
                    Arc::new(move || {
                        if let Some(sessions) = weak.upgrade() {
                            sessions.signed_out(&id);
                        }
                    })
                };
                let on_health = {
                    let (weak, id) = (self.me.clone(), id.clone());
                    Arc::new(move |answered: bool| {
                        if let Some(sessions) = weak.upgrade() {
                            sessions.health(&id, answered);
                        }
                    })
                };
                match Remote::new(base_url, token, trust, on_401).map(|r| r.with_health(on_health).with_user(me.user_id.clone())) {
                    Ok(remote) => {
                        self.set_live(&id, AccountStatus::Ready, None, Some(capabilities));
                        Arc::new(remote)
                    }
                    Err(e) => {
                        self.set_live(&id, AccountStatus::Unreachable, Some(e), Some(capabilities));
                        Arc::new(Unavailable)
                    }
                }
            }
            Err(e) if e.code == "signed_out" => {
                self.forget_token(&id);
                self.set_live(&id, AccountStatus::SignedOut, None, Some(capabilities));
                Arc::new(Unavailable)
            }
            Err(e) => {
                self.set_live(&id, AccountStatus::Unreachable, Some(e.message), Some(capabilities));
                Arc::new(Unavailable)
            }
        }
    }

    fn status(&self, id: &str) -> AccountStatus {
        lock(&self.live).get(id).map_or(AccountStatus::Starting, |l| l.status)
    }

    /// A request to a signed-in server answered, or didn't: flips the account between Ready and
    /// Unreachable, and starts reconnecting while it is down.
    fn health(&self, id: &str, answered: bool) {
        match (self.status(id), answered) {
            (AccountStatus::Ready, false) => {
                let host = lock(&self.file).get(id).map(|a| a.host().to_owned()).unwrap_or_default();
                self.set_live(id, AccountStatus::Unreachable, Some(format!("Vizier can't reach {host}")), None);
                self.watch(id);
            }
            (AccountStatus::Unreachable, true) => self.set_live(id, AccountStatus::Ready, None, None),
            _ => {}
        }
    }

    /// Tries the active account's server again with a growing pause until it answers, then
    /// connects it afresh. Stops when the account is no longer active or no longer unreachable.
    fn watch(&self, id: &str) {
        if !lock(&self.watching).insert(id.to_owned()) {
            return;
        }
        let (weak, id) = (self.me.clone(), id.to_owned());
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            lock(&self.watching).remove(&id);
            return;
        };
        runtime.spawn(async move {
            let mut attempt = 0;
            loop {
                tokio::time::sleep(Duration::from_secs(RECONNECT[attempt.min(RECONNECT.len() - 1)])).await;
                attempt += 1;
                let Some(sessions) = weak.upgrade() else { return };
                let account = lock(&sessions.file).get(&id).cloned();
                let still = sessions.active_id().as_deref() == Some(id.as_str())
                    && sessions.status(&id) == AccountStatus::Unreachable;
                let (Some(account), true) = (account, still) else { break };
                let Some(base_url) = account.base_url.clone() else { break };
                if remote::probe(&base_url, account.pinned_cert_sha256.clone()).await.is_ok() {
                    let backend = sessions.connect(&account).await;
                    if sessions.active_id().as_deref() == Some(id.as_str()) {
                        sessions.active.set(backend);
                    }
                    if sessions.status(&id) != AccountStatus::Unreachable {
                        break;
                    }
                }
            }
            if let Some(sessions) = weak.upgrade() {
                lock(&sessions.watching).remove(&id);
            }
        });
    }

    /// Checks an address before credentials are asked for.
    pub async fn probe(&self, address: &str) -> Probe {
        remote::probe(address, None).await
    }

    /// Signs in to a new server account, saves it and makes it active (the window then reloads).
    pub async fn add(
        &self,
        address: &str,
        username: &str,
        password: &str,
        trust_sha256: Option<String>,
        allow_insecure_http: bool,
    ) -> Result<AccountView, AccountError> {
        let base_url = accounts::normalize_address(address)?;
        if accounts::insecure_http(&base_url) && !allow_insecure_http {
            return Err(AccountError::new(
                "insecure_http_refused",
                "This server doesn't use HTTPS; confirm before signing in",
            ));
        }
        let probe = remote::probe(&base_url, trust_sha256.clone()).await;
        if let Probe::Refused(r) = probe {
            return Err(AccountError {
                detail: serde_json::to_value(&r).ok(),
                ..AccountError::new(r.code, r.message)
            });
        }
        let trust = Trust::new(trust_sha256.clone()).map_err(|e| AccountError::new("unreachable", e))?;
        let (token, me) = remote::sign_in(&base_url, &trust, username, password)
            .await
            .map_err(|e| AccountError::new(e.code, e.message))?;
        let mut account = Account::server(base_url, me.username, me.user_id, me.role);
        account.pinned_cert_sha256 = trust_sha256;
        let id = account.id.clone();
        {
            let mut file = lock(&self.file);
            file.add_server(account)?;
            file.set_active(&id)?;
            self.save(&file);
        }
        let reason = self.keep_token(&id, &token);
        if reason.is_some() {
            self.set_live(&id, AccountStatus::Starting, reason, None);
        }
        self.activate().await;
        self.account_view(&id).ok_or_else(|| AccountError::new("not_found", "the account was not saved"))
    }

    /// Signs a signed-out server account back in; the username is the account's own.
    pub async fn sign_in(&self, id: &str, password: &str, trust_sha256: Option<String>) -> Result<AccountView, AccountError> {
        let account = lock(&self.file).get(id).cloned().ok_or(AccountsError::NotFound)?;
        let (Some(base_url), Some(username)) = (account.base_url.clone(), account.username.clone()) else {
            return Err(AccountError::new("invalid", "This computer has no sign-in"));
        };
        let pin = trust_sha256.or(account.pinned_cert_sha256.clone());
        let trust = Trust::new(pin.clone()).map_err(|e| AccountError::new("unreachable", e))?;
        let (token, _) = remote::sign_in(&base_url, &trust, &username, password)
            .await
            .map_err(|e| AccountError::new(e.code, e.message))?;
        {
            let mut file = lock(&self.file);
            if let Some(a) = file.accounts.get_mut(id) {
                a.pinned_cert_sha256 = pin;
            }
            self.save(&file);
        }
        self.keep_token(id, &token);
        if self.active_id().as_deref() == Some(id) {
            self.activate().await;
        } else {
            self.set_live(id, AccountStatus::Ready, None, None);
        }
        self.account_view(id).ok_or_else(|| AccountError::new("not_found", "no such account"))
    }

    /// Makes `id` active and returns the page it was last showing. A signed-out account is not
    /// switched to: the window asks for its password first. An unreachable one is.
    pub async fn switch(&self, id: &str) -> Result<String, AccountError> {
        let account = lock(&self.file).get(id).cloned().ok_or(AccountsError::NotFound)?;
        if account.kind == AccountKind::Server && self.token(id).is_none() {
            self.set_live(id, AccountStatus::SignedOut, None, None);
            return Err(AccountError::new("signed_out", format!("Sign in to {} again", account.label)));
        }
        {
            let mut file = lock(&self.file);
            file.set_active(id)?;
            self.save(&file);
        }
        self.activate().await;
        self.changed();
        Ok(account.last_route)
    }

    /// Connects the active account again unless it is already working.
    pub async fn reconnect_active(&self) {
        let Some(id) = self.active_id() else { return };
        if self.active_kind() == Some(AccountKind::Server) && self.status(&id) != AccountStatus::Ready {
            self.activate().await;
        }
    }

    pub fn remember_route(&self, route: &str) {
        let mut file = lock(&self.file);
        if let Some(id) = file.active.clone() {
            file.remember_route(&id, route);
            self.save(&file);
        }
    }

    /// Forgets the session on this machine. If it was the active account, moves to another first.
    pub async fn sign_out(&self, id: &str) -> Result<(), AccountError> {
        self.leave_if_active(id).await?;
        self.signed_out(id);
        Ok(())
    }

    /// Removes the account and its session. This computer's workspace stays on disk.
    pub fn account(&self, id: &str) -> Option<Account> {
        lock(&self.file).get(id).cloned()
    }

    pub async fn remove(&self, id: &str) -> Result<Account, AccountError> {
        self.leave_if_active(id).await?;
        let removed = {
            let mut file = lock(&self.file);
            let removed = file.remove(id)?;
            self.save(&file);
            removed
        };
        self.forget_token(id);
        lock(&self.live).remove(id);
        self.changed();
        Ok(removed)
    }

    async fn leave_if_active(&self, id: &str) -> Result<(), AccountError> {
        if self.active_id().as_deref() != Some(id) {
            return Ok(());
        }
        let next = {
            let mut file = lock(&self.file);
            file.active = file.fallback_from(id);
            self.save(&file);
            file.active.clone()
        };
        if next.is_some() {
            self.activate().await;
        } else {
            self.active.set(Arc::new(Unavailable));
        }
        Ok(())
    }

    pub fn rename(&self, id: &str, label: &str) -> Result<(), AccountError> {
        {
            let mut file = lock(&self.file);
            file.rename(id, label)?;
            self.save(&file);
        }
        self.changed();
        Ok(())
    }

    pub fn trust_forget(&self, id: &str) -> Result<(), AccountError> {
        {
            let mut file = lock(&self.file);
            let account = file.accounts.get_mut(id).ok_or(AccountsError::NotFound)?;
            account.pinned_cert_sha256 = None;
            self.save(&file);
        }
        self.changed();
        Ok(())
    }

    /// The trusted certificates, for Settings › Desktop: (account id, host, fingerprint).
    pub fn pinned(&self) -> Vec<(String, String, String)> {
        let file = lock(&self.file);
        file.order
            .iter()
            .filter_map(|id| file.get(id))
            .filter_map(|a| a.pinned_cert_sha256.clone().map(|pin| (a.id.clone(), a.host().to_owned(), pin)))
            .collect()
    }

    /// Adds This computer and makes it active. The caller starts the engine.
    pub async fn setup_local(&self) {
        {
            let mut file = lock(&self.file);
            file.add_local();
            file.active = Some(LOCAL.into());
            self.save(&file);
        }
        self.activate().await;
        self.changed();
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Tokens in memory, for tests.
    #[derive(Default)]
    pub struct MemoryTokens(pub Mutex<HashMap<String, String>>);

    impl TokenStore for MemoryTokens {
        fn get(&self, id: &str) -> Result<Option<String>, String> {
            Ok(lock(&self.0).get(id).cloned())
        }
        fn set(&self, id: &str, token: &str) -> Result<(), String> {
            lock(&self.0).insert(id.into(), token.into());
            Ok(())
        }
        fn delete(&self, id: &str) -> Result<(), String> {
            lock(&self.0).remove(id);
            Ok(())
        }
    }

    /// A store that refuses every write, like a locked keyring.
    pub struct LockedKeyring;

    impl TokenStore for LockedKeyring {
        fn get(&self, _: &str) -> Result<Option<String>, String> {
            Err("locked".into())
        }
        fn set(&self, _: &str, _: &str) -> Result<(), String> {
            Err("locked".into())
        }
        fn delete(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
    }

    fn sessions(tokens: Box<dyn TokenStore>) -> (Arc<Sessions>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = crate::settings::DesktopSettings::defaults(dir.path());
        settings.workspace = dir.path().join("never-created");
        let engine = Engine::new(dir.path().to_path_buf(), settings);
        (Sessions::new(dir.path().to_path_buf(), engine, tokens), dir)
    }

    #[tokio::test]
    async fn a_server_account_without_a_session_is_not_switched_to() {
        let (s, _dir) = sessions(Box::<MemoryTokens>::default());
        let account = Account::server("https://team.example.com".into(), "sam".into(), "u".into(), None);
        let id = account.id.clone();
        lock(&s.file).add_server(account).unwrap();
        let refused = s.switch(&id).await.unwrap_err();
        assert_eq!(refused.code, "signed_out");
        assert_eq!(s.active_id(), None);
        assert_eq!(s.account_view(&id).unwrap().status, AccountStatus::SignedOut);
    }

    #[tokio::test]
    async fn signing_out_moves_to_this_computer_and_forgets_the_session() {
        let tokens = MemoryTokens::default();
        let (s, _dir) = sessions(Box::new(tokens));
        let account = Account::server("https://team.example.com".into(), "sam".into(), "u".into(), None);
        let id = account.id.clone();
        {
            let mut file = lock(&s.file);
            file.add_local();
            file.add_server(account).unwrap();
            file.active = Some(id.clone());
        }
        s.tokens.set(&id, "t").unwrap();
        s.sign_out(&id).await.unwrap();
        assert_eq!(s.active_id().as_deref(), Some(LOCAL));
        assert_eq!(s.tokens.get(&id).unwrap(), None);
        assert_eq!(s.account_view(&id).unwrap().status, AccountStatus::SignedOut);
    }

    #[tokio::test]
    async fn a_locked_keyring_keeps_the_session_for_this_run_only() {
        let (s, _dir) = sessions(Box::new(LockedKeyring));
        let reason = s.keep_token("a", "t");
        assert!(reason.unwrap().contains("next time"));
        assert_eq!(s.token("a").as_deref(), Some("t"));
    }

    #[tokio::test]
    async fn removing_this_computer_leaves_its_workspace_on_disk() {
        let (s, _dir) = sessions(Box::<MemoryTokens>::default());
        let workspace = s.engine.settings().workspace;
        std::fs::create_dir_all(workspace.join("agents")).unwrap();
        std::fs::write(workspace.join("agents/keep.md"), "memory").unwrap();
        s.setup_local().await;
        s.remove(LOCAL).await.unwrap();
        assert_eq!(s.active_id(), None);
        assert!(!s.has_local());
        assert_eq!(std::fs::read_to_string(workspace.join("agents/keep.md")).unwrap(), "memory");
    }

    #[tokio::test]
    async fn the_routes_and_changes_are_announced() {
        let (s, _dir) = sessions(Box::<MemoryTokens>::default());
        let seen = Arc::new(Mutex::new(0));
        let count = seen.clone();
        s.on_change(Box::new(move |_| *lock(&count) += 1));
        s.setup_local().await;
        assert_eq!(s.active_kind(), Some(AccountKind::Local));
        s.remember_route("/agents/atlas");
        assert_eq!(lock(&s.file).get(LOCAL).unwrap().last_route, "/agents/atlas");
        s.rename(LOCAL, "Laptop").unwrap();
        assert!(*lock(&seen) >= 2);
    }
}
