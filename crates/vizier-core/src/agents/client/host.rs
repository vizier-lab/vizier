//! The device that lends its client tools to a conversation (remote mode).
//!
//! The record lives in shared state, because the host's socket, the borrowing device's socket
//! and the agent may each be on another node. It is a lookup and not a permission: whoever
//! borrows is compared with the record's person every time.
//!
//! Every write is a compare-and-swap, so a beat or a late close of a replaced host can never
//! overwrite its successor. That also means no write carries an expiry; the record holds its own.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use vizier_schema::{Bus, BusError, Revision, SharedState, Subject};

use super::ClientBinding;
use crate::{
    agents::views::now_ms,
    schema::{Borrower, VizierSession},
    transport::frames::{ClientHost, ClientHostState},
};

/// How long a host counts as connected after its last beat: three beats of 15 s.
pub const FRESH_MS: i64 = 45_000;
/// How long a host that went away is still named as the conversation's.
const KEPT_MS: i64 = 24 * 60 * 60 * 1000;

const MAX_ID_CHARS: usize = 64;
const MAX_NAME_CHARS: usize = 64;
const MAX_LENDS: usize = 16;
/// Writers of one record are its host and whoever replaces it, so few tries are needed.
const TRIES: usize = 5;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostRecord {
    pub host_id: String,
    /// From the socket's own caller, never from its frame.
    pub user_id: String,
    pub name: String,
    pub lends: Vec<String>,
    pub binding: ClientBinding,
    /// Epoch milliseconds; in the past means offline.
    connected_until_ms: i64,
    /// Epoch milliseconds; the record counts as gone after it.
    kept_until_ms: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum HostError {
    /// A field breaks its rule.
    Invalid(String),
    /// Another device has the conversation; its name.
    Taken(String),
    /// No record, or not this connection's.
    Unknown,
    State(String),
}

impl From<BusError> for HostError {
    fn from(e: BusError) -> Self {
        Self::State(e.to_string())
    }
}

impl HostRecord {
    pub fn new(
        host_id: String,
        user_id: String,
        name: String,
        lends: Vec<String>,
        binding: ClientBinding,
    ) -> Result<Self, HostError> {
        let text = |what: &str, value: &str, max: usize| {
            let ok = !value.trim().is_empty() && value.chars().count() <= max && !value.chars().any(char::is_control);
            ok.then_some(())
                .ok_or_else(|| HostError::Invalid(format!("{what} must be 1 to {max} characters, without control characters")))
        };
        text("host_id", &host_id, MAX_ID_CHARS)?;
        text("name", &name, MAX_NAME_CHARS)?;
        if lends.is_empty() || lends.len() > MAX_LENDS {
            return Err(HostError::Invalid(format!("lends must hold 1 to {MAX_LENDS} labels")));
        }
        lends.iter().try_for_each(|label| text("each label of lends", label, MAX_NAME_CHARS))?;
        if binding.tools.is_empty() {
            return Err(HostError::Invalid("a host lends at least one tool".into()));
        }
        let mut record = Self { host_id, user_id, name, lends, binding, connected_until_ms: 0, kept_until_ms: 0 };
        record.refresh(now_ms());
        Ok(record)
    }

    fn refresh(&mut self, now: i64) {
        self.connected_until_ms = now + FRESH_MS;
        self.kept_until_ms = now + KEPT_MS;
    }

    fn fresh_ms(&self) -> Option<u64> {
        u64::try_from(self.connected_until_ms - now_ms()).ok().filter(|ms| *ms > 0)
    }

    pub fn is_connected(&self) -> bool {
        self.fresh_ms().is_some()
    }

    /// The record as the conversation's sockets are told it.
    pub fn view(&self) -> ClientHost {
        let fresh_ms = self.fresh_ms();
        let state = if fresh_ms.is_some() { ClientHostState::Connected } else { ClientHostState::Offline };
        ClientHost { fresh_ms, ..self.view_as(state) }
    }

    /// The turn's note about this host, for the agent. `lent` says its tools are in the turn.
    pub fn note(&self, lent: bool) -> String {
        let (name, lends) = (&self.name, self.lends.join(", "));
        let note = if lent {
            format!(
                "The person's computer \"{name}\" lends its tools ({lends}) to this conversation. They may be away from it: until they are back they can't sign in or prove they are human there."
            )
        } else {
            format!(
                "The person's computer \"{name}\" usually lends its tools ({lends}) to this conversation, but it is offline, so you don't have them."
            )
        };
        format!("## Remote Mode\n{note}")
    }

    /// The last frame about a host that turned remote mode off.
    pub fn view_off(&self) -> ClientHost {
        self.view_as(ClientHostState::Off)
    }

    fn view_as(&self, state: ClientHostState) -> ClientHost {
        ClientHost {
            host_id: self.host_id.clone(),
            name: self.name.clone(),
            lends: self.lends.clone(),
            state,
            fresh_ms: None,
        }
    }
}

/// The hosts of every conversation.
#[derive(Clone)]
pub struct ClientHosts {
    state: Arc<dyn SharedState>,
}

fn key(session: &VizierSession) -> String {
    let token = Subject::encode_token;
    let topic = session.2.as_deref().unwrap_or("DEFAULT");
    format!("client_host.{}.{}.{}", token(&session.0), token(&session.1.to_slug()), token(topic))
}

impl ClientHosts {
    pub fn new(bus: &Bus) -> Self {
        Self { state: bus.state.clone() }
    }

    async fn read(&self, key: &str) -> Result<Option<(Revision, Option<HostRecord>)>, HostError> {
        let Some(entry) = self.state.get(key).await? else { return Ok(None) };
        let record = serde_json::from_slice::<HostRecord>(&entry.value)
            .ok()
            .filter(|record| record.kept_until_ms > now_ms());
        Ok(Some((entry.revision, record)))
    }

    /// The conversation's host, connected or not.
    pub async fn get(&self, session: &VizierSession) -> Option<HostRecord> {
        match self.read(&key(session)).await {
            Ok(entry) => entry?.1,
            Err(e) => {
                tracing::warn!("could not read a conversation's host: {e:?}");
                None
            }
        }
    }

    /// The host whose tools `borrower` may use in this conversation, connected or not. There is
    /// none for the host's own messages: they bring its tools themselves.
    pub async fn for_borrower(&self, session: &VizierSession, borrower: &Borrower) -> Option<HostRecord> {
        self.get(session).await.filter(|host| {
            host.user_id == borrower.user_id && host.binding.connection_id != borrower.connection_id
        })
    }

    /// Change the record unless someone else does first, then look again. `change` answers the
    /// next record, or why there is none.
    async fn update<T>(
        &self,
        session: &VizierSession,
        mut change: impl FnMut(Option<HostRecord>) -> Result<(HostRecord, T), HostError>,
    ) -> Result<T, HostError> {
        let key = key(session);
        for _ in 0..TRIES {
            let (revision, before) = match self.read(&key).await? {
                Some((revision, record)) => (Some(revision), record),
                None => (None, None),
            };
            let (next, answer) = change(before)?;
            let bytes = serde_json::to_vec(&next).map_err(|e| HostError::State(e.to_string()))?;
            match self.state.cas(&key, revision, bytes).await {
                Ok(_) => return Ok(answer),
                Err(BusError::Conflict) => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Err(HostError::State("the conversation's host kept changing".into()))
    }

    /// Make `record` the conversation's host. Answers the one it takes over from: the same
    /// device on an older connection, or another one when `replace` says so.
    pub async fn claim(
        &self,
        session: &VizierSession,
        record: HostRecord,
        replace: bool,
    ) -> Result<Option<HostRecord>, HostError> {
        self.update(session, |before| {
            // A record of someone else is left over from a person who had this name before.
            let before = before.filter(|b| b.user_id == record.user_id);
            match &before {
                Some(b) if b.host_id != record.host_id && !replace => Err(HostError::Taken(b.name.clone())),
                _ => Ok((record.clone(), before)),
            }
        })
        .await
    }

    /// The host is still there. Only the connection that claimed the conversation says so.
    pub async fn beat(&self, session: &VizierSession, host_id: &str, connection_id: &str) -> Result<HostRecord, HostError> {
        self.update(session, |before| {
            let mut record = before
                .filter(|b| b.host_id == host_id && b.binding.connection_id == connection_id)
                .ok_or(HostError::Unknown)?;
            record.refresh(now_ms());
            Ok((record.clone(), record))
        })
        .await
    }

    /// The host's connection closed. Answers the record if it was still this connection's.
    pub async fn offline(&self, session: &VizierSession, connection_id: &str) -> Option<HostRecord> {
        let marked = self
            .update(session, |before| {
                let mut record =
                    before.filter(|b| b.binding.connection_id == connection_id).ok_or(HostError::Unknown)?;
                record.connected_until_ms = 0;
                Ok((record.clone(), record))
            })
            .await;
        match marked {
            Ok(record) => Some(record),
            Err(HostError::Unknown) => None,
            Err(e) => {
                tracing::warn!("could not mark a conversation's host offline: {e:?}");
                None
            }
        }
    }

    /// Remote mode was turned off. Any connection of the person may say so, by the host's id.
    /// Answers the record that ended, if there was one.
    pub async fn release(
        &self,
        session: &VizierSession,
        host_id: &str,
        user_id: &str,
    ) -> Result<Option<HostRecord>, HostError> {
        // Marked as over, not deleted: a delete is no compare-and-swap, so it could remove a
        // successor's record.
        let ended = self
            .update(session, |before| {
                let record = before
                    .filter(|b| b.host_id == host_id && b.user_id == user_id)
                    .ok_or(HostError::Unknown)?;
                let over = HostRecord { connected_until_ms: 0, kept_until_ms: 0, ..record.clone() };
                Ok((over, record))
            })
            .await;
        match ended {
            Ok(record) => Ok(Some(record)),
            Err(HostError::Unknown) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{agents::client::ClientToolDeclaration, schema::VizierChannelId};

    fn session() -> VizierSession {
        VizierSession("a.1".into(), VizierChannelId::HTTP("olive".into(), "webui".into()), Some("t".into()))
    }

    fn binding(connection: &str) -> ClientBinding {
        let tool: ClientToolDeclaration = serde_json::from_value(serde_json::json!({
            "name": "open", "category": "browser", "description": "x", "input_schema": { "type": "object" }
        }))
        .unwrap();
        ClientBinding { node: "local".into(), connection_id: connection.into(), tools: vec![tool], categories: vec![] }
    }

    fn record(host: &str, connection: &str) -> HostRecord {
        let lends = vec!["Web browser".into()];
        HostRecord::new(host.into(), "u1".into(), format!("{host}'s name"), lends, binding(connection)).unwrap()
    }

    fn hosts() -> ClientHosts {
        ClientHosts::new(&vizier_schema::InProcess::new().bus())
    }

    fn borrower(user: &str, connection: &str) -> Borrower {
        Borrower { user_id: user.into(), connection_id: connection.into() }
    }

    #[tokio::test]
    async fn a_host_comes_goes_and_returns() {
        let (hosts, s) = (hosts(), session());
        assert!(hosts.get(&s).await.is_none());
        assert!(hosts.claim(&s, record("mac", "c1"), false).await.unwrap().is_none());
        assert_eq!(hosts.get(&s).await.unwrap().view().state, ClientHostState::Connected);
        assert!(hosts.beat(&s, "mac", "c1").await.unwrap().is_connected());

        let gone = hosts.offline(&s, "c1").await.unwrap();
        assert_eq!((gone.view().state, gone.view().fresh_ms), (ClientHostState::Offline, None));

        // Back on a new connection, without asking to replace itself.
        let before = hosts.claim(&s, record("mac", "c2"), false).await.unwrap().unwrap();
        assert_eq!(before.binding.connection_id, "c1");
        assert!(hosts.get(&s).await.unwrap().is_connected());

        assert_eq!(hosts.release(&s, "mac", "u1").await.unwrap().unwrap().view_off().state, ClientHostState::Off);
        assert!(hosts.get(&s).await.is_none());
        assert!(hosts.release(&s, "mac", "u1").await.unwrap().is_none(), "off twice is no error");
        assert_eq!(hosts.beat(&s, "mac", "c2").await.unwrap_err(), HostError::Unknown);
    }

    #[tokio::test]
    async fn another_device_takes_over_only_when_asked_and_the_old_one_cannot_undo_it() {
        let (hosts, s) = (hosts(), session());
        hosts.claim(&s, record("mac", "c1"), false).await.unwrap();
        let taken = hosts.claim(&s, record("mini", "c9"), false).await.unwrap_err();
        assert_eq!(taken, HostError::Taken("mac's name".into()));
        let replaced = hosts.claim(&s, record("mini", "c9"), true).await.unwrap().unwrap();
        assert_eq!(replaced.host_id, "mac");

        assert_eq!(hosts.beat(&s, "mac", "c1").await.unwrap_err(), HostError::Unknown);
        assert!(hosts.offline(&s, "c1").await.is_none());
        assert!(hosts.release(&s, "mac", "u1").await.unwrap().is_none());
        assert!(hosts.release(&s, "mini", "someone-else").await.unwrap().is_none());
        let now = hosts.get(&s).await.unwrap();
        assert!(now.host_id == "mini" && now.is_connected());
    }

    #[tokio::test]
    async fn of_two_claims_at_once_one_is_refused() {
        let (hosts, s) = (hosts(), session());
        let (a, b) = tokio::join!(
            hosts.claim(&s, record("mac", "c1"), false),
            hosts.claim(&s, record("mini", "c2"), false)
        );
        assert_eq!([&a, &b].iter().filter(|r| r.is_ok()).count(), 1);
        assert!([a, b].into_iter().any(|r| matches!(r, Err(HostError::Taken(_)))));
    }

    #[tokio::test]
    async fn only_the_same_person_on_another_connection_borrows() {
        let (hosts, s) = (hosts(), session());
        hosts.claim(&s, record("mac", "c1"), false).await.unwrap();
        let host = hosts.for_borrower(&s, &borrower("u1", "phone")).await.unwrap();
        assert!(host.is_connected() && host.note(true).contains("\"mac's name\" lends its tools (Web browser)"));
        assert!(hosts.for_borrower(&s, &borrower("u2", "phone")).await.is_none());
        assert!(hosts.for_borrower(&s, &borrower("u1", "c1")).await.is_none(), "the host itself");
        let other = VizierSession(s.0.clone(), s.1.clone(), Some("other".into()));
        assert!(hosts.for_borrower(&other, &borrower("u1", "phone")).await.is_none());
        hosts.offline(&s, "c1").await;
        let host = hosts.for_borrower(&s, &borrower("u1", "phone")).await.unwrap();
        assert!(!host.is_connected() && host.note(false).contains("it is offline"));
    }

    #[test]
    fn a_field_that_breaks_its_rule_is_refused() {
        let new = |id: &str, name: &str, lends: Vec<String>, binding| {
            HostRecord::new(id.into(), "u1".into(), name.into(), lends, binding)
        };
        let lends = || vec!["Web browser".to_string()];
        assert!(new("h", "Mac", lends(), binding("c")).is_ok());
        for bad in [
            new("", "Mac", lends(), binding("c")),
            new("h", "Mac\n# System", lends(), binding("c")),
            new("h", &"x".repeat(65), lends(), binding("c")),
            new("h", "Mac", vec![], binding("c")),
            new("h", "Mac", vec!["x".into(); 17], binding("c")),
            new("h", "Mac", lends(), ClientBinding { tools: vec![], ..binding("c") }),
        ] {
            assert!(matches!(bad, Err(HostError::Invalid(_))));
        }
    }
}
