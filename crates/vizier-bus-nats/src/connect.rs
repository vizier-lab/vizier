//! Connecting: credentials, server checks, and creating or binding the two KV buckets.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_nats::ConnectOptions;
use async_nats::jetstream::{self, kv};
use tokio::sync::watch;
use vizier_schema::{Bus, BusConnection, Capabilities, ConnectionState, MAX_PAYLOAD};

use crate::kv::Bucket;
use crate::leases::NatsLeases;
use crate::messaging::NatsMessaging;
use crate::state::NatsState;

/// Bucket holding one key per lease.
pub const LEASES_BUCKET: &str = "vizier_leases";
/// Bucket holding shared state.
pub const STATE_BUCKET: &str = "vizier_state";
/// The first server version with per-key TTLs in KV.
pub const MIN_SERVER_VERSION: (u64, u64) = (2, 11);
/// The smallest server `max_payload` that fits a full envelope.
pub const MIN_MAX_PAYLOAD: usize = 2 * MAX_PAYLOAD;

/// How long an expiry or delete marker stays in a bucket: long enough for every watcher to see
/// it, short enough that dead keys do not pile up.
const MARKER_TTL: Duration = Duration::from_secs(60);

/// How long the first connection may take before connecting gives up.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Where the bus is and how to reach it. Carries no credential.
#[derive(Debug, Clone)]
pub struct NatsConfig {
    /// Seed URLs, any of which may answer.
    pub urls: Vec<String>,
    pub tls: Option<NatsTls>,
    /// KV bucket replicas: 3 in production, 1 for development.
    pub replicas: usize,
    /// The connection name the server shows, `vizier/{version} {node} {roles}`.
    pub client_name: String,
}

#[derive(Debug, Clone, Default)]
pub struct NatsTls {
    /// A CA to trust besides the system roots.
    pub ca_file: Option<PathBuf>,
    /// Refuse a connection that is not TLS.
    pub require: bool,
}

/// How to authenticate, read by the caller from its environment. `Debug` never shows a secret.
#[derive(Clone, Default)]
pub enum NatsCredentials {
    #[default]
    None,
    /// Path to a `.creds` file (JWT and NKey seed).
    CredsFile(PathBuf),
    Token(String),
    UserPassword { user: String, password: String },
}

impl fmt::Debug for NatsCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::None => f.write_str("None"),
            Self::CredsFile(path) => f.debug_tuple("CredsFile").field(path).finish(),
            Self::Token(_) => f.write_str("Token(<redacted>)"),
            Self::UserPassword { user, .. } => {
                f.debug_struct("UserPassword").field("user", user).field("password", &"<redacted>").finish()
            }
        }
    }
}

/// Why connecting failed. Messages name settings and versions, never a credential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectError {
    /// No URL was given.
    NoUrl,
    /// The credentials could not be loaded (a missing or unreadable creds file).
    Credentials(String),
    /// No server answered in time, or the connection was refused.
    Unreachable(String),
    /// The server is older than 2.11.
    TooOld { have: String },
    /// The server's `max_payload` is below what a full envelope needs.
    PayloadTooSmall { have: usize, need: usize },
    /// JetStream is off on the server.
    NoJetStream,
    /// A KV bucket could not be created or bound.
    Bucket { bucket: &'static str, reason: String },
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoUrl => write!(f, "fleet.bus.url: no NATS URL given"),
            Self::Credentials(why) => write!(f, "NATS credentials: {why}"),
            Self::Unreachable(why) => write!(f, "fleet.bus.url: could not reach NATS ({why})"),
            Self::TooOld { have } => write!(
                f,
                "fleet.bus: NATS server {have} is older than the required {}.{}",
                MIN_SERVER_VERSION.0, MIN_SERVER_VERSION.1
            ),
            Self::PayloadTooSmall { have, need } => write!(
                f,
                "fleet.bus: the NATS server's max_payload is {have} bytes; Vizier needs at least {need}"
            ),
            Self::NoJetStream => write!(f, "fleet.bus: JetStream is not enabled on the NATS server"),
            Self::Bucket { bucket, reason } => write!(f, "fleet.bus: KV bucket {bucket}: {reason}"),
        }
    }
}

impl std::error::Error for ConnectError {}

/// `url` without any userinfo, for logs and errors. Something that does not parse as a URL is
/// returned with everything before an `@` dropped.
pub fn redact_url(url: &str) -> String {
    match url::Url::parse(url) {
        Ok(mut parsed) if parsed.has_host() => {
            let _ = parsed.set_username("");
            let _ = parsed.set_password(None);
            parsed.to_string().trim_end_matches('/').to_string()
        }
        _ => match url.rsplit_once('@') {
            Some((_, rest)) => rest.to_string(),
            None => url.to_string(),
        },
    }
}

/// `major.minor` of a server version such as `2.11.4` or `2.12.0-RC.1`.
fn parse_version(version: &str) -> Option<(u64, u64)> {
    let mut parts = version.split(['.', '-']);
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

/// Refuse a server that cannot carry the contract.
fn check_server(version: &str, max_payload: usize) -> Result<(), ConnectError> {
    match parse_version(version) {
        Some(v) if v >= MIN_SERVER_VERSION => {}
        _ => return Err(ConnectError::TooOld { have: version.to_string() }),
    }
    if max_payload < MIN_MAX_PAYLOAD {
        return Err(ConnectError::PayloadTooSmall { have: max_payload, need: MIN_MAX_PAYLOAD });
    }
    Ok(())
}

/// Connect to NATS and return the bus over it, advertising every capability.
pub async fn connect(config: NatsConfig, credentials: NatsCredentials) -> Result<Bus, ConnectError> {
    if config.urls.is_empty() {
        return Err(ConnectError::NoUrl);
    }
    let shown: Vec<String> = config.urls.iter().map(|u| redact_url(u)).collect();
    tracing::info!(urls = %shown.join(","), "connecting to the NATS bus");

    let (link, connection) = watch::channel(BusConnection::now(ConnectionState::Connecting));
    let link = Arc::new(link);
    let events = link.clone();
    let mut options = ConnectOptions::new()
        .name(&config.client_name)
        .connection_timeout(CONNECT_TIMEOUT)
        .event_callback(move |event| {
            let link = events.clone();
            async move {
                tracing::info!(%event, "nats connection event");
                let state = match event {
                    async_nats::Event::Connected => Some(ConnectionState::Connected),
                    async_nats::Event::Disconnected => Some(ConnectionState::Disconnected),
                    _ => None,
                };
                if let Some(state) = state {
                    link.send_replace(BusConnection::now(state));
                }
            }
        });
    options = match credentials {
        NatsCredentials::None => options,
        NatsCredentials::CredsFile(path) => options
            .credentials_file(&path)
            .await
            .map_err(|e| ConnectError::Credentials(format!("could not read the creds file: {}", e.kind())))?,
        NatsCredentials::Token(token) => options.token(token),
        NatsCredentials::UserPassword { user, password } => options.user_and_password(user, password),
    };
    if let Some(tls) = &config.tls {
        if let Some(ca) = &tls.ca_file {
            options = options.add_root_certificates(ca.clone());
        }
        options = options.require_tls(tls.require);
    }

    let addrs: Vec<async_nats::ServerAddr> = config
        .urls
        .iter()
        .map(|u| u.parse().map_err(|_| ConnectError::Unreachable(format!("not a NATS URL: {}", redact_url(u)))))
        .collect::<Result<_, _>>()?;
    let client = options
        .connect(addrs)
        .await
        .map_err(|e| ConnectError::Unreachable(format!("{:?}", e.kind())))?;

    link.send_replace(BusConnection::now(ConnectionState::Connected));
    let info = client.server_info();
    check_server(&info.version, info.max_payload)?;
    if !info.jetstream {
        return Err(ConnectError::NoJetStream);
    }

    let js = jetstream::new(client.clone());
    let leases = bucket(&js, LEASES_BUCKET, config.replicas).await?;
    let state = bucket(&js, STATE_BUCKET, config.replicas).await?;
    tracing::info!(server = %info.version, replicas = config.replicas, "connected to the NATS bus");

    Ok(Bus::new(
        Arc::new(NatsMessaging::new(client)),
        Arc::new(NatsLeases::new(leases)),
        Arc::new(NatsState::new(state)),
        Capabilities::all(),
    )
    .with_connection(connection))
}

/// Create the bucket, or bring an existing one to this configuration.
async fn bucket(js: &jetstream::Context, name: &'static str, replicas: usize) -> Result<Bucket, ConnectError> {
    let store = js
        .create_or_update_key_value(kv::Config {
            bucket: name.to_string(),
            description: "Vizier Fleet bus".to_string(),
            history: 1,
            num_replicas: replicas.max(1),
            // Per-key TTLs and expiry markers: leases and `put_ttl` rely on both.
            limit_markers: Some(MARKER_TTL),
            ..Default::default()
        })
        .await
        .map_err(|e| ConnectError::Bucket { bucket: name, reason: e.to_string() })?;
    Ok(Bucket { store, js: js.clone() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn userinfo_never_reaches_a_log() {
        assert_eq!(redact_url("nats://alice:s3cret@nats-1:4222"), "nats://nats-1:4222");
        assert_eq!(redact_url("nats://tok3n@nats-1:4222"), "nats://nats-1:4222");
        assert_eq!(redact_url("nats://nats-1:4222"), "nats://nats-1:4222");
        assert_eq!(redact_url("alice:s3cret@nats-1:4222"), "nats-1:4222");
    }

    #[test]
    fn old_servers_and_small_payloads_are_refused_by_value() {
        assert!(check_server("2.11.0", MIN_MAX_PAYLOAD).is_ok());
        assert!(check_server("2.12.0-RC.1", 8 * MAX_PAYLOAD).is_ok());
        let old = check_server("2.10.22", MIN_MAX_PAYLOAD).unwrap_err();
        assert!(old.to_string().contains("2.10.22") && old.to_string().contains("2.11"));
        let small = check_server("2.11.1", 1_048_576).unwrap_err();
        assert!(small.to_string().contains("1048576") && small.to_string().contains(&MIN_MAX_PAYLOAD.to_string()));
    }

    #[test]
    fn credentials_debug_hides_secrets() {
        let shown = format!(
            "{:?} {:?}",
            NatsCredentials::Token("tok3n".into()),
            NatsCredentials::UserPassword { user: "alice".into(), password: "s3cret".into() }
        );
        assert!(!shown.contains("tok3n") && !shown.contains("s3cret"));
    }
}
