//! A bus server and clients joined by in-memory pipes, with a switch to cut the pipes or swap
//! the server for a fresh one, as a network failure or a restart would.

#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use tokio::task::JoinHandle;
use vizier_bus_vizier::BusToken;
use vizier_bus_vizier::client::{self, ConnectError, Dial};
use vizier_bus_vizier::frame::BoxIo;
use vizier_bus_vizier::server::BusServer;
use vizier_schema::Bus;

pub const SECRET: &str = "test-secret-7f3a";

pub fn token() -> BusToken {
    BusToken::new(SECRET).unwrap()
}

/// Dials the current server through a fresh in-memory pipe.
pub struct Pipes {
    server: Mutex<Option<BusServer>>,
    open: Mutex<Vec<JoinHandle<()>>>,
}

impl Pipes {
    pub fn new(server: BusServer) -> Arc<Self> {
        Arc::new(Self { server: Mutex::new(Some(server)), open: Mutex::new(Vec::new()) })
    }

    /// Drop every open connection on the server side.
    pub fn cut(&self) {
        for task in self.open.lock().unwrap().drain(..) {
            task.abort();
        }
    }

    /// No server: dials fail until [`Pipes::serve`].
    pub fn down(&self) {
        self.cut();
        *self.server.lock().unwrap() = None;
    }

    pub fn serve(&self, server: BusServer) {
        *self.server.lock().unwrap() = Some(server);
    }

    pub fn server(&self) -> Option<BusServer> {
        self.server.lock().unwrap().clone()
    }
}

#[async_trait]
impl Dial for Pipes {
    async fn dial(&self) -> std::io::Result<BoxIo> {
        let server = self.server.lock().unwrap().clone();
        let Some(server) = server else {
            return Err(std::io::ErrorKind::ConnectionRefused.into());
        };
        let (near, far) = tokio::io::duplex(1 << 20);
        let task = server.serve(Box::new(far), "pipe".into());
        self.open.lock().unwrap().push(task);
        Ok(Box::new(near))
    }
}

pub async fn client(pipes: &Arc<Pipes>) -> Result<Bus, ConnectError> {
    client::connect_with(pipes.clone(), token(), "test".into()).await
}

/// A fresh server and one client of it.
pub async fn pair() -> (Arc<Pipes>, Bus) {
    let pipes = Pipes::new(BusServer::new(token()));
    let bus = client(&pipes).await.expect("connects");
    (pipes, bus)
}
