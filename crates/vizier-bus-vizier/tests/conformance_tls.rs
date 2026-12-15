//! The bus over real TCP and TLS, on the real clock.
//!
//! The quick checks always run. The whole conformance suite runs only with
//! `VIZIER_BUS_SLOW_TESTS` set: its TTL checks wait in real time, so it takes a few minutes.

mod common;

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use vizier_bus_vizier::client::{self, ClientOptions, ClientTls, ConnectError};
use vizier_bus_vizier::server::{BusServer, ListenOptions, ServerError};
use vizier_schema::conformance;
use vizier_schema::{Bus, Envelope, Subject, SubjectPattern};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn tls_listen() -> ListenOptions {
    ListenOptions {
        listen: "127.0.0.1:0".into(),
        tls: Some((fixture("server.pem"), fixture("server-key.pem"))),
        allow_insecure_network: false,
    }
}

async fn tls_pair() -> Bus {
    let server = BusServer::new(common::token());
    let listening = server.listen(tls_listen()).await.expect("listens");
    let options = ClientOptions {
        url: format!("vizier://localhost:{}", listening.addr.port()),
        tls: Some(ClientTls { ca_file: Some(fixture("ca.pem")) }),
        client_name: "test".into(),
    };
    // The server lives as long as its listener task, which the test never stops.
    std::mem::forget(listening);
    client::connect(options, common::token()).await.expect("connects over TLS")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn messages_cross_a_tls_link() {
    let bus = tls_pair().await;
    let mut sub = bus.messaging.subscribe(SubjectPattern::parse("t.tls").unwrap()).await.unwrap();
    bus.messaging.publish(&Subject::parse("t.tls").unwrap(), Envelope::new("t", vec![4, 2]).unwrap()).await.unwrap();
    let (_, envelope) = tokio::time::timeout(Duration::from_secs(5), sub.recv()).await.unwrap().unwrap();
    assert_eq!(envelope.payload, vec![4, 2]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_untrusted_certificate_is_refused() {
    let server = BusServer::new(common::token());
    let listening = server.listen(tls_listen()).await.unwrap();
    let options = ClientOptions {
        url: format!("vizier://localhost:{}", listening.addr.port()),
        // The platform's roots do not include the test CA.
        tls: Some(ClientTls { ca_file: None }),
        client_name: "test".into(),
    };
    let Err(err) = client::connect(options, common::token()).await else { panic!("refused") };
    assert!(matches!(err, ConnectError::Unreachable(_)), "{err:?}");
    listening.stop();
}

#[tokio::test]
async fn an_open_address_needs_tls() {
    let server = BusServer::new(common::token());
    let open = ListenOptions { listen: "0.0.0.0:0".into(), tls: None, allow_insecure_network: false };
    assert_eq!(server.listen(open).await.err(), Some(ServerError::OpenBind));
    let loopback = ListenOptions { listen: "127.0.0.1:0".into(), tls: None, allow_insecure_network: false };
    server.listen(loopback).await.expect("loopback needs no TLS").stop();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_suite_passes_over_tls() {
    if std::env::var_os("VIZIER_BUS_SLOW_TESTS").is_none() {
        eprintln!("skipped: set VIZIER_BUS_SLOW_TESTS=1 to run the suite over TCP and TLS on the real clock");
        return;
    }
    let mut buses = Vec::new();
    for _ in 0..32 {
        buses.push(tls_pair().await);
    }
    let buses = Mutex::new(buses);
    let report = tokio::time::timeout(
        Duration::from_secs(900),
        conformance::run(|| buses.lock().unwrap().pop().expect("enough buses")),
    )
    .await
    .expect("the suite finished within fifteen minutes");
    eprintln!("{report}");
    assert!(report.is_ok(), "{report}");
}
