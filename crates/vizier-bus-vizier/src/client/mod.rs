//! Connecting a node to a vizier bus.

mod link;
mod ops;
mod run;

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use tokio::net::TcpStream;
use vizier_schema::{Bus, Capabilities};

use crate::frame::{BoxIo, RefuseReason};
use crate::token::BusToken;

/// The port a `vizier://` address without one uses.
pub const DEFAULT_PORT: u16 = 7420;

/// Where the bus is and how to reach it.
#[derive(Debug, Clone)]
pub struct ClientOptions {
    /// `vizier://host:port`, or `host:port`.
    pub url: String,
    /// Connect inside TLS, trusting `ca_file` when given, else the platform's roots.
    pub tls: Option<ClientTls>,
    /// How this node shows in the bus's logs.
    pub client_name: String,
}

#[derive(Debug, Clone, Default)]
pub struct ClientTls {
    pub ca_file: Option<PathBuf>,
}

/// Why a node could not join the bus at startup. Names settings, never the secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectError {
    BadUrl(String),
    Tls(String),
    Unreachable(String),
    Refused(RefuseReason),
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadUrl(url) => write!(f, "fleet.bus.url: \"{url}\" is not a vizier bus address (vizier://host:port)"),
            Self::Tls(reason) => write!(f, "fleet.bus.tls: {reason}"),
            Self::Unreachable(why) => {
                write!(f, "fleet.bus.url: could not reach the bus within 10s ({why})")
            }
            Self::Refused(reason) => write!(
                f,
                "fleet.bus: the bus refused this node ({reason}: check the shared secret and that every node runs the same vizier version)"
            ),
        }
    }
}

impl std::error::Error for ConnectError {}

/// Opens a fresh byte stream to the bus, for the first connection and every reconnection.
#[async_trait]
pub trait Dial: Send + Sync + 'static {
    async fn dial(&self) -> std::io::Result<BoxIo>;
}

struct TcpDial {
    host: String,
    port: u16,
    tls: Option<tokio_rustls::TlsConnector>,
}

#[async_trait]
impl Dial for TcpDial {
    async fn dial(&self) -> std::io::Result<BoxIo> {
        let stream = TcpStream::connect((self.host.as_str(), self.port)).await?;
        let _ = stream.set_nodelay(true);
        match &self.tls {
            None => Ok(Box::new(stream)),
            Some(connector) => {
                let name = rustls::pki_types::ServerName::try_from(self.host.clone())
                    .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a TLS server name"))?;
                Ok(Box::new(connector.connect(name, stream).await?))
            }
        }
    }
}

/// `(host, port)` of a `vizier://host[:port]` address. A list is refused: this bus has one node.
pub fn parse_url(url: &str) -> Result<(String, u16), ConnectError> {
    let bad = || ConnectError::BadUrl(url.to_string());
    let rest = url.trim();
    let rest = rest.strip_prefix("vizier://").unwrap_or(rest);
    if rest.is_empty() || rest.contains(',') || rest.contains('/') || rest.contains('@') {
        return Err(bad());
    }
    let (host, port) = match rest.rsplit_once(':') {
        Some((host, _)) if !host.ends_with(']') && host.contains(':') => (rest, None),
        Some((host, port)) => (host, Some(port)),
        None => (rest, None),
    };
    let port = match port {
        Some(port) => port.parse().map_err(|_| bad())?,
        None => DEFAULT_PORT,
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if host.is_empty() {
        return Err(bad());
    }
    Ok((host.to_string(), port))
}

/// Join the bus at `options.url`, presenting `token`.
pub async fn connect(options: ClientOptions, token: BusToken) -> Result<Bus, ConnectError> {
    let (host, port) = parse_url(&options.url)?;
    let tls = match &options.tls {
        Some(tls) => {
            let config = crate::tls::client_config(tls.ca_file.as_deref()).map_err(ConnectError::Tls)?;
            Some(tokio_rustls::TlsConnector::from(Arc::new(config)))
        }
        None => None,
    };
    tracing::info!(%host, port, tls = tls.is_some(), "connecting to the vizier bus");
    connect_with(Arc::new(TcpDial { host, port, tls }), token, options.client_name).await
}

/// Join the bus over whatever `dial` opens; tests use in-memory pipes.
pub async fn connect_with(dial: Arc<dyn Dial>, token: BusToken, client_name: String) -> Result<Bus, ConnectError> {
    let client = run::start(dial, token, client_name).await?;
    let connection = client.link.status.subscribe();
    let ops = Arc::new(ops::Ops { client: Arc::new(client) });
    Ok(Bus::new(ops.clone(), ops.clone(), ops, Capabilities::all()).with_connection(connection))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(parse_url("vizier://master:7421").unwrap(), ("master".into(), 7421));
        assert_eq!(parse_url("master").unwrap(), ("master".into(), DEFAULT_PORT));
        assert_eq!(parse_url("vizier://10.0.0.5").unwrap(), ("10.0.0.5".into(), DEFAULT_PORT));
        assert_eq!(parse_url("vizier://[::1]:7000").unwrap(), ("::1".into(), 7000));
        assert!(parse_url("vizier://a:1,vizier://b:1").is_err());
        assert!(parse_url("vizier://user:pw@master:7420").is_err());
        assert!(parse_url("vizier://master:port").is_err());
        assert!(parse_url("").is_err());
    }
}
