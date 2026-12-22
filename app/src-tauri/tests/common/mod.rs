//! Helpers shared by the integration tests.
#![allow(dead_code)]

use std::{
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};

/// The offline test model server (the `dummyplug` submodule), on a free port.
pub struct Dummyplug {
    child: Child,
    pub port: u16,
}

impl Dummyplug {
    pub fn start() -> Option<Self> {
        let server = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../dummyplug/src/server.mjs");
        let missing = if !server.exists() {
            Some("dummyplug submodule missing")
        } else if Command::new("node").arg("--version").output().is_err() {
            Some("node not found")
        } else {
            None
        };
        if let Some(why) = missing {
            assert!(std::env::var_os("CI").is_none(), "cannot run dummyplug: {why}");
            eprintln!("skipping the chat checks: {why}");
            return None;
        }
        let mut child = Command::new("node")
            .arg(&server)
            .env("DUMMYPLUG_HOST", "127.0.0.1")
            .env("DUMMYPLUG_PORT", "0")
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("start dummyplug");
        let port = listening_port(&mut child);
        Some(Self { child, port })
    }

    pub async fn ready(&self) {
        let url = format!("http://127.0.0.1:{}/healthz", self.port);
        for _ in 0..100 {
            if reqwest::get(&url).await.is_ok_and(|r| r.status().is_success()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("dummyplug did not become healthy");
    }
}

impl Drop for Dummyplug {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The port dummyplug reports once it listens; a server that exits first (its port taken) fails
/// here rather than leaving the test talking to another test's server.
fn listening_port(child: &mut Child) -> u16 {
    let stdout = child.stdout.take().expect("dummyplug stdout is piped");
    let mut line = String::new();
    let mut reader = BufReader::new(stdout);
    reader.read_line(&mut line).expect("read dummyplug's first line");
    // Keep draining its log: a closed pipe kills the server on its next write (EPIPE).
    std::thread::spawn(move || {
        let mut sink = String::new();
        while reader.read_line(&mut sink).is_ok_and(|n| n > 0) {
            sink.clear();
        }
    });
    line.trim()
        .rsplit(':')
        .next()
        .and_then(|p| p.parse().ok())
        .unwrap_or_else(|| panic!("dummyplug did not start listening: {line:?}"))
}

