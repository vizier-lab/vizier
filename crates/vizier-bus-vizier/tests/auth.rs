//! The handshake: who the bus turns away, and that the secret never reaches a log line.

mod common;

use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock};

use tokio::io::AsyncWriteExt;
use vizier_bus_vizier::BusToken;
use vizier_bus_vizier::client::{self, ConnectError};
use vizier_bus_vizier::frame::{Frame, PROTO, RefuseReason, Wire};
use vizier_bus_vizier::server::BusServer;
use vizier_schema::{FLEET_PROTOCOL, WIRE_VERSION};

/// Everything logged, at every level.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// One subscriber for the whole binary. A per-test default is thread-local, and a test on
/// another thread that reaches a log line first can leave it cached as disabled.
fn captured() -> Captured {
    static LOGS: OnceLock<Captured> = OnceLock::new();
    LOGS.get_or_init(|| {
        let logs = Captured::default();
        let writer = logs.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(move || writer.clone())
            .finish();
        tracing::subscriber::set_global_default(subscriber).expect("the only subscriber");
        logs
    })
    .clone()
}

async fn hello_answer(server: &BusServer, hello: Frame) -> Frame {
    let (near, far) = tokio::io::duplex(1 << 16);
    server.serve(Box::new(far), "test".into());
    let mut wire = Wire::new(Box::new(near));
    wire.send(&hello).await.unwrap();
    wire.recv().await.unwrap()
}

fn hello(proto: u16, wire: u8, fleet: u32, token: &str) -> Frame {
    Frame::Hello { proto, wire, fleet, token: token.into(), client: "test".into() }
}

#[tokio::test]
async fn each_mismatch_has_its_reason() {
    let server = BusServer::new(common::token());
    let cases = [
        (hello(PROTO, WIRE_VERSION, FLEET_PROTOCOL, "wrong"), RefuseReason::BadToken),
        (hello(PROTO + 1, WIRE_VERSION, FLEET_PROTOCOL, common::SECRET), RefuseReason::ProtoMismatch { have: PROTO }),
        (
            hello(PROTO, WIRE_VERSION, FLEET_PROTOCOL + 1, common::SECRET),
            RefuseReason::FleetMismatch { have: FLEET_PROTOCOL },
        ),
        (
            hello(PROTO, WIRE_VERSION + 1, FLEET_PROTOCOL, common::SECRET),
            RefuseReason::WireMismatch { have: WIRE_VERSION },
        ),
    ];
    for (hello, expected) in cases {
        assert_eq!(hello_answer(&server, hello).await, Frame::Refused { reason: expected });
    }
    let welcome = hello_answer(&server, hello(PROTO, WIRE_VERSION, FLEET_PROTOCOL, common::SECRET)).await;
    assert!(matches!(welcome, Frame::Welcome { instance, .. } if instance == server.instance()));
}

#[tokio::test]
async fn anything_but_hello_first_is_hung_up_on() {
    let server = BusServer::new(common::token());
    let (near, far) = tokio::io::duplex(1 << 16);
    let task = server.serve(Box::new(far), "test".into());
    let mut wire = Wire::new(Box::new(near));
    wire.send(&Frame::Ping).await.unwrap();
    assert!(wire.recv().await.is_err());
    task.await.unwrap();
}

#[tokio::test]
async fn garbage_is_hung_up_on() {
    let server = BusServer::new(common::token());
    let (mut near, far) = tokio::io::duplex(1 << 16);
    let task = server.serve(Box::new(far), "test".into());
    near.write_all(&[0, 0, 0, 3, 0xff, 0xff, 0xff]).await.unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn a_wrong_secret_is_refused_and_never_logged() {
    let logs = captured();

    let pipes = common::Pipes::new(BusServer::new(common::token()));
    let wrong = "not-the-secret-91b2";
    let refused = client::connect_with(pipes.clone(), BusToken::new(wrong).unwrap(), "test".into()).await;
    let Err(err) = refused else { panic!("refused") };
    assert_eq!(err, ConnectError::Refused(RefuseReason::BadToken));
    assert!(!err.to_string().contains(wrong));

    let _ok = common::client(&pipes).await.expect("the right secret connects");
    // The server logs the refusal after it has sent it, so the client can be back first.
    let read = || String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    for _ in 0..200 {
        if read().contains("refused") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }

    let text = read();
    assert!(text.contains("refused"), "the refusal is logged: {text}");
    assert!(!text.contains(wrong) && !text.contains(common::SECRET), "a secret reached the log:\n{text}");
}
