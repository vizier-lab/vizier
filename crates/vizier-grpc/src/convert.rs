//! Converting between generated messages and core types, through serde.
//!
//! The proto is generated so that each message's JSON is the REST JSON of the core type it came
//! from, so one serde round trip converts either way. Two differences of the proto3 JSON mapping
//! are undone here, from the compiled descriptors, when a message is read as REST JSON:
//!
//! - 64-bit integers, which proto3 JSON writes as strings, become numbers again;
//! - numbers inside `google.protobuf.Value`/`Struct` (always doubles in proto) become integers
//!   again when they are whole, as a REST client wrote them.
//!
//! A message this round trip cannot convert gets a hand conversion beside its handler.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use prost_reflect::{
    DescriptorPool, DynamicMessage, Kind, MessageDescriptor, ReflectMessage, Value as ReflectValue,
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use tonic::{Code, Status};

/// The compiled `vizier.v1` descriptors (for reflection and the JSON fix-ups).
pub const FILE_DESCRIPTOR_SET: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/vizier_descriptor.bin"));

static POOL: LazyLock<DescriptorPool> = LazyLock::new(|| {
    DescriptorPool::decode(FILE_DESCRIPTOR_SET).unwrap_or_else(|e| {
        tracing::error!("the compiled vizier.v1 descriptors don't decode: {e}");
        DescriptorPool::new()
    })
});

/// The descriptors of the generated messages.
pub fn descriptor_pool() -> &'static DescriptorPool {
    &POOL
}

/// A value that did not convert. Which side was wrong decides the status: a request the client
/// sent is its mistake, a reply the server built is ours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConvertError {
    /// A request does not fit the core input type.
    Request(String),
    /// A core result does not fit the reply message.
    Reply(String),
}

impl std::fmt::Display for ConvertError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConvertError::Request(m) => write!(f, "invalid request: {m}"),
            ConvertError::Reply(m) => write!(f, "couldn't build the reply: {m}"),
        }
    }
}

impl std::error::Error for ConvertError {}

impl From<ConvertError> for Status {
    fn from(e: ConvertError) -> Self {
        let (code, http) = match &e {
            ConvertError::Request(_) => (Code::InvalidArgument, 400),
            ConvertError::Reply(_) => (Code::Internal, 500),
        };
        let message = e.to_string();
        let envelope = serde_json::json!({ "status": http, "message": message, "data": null });
        crate::status::with_envelope(code, &message, &envelope)
    }
}

/// Any serializable value into any deserializable one with the same JSON shape.
pub fn convert<A: Serialize, B: DeserializeOwned>(a: &A) -> Result<B, String> {
    let value = serde_json::to_value(a).map_err(|e| e.to_string())?;
    serde_json::from_value(value).map_err(|e| e.to_string())
}

/// A generated message as the REST JSON of the same value.
pub fn proto_to_json<P: prost::Name + Serialize>(message: &P) -> Result<Value, String> {
    let mut value = serde_json::to_value(message).map_err(|e| e.to_string())?;
    normalize(&P::full_name(), &mut value);
    Ok(value)
}

/// A request message as the JSON body REST would have read. Every field is written
/// (`emit_fields`, so replies carry the fields REST always sends), so an unset enum would
/// arrive as its `*_UNSPECIFIED` name, which no core type knows; it is left out instead, as the
/// REST body leaves it out. Lists stay: proto cannot tell an empty one from an absent one, and
/// a required list may be empty.
pub fn request_json<P: prost::Name + Serialize>(message: &P) -> Result<Value, String> {
    let mut value = proto_to_json(message)?;
    if let Some(desc) = POOL.get_message_by_name(&P::full_name()) {
        drop_unset(&desc, &mut value);
    }
    Ok(value)
}

fn drop_unset(desc: &MessageDescriptor, value: &mut Value) {
    let Value::Object(map) = value else {
        return;
    };
    for field in desc.fields() {
        let Some(v) = map.get_mut(field.name()) else {
            continue;
        };
        let unset = match v {
            Value::String(name) => {
                matches!(field.kind(), Kind::Enum(_)) && name.ends_with("_UNSPECIFIED")
            }
            _ => false,
        };
        if unset {
            map.remove(field.name());
            continue;
        }
        if let Kind::Message(m) = field.kind()
            && !field.is_map()
        {
            match v {
                Value::Array(items) => items.iter_mut().for_each(|item| drop_unset(&m, item)),
                item => drop_unset(&m, item),
            }
        }
    }
}

/// A request message into the core input type.
pub fn to_core<P: prost::Name + Serialize, C: DeserializeOwned>(
    message: &P,
) -> Result<C, ConvertError> {
    let value = request_json(message).map_err(ConvertError::Request)?;
    serde_json::from_value(value).map_err(|e| ConvertError::Request(e.to_string()))
}

/// A request message into the core type of its body: the request's JSON without the parameter
/// fields (`params`), for requests whose body fields sit beside the path and query parameters.
pub fn body_to_core<P: prost::Name + Serialize, C: DeserializeOwned>(
    message: &P,
    params: &[&str],
) -> Result<C, ConvertError> {
    let mut value = request_json(message).map_err(ConvertError::Request)?;
    if let Value::Object(map) = &mut value {
        for p in params {
            map.remove(*p);
        }
    }
    serde_json::from_value(value).map_err(|e| ConvertError::Request(e.to_string()))
}

/// A core result into a reply message.
pub fn from_core<C: Serialize, P: DeserializeOwned>(value: &C) -> Result<P, ConvertError> {
    convert(value).map_err(ConvertError::Reply)
}

/// A core result into the `data` of a reply message (`{ "data": value }`).
pub fn reply<C: Serialize, P: DeserializeOwned + prost::Message + prost::Name + Default>(
    data: &C,
) -> Result<P, ConvertError> {
    let data = serde_json::to_value(data).map_err(|e| ConvertError::Reply(e.to_string()))?;
    // No data (REST's `204`, or `data: null`) is a reply with nothing set: some replies have no
    // `data` field at all.
    let reply = match data {
        Value::Null => serde_json::json!({}),
        data => serde_json::json!({ "data": data }),
    };
    let reply = serde_json::from_value(reply).map_err(|e| ConvertError::Reply(e.to_string()))?;
    fill_nulls(reply).map_err(ConvertError::Reply)
}

/// pbjson reads a JSON `null` inside a `google.protobuf.Value` as a value with nothing set,
/// which the wire cannot tell from no value: clients read it back empty and refuse to print it.
/// In a message that can hold a `Value`, each empty one becomes `null_value`.
pub fn fill_nulls<P: prost::Message + prost::Name + Default>(message: P) -> Result<P, String> {
    let Some(desc) = POOL.get_message_by_name(&P::full_name()) else {
        return Ok(message);
    };
    if !holds_value(&desc) {
        return Ok(message);
    }
    let mut dynamic = DynamicMessage::new(desc);
    dynamic.transcode_from(&message).map_err(|e| e.to_string())?;
    if !fill_message(&mut dynamic) {
        return Ok(message);
    }
    dynamic.transcode_to::<P>().map_err(|e| e.to_string())
}

/// Whether a message of this type can contain a `google.protobuf.Value`, at any depth.
fn holds_value(desc: &MessageDescriptor) -> bool {
    static KNOWN: LazyLock<Mutex<HashMap<String, bool>>> = LazyLock::new(Default::default);
    fn walk(desc: &MessageDescriptor, seen: &mut HashSet<String>) -> bool {
        if desc.full_name() == "google.protobuf.Value" {
            return true;
        }
        if !seen.insert(desc.full_name().to_string()) {
            return false;
        }
        desc.fields().any(|f| matches!(f.kind(), Kind::Message(m) if walk(&m, seen)))
    }
    let mut known = KNOWN.lock().unwrap_or_else(|p| p.into_inner());
    *known
        .entry(desc.full_name().to_string())
        .or_insert_with(|| walk(desc, &mut HashSet::new()))
}

/// Sets every empty `Value` in `message` to `null_value`; true if it changed any.
fn fill_message(message: &mut DynamicMessage) -> bool {
    let desc = message.descriptor();
    if desc.full_name() == "google.protobuf.Value" {
        if desc.fields().any(|f| message.has_field(&f)) {
            return message.fields_mut().fold(false, |changed, (_, v)| fill_field(v) | changed);
        }
        message.set_field_by_name("null_value", ReflectValue::EnumNumber(0));
        return true;
    }
    message.fields_mut().fold(false, |changed, (_, v)| fill_field(v) | changed)
}

fn fill_field(value: &mut ReflectValue) -> bool {
    match value {
        ReflectValue::Message(m) => fill_message(m),
        ReflectValue::List(items) => items.iter_mut().fold(false, |changed, v| fill_field(v) | changed),
        ReflectValue::Map(map) => map.values_mut().fold(false, |changed, v| fill_field(v) | changed),
        _ => false,
    }
}

/// REST JSON → message → REST JSON: what the round-trip test checks for every message.
pub fn json_round_trip<P: prost::Name + Serialize + DeserializeOwned>(
    json: Value,
) -> Result<Value, String> {
    let message: P =
        serde_json::from_value(json).map_err(|e| format!("into {}: {e}", P::full_name()))?;
    proto_to_json(&message)
}

/// Undoes the proto3 JSON mapping's differences from REST JSON in `value`, a message of type
/// `full_name` (`vizier.v1.Foo`) as pbjson wrote it.
pub fn normalize(full_name: &str, value: &mut Value) {
    if let Some(desc) = POOL.get_message_by_name(full_name) {
        fix_message(&desc, value);
    }
}

fn fix_message(desc: &MessageDescriptor, value: &mut Value) {
    match desc.full_name() {
        "google.protobuf.Value" | "google.protobuf.Struct" | "google.protobuf.ListValue" => {
            return whole_numbers(value);
        }
        _ => {}
    }
    let Value::Object(map) = value else {
        return;
    };
    for field in desc.fields() {
        let Some(v) = map.get_mut(field.name()) else {
            continue;
        };
        if field.is_map() {
            let Kind::Message(entry) = field.kind() else {
                continue;
            };
            let kind = entry.map_entry_value_field().kind();
            if let Value::Object(entries) = v {
                entries.values_mut().for_each(|v| fix_kind(&kind, v));
            }
        } else if field.is_list() {
            if let Value::Array(items) = v {
                let kind = field.kind();
                items.iter_mut().for_each(|v| fix_kind(&kind, v));
            }
        } else {
            fix_kind(&field.kind(), v);
        }
    }
}

fn fix_kind(kind: &Kind, value: &mut Value) {
    match kind {
        Kind::Int64 | Kind::Sint64 | Kind::Sfixed64 => {
            if let Some(n) = value.as_str().and_then(|s| s.parse::<i64>().ok()) {
                *value = Value::from(n);
            }
        }
        Kind::Uint64 | Kind::Fixed64 => {
            if let Some(n) = value.as_str().and_then(|s| s.parse::<u64>().ok()) {
                *value = Value::from(n);
            }
        }
        Kind::Message(m) => fix_message(m, value),
        _ => {}
    }
}

/// Free-form JSON passes through proto as doubles; a whole one was an integer on the REST side.
fn whole_numbers(value: &mut Value) {
    match value {
        Value::Number(n) if n.is_f64() => {
            if let Some(f) = n.as_f64()
                && f.is_finite()
                && f.fract() == 0.0
                && f.abs() < 9.007_199_254_740_992e15
            {
                *value = Value::from(f as i64);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(whole_numbers),
        Value::Object(map) => map.values_mut().for_each(whole_numbers),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn whole_doubles_become_integers() {
        let mut v = json!({ "a": 3.0, "b": [1.5, 2.0, "x"], "c": { "d": -4.0 } });
        whole_numbers(&mut v);
        assert_eq!(v, json!({ "a": 3, "b": [1.5, 2, "x"], "c": { "d": -4 } }));
    }

    #[test]
    fn a_null_in_a_value_reaches_the_wire_as_null() {
        use crate::proto::ListAgentCoreHistoryResponse;
        use pbjson_types::value::Kind as ValueKind;
        use prost::Message;

        let reply: ListAgentCoreHistoryResponse =
            reply(&json!({ "items": [{ "a": null }, null], "next": null })).expect("reply");
        // As a client would see it: decoded from the bytes sent.
        let sent = ListAgentCoreHistoryResponse::decode(reply.encode_to_vec().as_slice()).expect("decode");
        fn nulls(v: &pbjson_types::Value) -> (usize, usize) {
            match &v.kind {
                None => (0, 1),
                Some(ValueKind::NullValue(_)) => (1, 0),
                Some(ValueKind::ListValue(l)) => l.values.iter().map(nulls).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1)),
                Some(ValueKind::StructValue(s)) => s.fields.values().map(nulls).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1)),
                Some(_) => (0, 0),
            }
        }
        assert_eq!(nulls(sent.data.as_ref().expect("data")), (3, 0), "three nulls, no empty values");
        assert_eq!(
            proto_to_json(&sent).expect("json"),
            json!({ "data": { "items": [{ "a": null }, null], "next": null } })
        );
    }

    #[test]
    fn convert_goes_through_json() {
        #[derive(serde::Serialize)]
        struct A {
            id: String,
            n: i64,
        }
        #[derive(serde::Deserialize, Debug, PartialEq)]
        struct B {
            n: i64,
            id: String,
        }
        let b: B = convert(&A {
            id: "x".into(),
            n: 7,
        })
        .unwrap();
        assert_eq!(
            b,
            B {
                n: 7,
                id: "x".into()
            }
        );
    }

    #[test]
    fn a_bad_request_is_invalid_argument_and_a_bad_reply_internal() {
        let req: Status = ConvertError::Request("missing field `name`".into()).into();
        assert_eq!(req.code(), Code::InvalidArgument);
        assert_eq!(crate::status::envelope(&req).unwrap()["status"], json!(400));
        let rep: Status = ConvertError::Reply("x".into()).into();
        assert_eq!(rep.code(), Code::Internal);
    }

    #[test]
    fn the_descriptors_decode() {
        assert!(
            descriptor_pool()
                .get_message_by_name("vizier.v1.BlobChunk")
                .is_some()
        );
    }
}
