//! Live streams: the JSON frames REST's WebSockets carry, one message each.

use futures::StreamExt;
use tonic::Status;
use tonic::codegen::BoxStream;

/// A WebSocket frame as the `google.protobuf.Value` the stream message holds.
pub(crate) fn value(json: serde_json::Value) -> Option<pbjson_types::Value> {
    match serde_json::from_value(json) {
        Ok(value) => Some(value),
        Err(e) => {
            tracing::error!("could not encode a stream frame: {e}");
            None
        }
    }
}

/// The frames a connection sends on `out`, as a server stream of `wrap`ped messages. The stream
/// ends when the connection drops its sender; a client that goes away drops the receiver, which
/// the connection sees as a closed channel and stops.
pub(crate) fn frames<T: Send + 'static>(
    out: flume::Receiver<serde_json::Value>,
    wrap: fn(Option<pbjson_types::Value>) -> T,
) -> BoxStream<T> {
    Box::pin(
        out.into_stream()
            .map(move |json| Ok::<_, Status>(wrap(value(json)))),
    )
}

/// A stream message's JSON, as the WebSocket would have carried it.
pub(crate) fn json(value: Option<pbjson_types::Value>) -> serde_json::Value {
    value
        .and_then(|value| serde_json::to_value(value).ok())
        .unwrap_or(serde_json::Value::Null)
}
