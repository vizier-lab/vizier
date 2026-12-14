//! Accepting nodes over TCP, optionally inside TLS.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use super::BusServer;
use crate::frame::HANDSHAKE_TIMEOUT;

/// Where and how to listen.
#[derive(Debug, Clone)]
pub struct ListenOptions {
    pub listen: String,
    /// A PEM certificate chain and its key; plain TCP without them.
    pub tls: Option<(PathBuf, PathBuf)>,
    /// Listen without TLS on an address other machines can reach.
    pub allow_insecure_network: bool,
}

/// Why the bus could not start listening. Names settings, never values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerError {
    BadAddress(String),
    OpenBind,
    Tls(String),
    Bind(String),
}

impl std::fmt::Display for ServerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadAddress(addr) => write!(f, "fleet.bus_server.listen: \"{addr}\" is not an address and port"),
            Self::OpenBind => f.write_str(
                "fleet.bus_server.listen: refusing a non-loopback address without TLS \
                 (set fleet.bus_server.tls, or allow_insecure_network on a private network)",
            ),
            Self::Tls(reason) => write!(f, "fleet.bus_server.tls: {reason}"),
            Self::Bind(kind) => write!(f, "fleet.bus_server.listen: could not listen ({kind})"),
        }
    }
}

impl std::error::Error for ServerError {}

/// The bus accepting nodes. Dropping it does not stop it; call [`Listening::stop`].
pub struct Listening {
    pub addr: SocketAddr,
    task: JoinHandle<()>,
}

impl Listening {
    pub fn stop(self) {
        self.task.abort();
    }
}

impl BusServer {
    /// Bind and accept nodes until stopped.
    pub async fn listen(&self, options: ListenOptions) -> Result<Listening, ServerError> {
        let addr: SocketAddr =
            options.listen.parse().map_err(|_| ServerError::BadAddress(options.listen.clone()))?;
        if options.tls.is_none() && !addr.ip().is_loopback() && !options.allow_insecure_network {
            return Err(ServerError::OpenBind);
        }
        let acceptor = match &options.tls {
            Some((cert, key)) => {
                let config = crate::tls::server_config(cert, key).map_err(ServerError::Tls)?;
                Some(tokio_rustls::TlsAcceptor::from(Arc::new(config)))
            }
            None => None,
        };
        let listener = TcpListener::bind(addr).await.map_err(|e| ServerError::Bind(e.kind().to_string()))?;
        let addr = listener.local_addr().map_err(|e| ServerError::Bind(e.kind().to_string()))?;
        tracing::info!(%addr, tls = acceptor.is_some(), "bus: listening");

        let server = self.clone();
        let task = tokio::spawn(async move {
            loop {
                let (stream, peer) = match listener.accept().await {
                    Ok(accepted) => accepted,
                    Err(e) => {
                        tracing::warn!(error = %e.kind(), "bus: accept failed");
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                        continue;
                    }
                };
                let _ = stream.set_nodelay(true);
                let peer = peer.to_string();
                match &acceptor {
                    None => {
                        server.serve(Box::new(stream), peer);
                    }
                    Some(acceptor) => {
                        let (acceptor, server) = (acceptor.clone(), server.clone());
                        tokio::spawn(async move {
                            match tokio::time::timeout(HANDSHAKE_TIMEOUT, acceptor.accept(stream)).await {
                                Ok(Ok(tls)) => {
                                    server.serve(Box::new(tls), peer);
                                }
                                Ok(Err(e)) => tracing::warn!(%peer, error = %e.kind(), "bus: TLS handshake failed"),
                                Err(_) => tracing::warn!(%peer, "bus: TLS handshake timed out"),
                            }
                        });
                    }
                }
            }
        });
        Ok(Listening { addr, task })
    }
}
