//! Live streams: the JSON frames REST's WebSockets carry, one message each.

use futures::StreamExt;
use tonic::Status;
use tonic::codegen::BoxStream;

/// A WebSocket frame as the `google.protobuf.Value` the stream message holds. Built by hand:
/// pbjson's serde reads a `null` as a value with nothing set, which a client cannot decode.
pub(crate) fn value(json: serde_json::Value) -> Option<pbjson_types::Value> {
    Some(to_value(json))
}

fn to_value(json: serde_json::Value) -> pbjson_types::Value {
    use serde_json::Value as J;
    match json {
        J::Null => ().into(),
        J::Bool(b) => b.into(),
        // Every JSON number is a double in a `Value`, as on the WebSocket's JavaScript side.
        J::Number(n) => n.as_f64().unwrap_or_default().into(),
        J::String(s) => s.into(),
        J::Array(items) => items.into_iter().map(to_value).collect::<Vec<_>>().into(),
        J::Object(map) => map
            .into_iter()
            .map(|(k, v)| (k, to_value(v)))
            .collect::<std::collections::HashMap<_, _>>()
            .into(),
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
