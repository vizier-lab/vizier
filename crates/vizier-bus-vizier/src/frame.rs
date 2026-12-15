//! What travels on a connection: one [`Frame`] per length-delimited chunk, encoded with postcard.
//!
//! The contract types of `vizier-schema` keep no serde derives of their own (most carry local
//! clocks or are validated on construction), so frames hold plain mirrors of them and convert
//! at the edges.

use std::time::Duration;

use bytes_shim::BytesMut;
use futures::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_util::codec::{Framed, LengthDelimitedCodec};
use vizier_schema::{
    BusError, Capability, Envelope, FencingToken, Lease, LeaseEvent, Revision, StateEvent, Subject, SubjectPattern,
    Versioned,
};

/// The version of these frames. A cluster runs one build, so a mismatch is refused, not
/// negotiated.
pub const PROTO: u16 = 1;

/// Largest frame on the wire: an envelope of the largest payload plus its fields, with room.
pub const MAX_FRAME: usize = 4 * 1024 * 1024;

/// How long a connecting peer has to say hello, and a node to hear back.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Frame {
    Hello { proto: u16, wire: u8, fleet: u32, token: String, client: String },
    Welcome { instance: u128, fleet: u32 },
    Refused { reason: RefuseReason },

    Publish { subject: String, envelope: Envelope },
    Request { call: u64, subject: String, envelope: Envelope, timeout_ms: u64 },
    Reply { call: u64, result: Result<Envelope, WireError> },
    Subscribe { call: u64, sub: u64, pattern: String },
    Unsubscribe { sub: u64 },

    Acquire { call: u64, name: String, ttl_ms: u64 },
    Renew { call: u64, lease: LeaseWire },
    Release { call: u64, lease: LeaseWire },
    LeaseReply { call: u64, result: Result<LeaseWire, WireError> },
    WatchLease { call: u64, watch: u64, name: String },
    LeaseHolder { call: u64, name: String },
    Holder { call: u64, holder: Option<(String, u64)> },

    Get { call: u64, key: String },
    Value { call: u64, result: Result<Option<VersionedWire>, WireError> },
    Put { call: u64, key: String, value: Vec<u8> },
    PutTtl { call: u64, key: String, value: Vec<u8>, ttl_ms: u64 },
    Cas { call: u64, key: String, expected: Option<u64>, value: Vec<u8> },
    Rev { call: u64, result: Result<u64, WireError> },
    Delete { call: u64, key: String },
    WatchState { call: u64, watch: u64, prefix: String },
    Unwatch { watch: u64 },
    Snapshot { call: u64, prefix: String },
    Entries { call: u64, entries: Vec<(String, VersionedWire)> },

    Done { call: u64, result: Result<(), WireError> },
    Ping,
    Pong,

    Deliver { sub: u64, subject: String, envelope: Envelope },
    Lagged { sub: u64, count: u64 },
    LeaseEvent { watch: u64, event: LeaseEventWire },
    StateEvent { watch: u64, event: StateEventWire },
}

impl Frame {
    /// The call a frame answers, if it is an answer.
    pub fn answers(&self) -> Option<u64> {
        match self {
            Self::Reply { call, .. }
            | Self::LeaseReply { call, .. }
            | Self::Holder { call, .. }
            | Self::Value { call, .. }
            | Self::Rev { call, .. }
            | Self::Entries { call, .. }
            | Self::Done { call, .. } => Some(*call),
            _ => None,
        }
    }
}

/// Why the bus turned a node away. Never carries the secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefuseReason {
    BadToken,
    ProtoMismatch { have: u16 },
    FleetMismatch { have: u32 },
    WireMismatch { have: u8 },
}

impl std::fmt::Display for RefuseReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadToken => f.write_str("wrong token"),
            Self::ProtoMismatch { have } => write!(f, "the bus speaks frame version {have}, this node {PROTO}"),
            Self::FleetMismatch { have } => {
                write!(f, "the bus speaks Fleet protocol {have}, this node {}", vizier_schema::FLEET_PROTOCOL)
            }
            Self::WireMismatch { have } => {
                write!(f, "the bus speaks envelope version {have}, this node {}", vizier_schema::WIRE_VERSION)
            }
        }
    }
}

/// [`Lease`] without its local clock reading.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseWire {
    pub name: String,
    pub holder: String,
    pub token: u64,
    pub ttl_ms: u64,
    pub revision: u64,
}

impl LeaseWire {
    pub fn from_lease(lease: &Lease) -> Self {
        Self {
            name: lease.name.clone(),
            holder: lease.holder.clone(),
            token: lease.token.0,
            ttl_ms: millis(lease.ttl),
            revision: lease.revision,
        }
    }

    /// The lease as of `start`: on a client, the moment the call was sent, so a node never
    /// believes a lease outlives the bus's view of it.
    pub fn into_lease(self, start: tokio::time::Instant) -> Lease {
        let ttl = Duration::from_millis(self.ttl_ms);
        Lease {
            name: self.name,
            holder: self.holder,
            token: FencingToken(self.token),
            ttl,
            expires_at: start + ttl,
            revision: self.revision,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionedWire {
    pub revision: u64,
    pub value: Vec<u8>,
}

impl From<Versioned> for VersionedWire {
    fn from(v: Versioned) -> Self {
        Self { revision: v.revision.0, value: v.value }
    }
}

impl From<VersionedWire> for Versioned {
    fn from(v: VersionedWire) -> Self {
        Self { revision: Revision(v.revision), value: v.value }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LeaseEventWire {
    Acquired { holder: String, token: u64 },
    Expired,
    Released,
}

impl From<LeaseEvent> for LeaseEventWire {
    fn from(e: LeaseEvent) -> Self {
        match e {
            LeaseEvent::Acquired { holder, token } => Self::Acquired { holder, token: token.0 },
            LeaseEvent::Expired => Self::Expired,
            LeaseEvent::Released => Self::Released,
        }
    }
}

impl From<LeaseEventWire> for LeaseEvent {
    fn from(e: LeaseEventWire) -> Self {
        match e {
            LeaseEventWire::Acquired { holder, token } => Self::Acquired { holder, token: FencingToken(token) },
            LeaseEventWire::Expired => Self::Expired,
            LeaseEventWire::Released => Self::Released,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StateEventWire {
    Put { key: String, value: VersionedWire },
    Delete { key: String },
}

impl From<StateEvent> for StateEventWire {
    fn from(e: StateEvent) -> Self {
        match e {
            StateEvent::Put { key, value } => Self::Put { key, value: value.into() },
            StateEvent::Delete { key } => Self::Delete { key },
        }
    }
}

impl From<StateEventWire> for StateEvent {
    fn from(e: StateEventWire) -> Self {
        match e {
            StateEventWire::Put { key, value } => Self::Put { key, value: value.into() },
            StateEventWire::Delete { key } => Self::Delete { key },
        }
    }
}

/// [`BusError`], as data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireError {
    PayloadTooLarge { size: u64, limit: u64 },
    NoResponders,
    Timeout,
    InvalidSubject(String),
    InvalidPattern(String),
    Closed,
    Unsupported(u8),
    LeaseHeld,
    LeaseLost,
    Conflict,
    Decode(String),
}

impl From<BusError> for WireError {
    fn from(e: BusError) -> Self {
        match e {
            BusError::PayloadTooLarge { size, limit } => {
                Self::PayloadTooLarge { size: size as u64, limit: limit as u64 }
            }
            BusError::NoResponders => Self::NoResponders,
            BusError::Timeout => Self::Timeout,
            BusError::InvalidSubject(s) => Self::InvalidSubject(s),
            BusError::InvalidPattern(s) => Self::InvalidPattern(s),
            BusError::Closed => Self::Closed,
            BusError::Unsupported(c) => Self::Unsupported(match c {
                Capability::Messaging => 0,
                Capability::Leases => 1,
                Capability::SharedState => 2,
            }),
            BusError::LeaseHeld => Self::LeaseHeld,
            BusError::LeaseLost => Self::LeaseLost,
            BusError::Conflict => Self::Conflict,
            BusError::Decode(s) => Self::Decode(s),
        }
    }
}

impl From<WireError> for BusError {
    fn from(e: WireError) -> Self {
        match e {
            WireError::PayloadTooLarge { size, limit } => {
                Self::PayloadTooLarge { size: size as usize, limit: limit as usize }
            }
            WireError::NoResponders => Self::NoResponders,
            WireError::Timeout => Self::Timeout,
            WireError::InvalidSubject(s) => Self::InvalidSubject(s),
            WireError::InvalidPattern(s) => Self::InvalidPattern(s),
            WireError::Closed => Self::Closed,
            WireError::Unsupported(c) => Self::Unsupported(match c {
                0 => Capability::Messaging,
                1 => Capability::Leases,
                _ => Capability::SharedState,
            }),
            WireError::LeaseHeld => Self::LeaseHeld,
            WireError::LeaseLost => Self::LeaseLost,
            WireError::Conflict => Self::Conflict,
            WireError::Decode(s) => Self::Decode(s),
        }
    }
}

pub fn millis(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

pub fn subject(raw: String) -> Result<Subject, BusError> {
    Subject::parse(raw)
}

pub fn pattern(raw: String) -> Result<SubjectPattern, BusError> {
    SubjectPattern::parse(raw)
}

/// Anything a connection can run over: TCP, TLS over TCP, or an in-memory pipe in tests.
pub trait Io: AsyncRead + AsyncWrite + Send + Unpin + 'static {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin + 'static> Io for T {}

pub type BoxIo = Box<dyn Io>;

/// A connection, framed.
pub struct Wire {
    framed: Framed<BoxIo, LengthDelimitedCodec>,
}

/// Why a connection stopped.
#[derive(Debug)]
pub enum WireFault {
    Io(std::io::Error),
    Decode(String),
    Closed,
}

impl std::fmt::Display for WireFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{}", e.kind()),
            Self::Decode(e) => write!(f, "unreadable frame: {e}"),
            Self::Closed => f.write_str("closed by the peer"),
        }
    }
}

impl Wire {
    pub fn new(io: BoxIo) -> Self {
        let codec = LengthDelimitedCodec::builder().max_frame_length(MAX_FRAME).new_codec();
        Self { framed: Framed::new(io, codec) }
    }

    pub fn split(self) -> (WireWriter, WireReader) {
        let (sink, stream) = self.framed.split();
        (WireWriter { sink }, WireReader { stream })
    }

    pub async fn send(&mut self, frame: &Frame) -> Result<(), WireFault> {
        let bytes = encode(frame)?;
        self.framed.send(bytes.freeze()).await.map_err(WireFault::Io)
    }

    pub async fn recv(&mut self) -> Result<Frame, WireFault> {
        match self.framed.next().await {
            Some(Ok(bytes)) => decode(&bytes),
            Some(Err(e)) => Err(WireFault::Io(e)),
            None => Err(WireFault::Closed),
        }
    }
}

type Sink = futures::stream::SplitSink<Framed<BoxIo, LengthDelimitedCodec>, bytes_shim::Bytes>;
type Stream = futures::stream::SplitStream<Framed<BoxIo, LengthDelimitedCodec>>;

pub struct WireWriter {
    sink: Sink,
}

pub struct WireReader {
    stream: Stream,
}

impl WireWriter {
    pub async fn send(&mut self, frame: &Frame) -> Result<(), WireFault> {
        let bytes = encode(frame)?;
        self.sink.send(bytes.freeze()).await.map_err(WireFault::Io)
    }
}

impl WireReader {
    pub async fn recv(&mut self) -> Result<Frame, WireFault> {
        match self.stream.next().await {
            Some(Ok(bytes)) => decode(&bytes),
            Some(Err(e)) => Err(WireFault::Io(e)),
            None => Err(WireFault::Closed),
        }
    }
}

fn encode(frame: &Frame) -> Result<BytesMut, WireFault> {
    let bytes = postcard::to_stdvec(frame).map_err(|e| WireFault::Decode(e.to_string()))?;
    Ok(BytesMut::from(&bytes[..]))
}

fn decode(bytes: &[u8]) -> Result<Frame, WireFault> {
    postcard::from_bytes(bytes).map_err(|e| WireFault::Decode(e.to_string()))
}

/// `tokio-util`'s codec speaks the `bytes` crate's types; reached through it so this crate needs
/// no direct dependency of its own.
mod bytes_shim {
    pub use tokio_util::bytes::{Bytes, BytesMut};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_trip() {
        let envelope = Envelope::new("k", vec![1, 2, 3]).unwrap().with_header("traceparent", "00-x");
        let frames = [
            Frame::Hello { proto: PROTO, wire: 1, fleet: 2, token: "t".into(), client: "c".into() },
            Frame::Publish { subject: "agents.cmd".into(), envelope: envelope.clone() },
            Frame::Reply { call: 7, result: Err(WireError::NoResponders) },
            Frame::Value { call: 1, result: Ok(Some(VersionedWire { revision: 3, value: vec![9] })) },
            Frame::StateEvent { watch: 2, event: StateEventWire::Delete { key: "node.a".into() } },
        ];
        for frame in frames {
            let bytes = encode(&frame).unwrap();
            assert_eq!(decode(&bytes).unwrap(), frame);
        }
    }

    #[test]
    fn a_payload_is_carried_as_bytes_not_numbers() {
        let envelope = Envelope::new("k", vec![0xff; 1000]).unwrap();
        let bytes = encode(&Frame::Publish { subject: "s".into(), envelope }).unwrap();
        assert!(bytes.len() < 1100, "{} bytes for a 1000-byte payload", bytes.len());
    }

    #[test]
    fn errors_survive_the_wire() {
        for e in [
            BusError::NoResponders,
            BusError::Unsupported(Capability::Leases),
            BusError::PayloadTooLarge { size: 5, limit: 4 },
            BusError::Decode("x".into()),
        ] {
            assert_eq!(BusError::from(WireError::from(e.clone())), e);
        }
    }
}
