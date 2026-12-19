//! The proto generator: renders the `vizier.v1` proto from the REST API's OpenAPI document.
//!
//! One service per OpenAPI tag, one rpc per operation id, one message per component schema.
//! Every message is shaped so that its proto3 JSON (as `pbjson` writes it, with field names kept)
//! is the JSON the REST API sends for the same value; that is what lets handlers convert through
//! serde instead of by hand. Where proto cannot hold a JSON shape (untagged unions, arrays of
//! arrays, nullable list items), the field is a `google.protobuf.Value`.
//!
//! Used by `tests/proto_in_sync.rs` (which checks in the result) and `tests/round_trip.rs`; the
//! server never runs it.

mod lock;
mod render;
mod sample;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::Value;

pub use lock::FieldNumbers;

/// The proto package every file declares.
pub const PACKAGE: &str = "vizier.v1";
/// The file holding the component schemas and the shared stream messages.
pub const TYPES_FILE: &str = "types.proto";

/// What one generation produces.
#[derive(Debug)]
pub struct Generated {
    /// File name (under `proto/vizier/v1/`) → contents.
    pub files: BTreeMap<String, String>,
    /// The updated `field-numbers.lock`.
    pub lock: String,
    /// JSON samples per message (by name, without the package), built from the OpenAPI schema
    /// the message came from: REST JSON that the message must carry unchanged.
    pub samples: BTreeMap<String, Vec<Value>>,
    /// Every operation and where it went: `(operation_id, service, rpc)`.
    pub operations: Vec<(String, String, String)>,
}

/// A WebSocket operation (`101 Switching Protocols`) and the typed stream it becomes. Its frames
/// come from the component schemas of these names when the OpenAPI document has them; until then
/// they are messages carrying the frame's JSON as one `google.protobuf.Value`.
struct StreamSpec {
    operation_id: &'static str,
    /// The client's frames; `None` for a server-only stream.
    client: Option<&'static str>,
    server: &'static str,
}

const STREAMS: &[StreamSpec] = &[
    StreamSpec { operation_id: "stream_topic_chat", client: Some("ChatClientFrame"), server: "ChatServerFrame" },
    StreamSpec { operation_id: "stream_inbox", client: None, server: "InboxEvent" },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scalar {
    String,
    Bool,
    Int32,
    Uint32,
    Int64,
    Uint64,
    Float,
    Double,
    Bytes,
}

impl Scalar {
    fn proto(self) -> &'static str {
        match self {
            Scalar::String => "string",
            Scalar::Bool => "bool",
            Scalar::Int32 => "int32",
            Scalar::Uint32 => "uint32",
            Scalar::Int64 => "int64",
            Scalar::Uint64 => "uint64",
            Scalar::Float => "float",
            Scalar::Double => "double",
            Scalar::Bytes => "bytes",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ty {
    Scalar(Scalar),
    Message(String),
    /// An enum wrapper message; the field's type is `<name>.Enum`.
    Enum(String),
    Value,
    Struct,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Label {
    Plain,
    Optional,
    Repeated,
    Map,
}

#[derive(Debug, Clone)]
pub(crate) struct FieldDef {
    pub name: String,
    pub ty: Ty,
    pub label: Label,
    pub doc: Option<String>,
    /// Member of the message's one `oneof`.
    pub in_oneof: bool,
}

#[derive(Debug, Clone)]
pub(crate) enum Body {
    Fields(Vec<FieldDef>),
    /// A unit-variant enum, rendered as a wrapper message holding `enum Enum`.
    Enum(Vec<String>),
}

#[derive(Debug, Clone)]
pub(crate) struct MessageDef {
    pub name: String,
    pub doc: Option<String>,
    pub file: String,
    pub body: Body,
    /// The name of the `oneof` when some fields are in it.
    pub oneof: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct RpcDef {
    pub name: String,
    pub doc: Option<String>,
    pub request: String,
    pub response: String,
    pub client_stream: bool,
    pub server_stream: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct ServiceDef {
    pub name: String,
    pub doc: Option<String>,
    pub file: String,
    pub rpcs: Vec<RpcDef>,
}

/// Where a message's samples come from.
#[derive(Debug, Clone)]
enum SampleSource {
    Schema(Value),
    Request { params: Vec<(String, Value)>, body: Option<(bool, Value)> },
    Response(Option<Value>),
}

/// The JSON shape of a schema, with `$ref`s to components that are not messages of their own
/// (aliases, maps, arrays) followed.
#[derive(Debug, Clone)]
enum Shape {
    Scalar(Scalar),
    /// A component that becomes a message or an enum.
    Named(String),
    Array(Box<Shape>),
    Map(Box<Shape>),
    Object(ObjView),
    Enum(Vec<String>),
    Union(Vec<Value>),
    Any,
    Struct,
}

#[derive(Debug, Clone, Default)]
struct ObjView {
    props: Vec<(String, Value)>,
    required: BTreeSet<String>,
    doc: Option<String>,
    /// The schema the view came from, for samples.
    schema: Value,
}

enum UnionKind {
    /// `{"variant": value}`: a proto `oneof`.
    External(Vec<(String, Value)>),
    /// `{"tag": "variant", ...fields}`: one message with the tag and every variant's fields.
    Internal { tag: String, values: Vec<String>, variants: Vec<ObjView> },
    Untyped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CompKind {
    /// Becomes a message (or enum wrapper) of its own name.
    Def,
    /// Read through: an alias, a map, an array, a union proto cannot type.
    Transparent,
}

pub fn generate(openapi: &Value, lock: &str) -> Result<Generated, String> {
    let mut g = Gen::new(openapi)?;
    g.operations()?;
    let mut numbers = FieldNumbers::parse(lock)?;
    let files = render::files(&g.defs, &g.services, &mut numbers);
    let samples = g
        .sources
        .iter()
        .map(|(name, src)| (name.clone(), sample::for_source(openapi, src)))
        .collect();
    Ok(Generated { files, lock: numbers.render(), samples, operations: g.op_index })
}

struct Gen<'a> {
    schemas: &'a serde_json::Map<String, Value>,
    doc: &'a Value,
    defs: BTreeMap<String, MessageDef>,
    sources: BTreeMap<String, SampleSource>,
    services: BTreeMap<String, ServiceDef>,
    op_index: Vec<(String, String, String)>,
    comp_kinds: HashMap<String, CompKind>,
    in_progress: BTreeSet<String>,
    /// (owner, field) → name of the inline message made for it.
    inline_names: HashMap<(String, String), String>,
    /// Components merged into the request of the one rpc that uses them.
    merged: BTreeSet<String>,
    ref_counts: HashMap<String, usize>,
}

impl<'a> Gen<'a> {
    fn new(doc: &'a Value) -> Result<Self, String> {
        static EMPTY: std::sync::LazyLock<serde_json::Map<String, Value>> =
            std::sync::LazyLock::new(serde_json::Map::new);
        let schemas = doc
            .pointer("/components/schemas")
            .and_then(Value::as_object)
            .unwrap_or(&EMPTY);
        let mut ref_counts = HashMap::new();
        count_refs(doc, &mut ref_counts);
        Ok(Self {
            schemas,
            doc,
            defs: BTreeMap::new(),
            sources: BTreeMap::new(),
            services: BTreeMap::new(),
            op_index: Vec::new(),
            comp_kinds: HashMap::new(),
            in_progress: BTreeSet::new(),
            inline_names: HashMap::new(),
            merged: BTreeSet::new(),
            ref_counts,
        })
    }

    fn operations(&mut self) -> Result<(), String> {
        let paths = self
            .doc
            .get("paths")
            .and_then(Value::as_object)
            .ok_or("the OpenAPI document has no paths")?;
        let tag_docs: HashMap<String, String> = self
            .doc
            .get("tags")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|t| Some((t.get("name")?.as_str()?.to_string(), t.get("description")?.as_str()?.to_string())))
            .collect();
        let mut ops = Vec::new();
        for (path, item) in paths {
            for method in ["get", "put", "post", "delete", "patch"] {
                if let Some(op) = item.get(method) {
                    let id = op
                        .get("operationId")
                        .and_then(Value::as_str)
                        .ok_or_else(|| format!("{method} {path} has no operation id"))?;
                    let tag = op
                        .get("tags")
                        .and_then(Value::as_array)
                        .and_then(|t| t.first())
                        .and_then(Value::as_str)
                        .ok_or_else(|| format!("{method} {path} has no tag"))?;
                    ops.push((tag.to_string(), id.to_string(), path.clone(), op));
                }
            }
        }
        ops.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
        for (tag, id, path, op) in ops {
            let service = pascal(&tag);
            let file = format!("{tag}.proto");
            let rpc = self.operation(&file, &id, &path, op)?;
            self.op_index.push((id.clone(), service.clone(), rpc.name.clone()));
            self.services
                .entry(service.clone())
                .or_insert_with(|| ServiceDef {
                    name: service,
                    doc: tag_docs.get(&tag).cloned(),
                    file,
                    rpcs: Vec::new(),
                })
                .rpcs
                .push(rpc);
        }
        Ok(())
    }

    fn operation(&mut self, file: &str, id: &str, path: &str, op: &Value) -> Result<RpcDef, String> {
        let rpc = pascal(id);
        let doc = [op.get("summary"), op.get("description")]
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>();
        let doc = (!doc.is_empty()).then(|| doc.join("\n\n"));
        let responses = op.get("responses").and_then(Value::as_object);

        if responses.is_some_and(|r| r.contains_key("101")) {
            let spec = STREAMS
                .iter()
                .find(|s| s.operation_id == id)
                .ok_or_else(|| format!("WebSocket operation `{id}` has no stream in gen::STREAMS"))?;
            let server = self.frame(spec.server);
            let request = match spec.client {
                Some(client) => self.frame(client),
                None => self.request(file, &rpc, path, op, false)?,
            };
            return Ok(RpcDef {
                name: rpc,
                doc,
                request,
                response: server,
                client_stream: spec.client.is_some(),
                server_stream: true,
            });
        }

        // The first success with a body decides the reply.
        let mut success: Option<(String, Value)> = None;
        if let Some(responses) = responses {
            let mut codes: Vec<&String> = responses.keys().filter(|c| c.starts_with('2')).collect();
            codes.sort();
            for code in codes {
                if let Some(content) = responses[code].get("content").and_then(Value::as_object)
                    && let Some((ct, media)) = content.iter().next()
                {
                    success = Some((ct.clone(), media.get("schema").cloned().unwrap_or(Value::Null)));
                    break;
                }
            }
        }
        let bytes = success.as_ref().is_some_and(|(ct, _)| ct != "application/json");
        let request = self.request(file, &rpc, path, op, bytes)?;
        if bytes {
            self.blob_types();
            return Ok(RpcDef {
                name: rpc,
                doc,
                request,
                response: "BlobChunk".into(),
                client_stream: false,
                server_stream: true,
            });
        }
        let response = self.rpc_message_name(&rpc, "Response");
        let data = success.map(|(_, schema)| self.unwrap_envelope(&schema));
        let fields = match &data {
            Some(schema) => vec![self.field(&response, file, "data", schema, true)],
            None => vec![],
        };
        self.add_def(MessageDef { name: response.clone(), doc: None, file: file.into(), body: Body::Fields(fields), oneof: None });
        self.sources.insert(response.clone(), SampleSource::Response(data));
        Ok(RpcDef { name: rpc, doc, request, response, client_stream: false, server_stream: false })
    }

    /// `<Rpc>Request` / `<Rpc>Response`, or `<Rpc>Rpc…` when a component already has the name.
    fn rpc_message_name(&self, rpc: &str, suffix: &str) -> String {
        let plain = format!("{rpc}{suffix}");
        if self.schemas.contains_key(&plain) && !self.merged.contains(&plain) {
            format!("{rpc}Rpc{suffix}")
        } else {
            plain
        }
    }

    fn request(&mut self, file: &str, rpc: &str, path: &str, op: &Value, bytes: bool) -> Result<String, String> {
        // Path parameters first, in path order, then the others as declared.
        let order: Vec<String> = path
            .split('/')
            .filter_map(|seg| seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')))
            .map(str::to_string)
            .collect();
        let mut params: Vec<(String, Value, bool)> = op
            .get("parameters")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|p| p.get("in").and_then(Value::as_str) != Some("header"))
            .filter_map(|p| {
                let name = p.get("name")?.as_str()?.to_string();
                let required = p.get("required").and_then(Value::as_bool).unwrap_or(false);
                let mut schema = p.get("schema").cloned().unwrap_or(Value::Null);
                if let (Some(d), Some(obj)) = (p.get("description"), schema.as_object_mut()) {
                    obj.entry("description").or_insert(d.clone());
                }
                Some((name, schema, required))
            })
            .collect();
        params.sort_by_key(|(name, _, _)| order.iter().position(|o| o == name).unwrap_or(usize::MAX));

        let body = op
            .pointer("/requestBody/content")
            .and_then(Value::as_object)
            .and_then(|c| c.iter().next())
            .map(|(ct, media)| (ct.clone(), media.get("schema").cloned().unwrap_or(Value::Null)));
        let body_required = op.pointer("/requestBody/required").and_then(Value::as_bool).unwrap_or(false);

        // A body that is a component used nowhere else, named exactly `<Rpc>Request`, is that
        // request: one message rather than two of the same name.
        let wanted = format!("{rpc}Request");
        if let Some((_, schema)) = &body
            && ref_name(schema) == Some(wanted.as_str())
            && self.ref_counts.get(&wanted) == Some(&1)
        {
            self.merged.insert(wanted.clone());
        }
        let name = self.rpc_message_name(rpc, "Request");

        let mut fields = Vec::new();
        for (pname, schema, required) in &params {
            fields.push(self.field(&name, file, pname, schema, *required));
        }
        let mut source_body = None;
        match body {
            // A form's named parts are fields like a JSON body's (a file part is `bytes`); any
            // other body is the bytes as sent.
            Some((ct, _)) if ct != "application/json" && ct != "multipart/form-data" => {
                fields.push(FieldDef { name: "body".into(), ty: Ty::Scalar(Scalar::Bytes), label: Label::Plain, doc: None, in_oneof: false });
            }
            Some((_, schema)) => {
                let flat = self.flat_body(&schema).filter(|view| {
                    view.props.iter().all(|(p, _)| params.iter().all(|(q, _, _)| q != p) && !(bytes && p == "range"))
                });
                match flat {
                    Some(view) => {
                        let owner = ref_name(&schema).map(|n| if self.merged.contains(n) { name.clone() } else { n.to_string() });
                        let owner = owner.unwrap_or_else(|| name.clone());
                        let owner_file = self.defs.get(&owner).map(|d| d.file.clone()).unwrap_or_else(|| {
                            if owner == name { file.to_string() } else { TYPES_FILE.to_string() }
                        });
                        for (p, s) in &view.props {
                            fields.push(self.field(&owner, &owner_file, p, s, view.required.contains(p)));
                        }
                        source_body = Some((true, schema));
                    }
                    None => {
                        fields.push(self.field(&name, file, "body", &schema, body_required));
                        source_body = Some((false, schema));
                    }
                }
            }
            None => {}
        }
        if bytes {
            fields.push(FieldDef {
                name: "range".into(),
                ty: Ty::Scalar(Scalar::String),
                label: Label::Optional,
                doc: Some("An HTTP `Range` value (`bytes=0-1023`) to stream part of the content.".into()),
                in_oneof: false,
            });
        }
        let doc = self.merged.contains(&name).then(|| self.schemas.get(&name).and_then(description)).flatten();
        self.add_def(MessageDef { name: name.clone(), doc, file: file.into(), body: Body::Fields(fields), oneof: None });
        self.sources.insert(
            name.clone(),
            SampleSource::Request {
                params: params.into_iter().map(|(n, s, _)| (n, s)).collect(),
                body: source_body,
            },
        );
        Ok(name)
    }

    /// A body whose fields can sit beside the parameters: an object component (or inline object).
    fn flat_body(&mut self, schema: &Value) -> Option<ObjView> {
        match self.shape(schema, 0).0 {
            Shape::Named(n) => {
                let s = self.schemas.get(&n)?.clone();
                match self.shape(&s, 0).0 {
                    Shape::Object(view) => Some(view),
                    _ => None,
                }
            }
            Shape::Object(view) => Some(view),
            _ => None,
        }
    }

    /// `APIResponse_X` → the schema of its `data`.
    fn unwrap_envelope(&self, schema: &Value) -> Value {
        if let Some(name) = ref_name(schema)
            && name.starts_with("APIResponse")
            && let Some(data) = self.schemas.get(name).and_then(|s| s.pointer("/properties/data"))
        {
            return data.clone();
        }
        schema.clone()
    }

    fn frame(&mut self, name: &str) -> String {
        if self.schemas.contains_key(name) {
            self.ensure_component(name);
            return name.to_string();
        }
        if !self.defs.contains_key(name) {
            self.add_def(MessageDef {
                name: name.into(),
                doc: Some("A frame of the stream, as the JSON the WebSocket carries. Typed once the frame types are in the OpenAPI document.".into()),
                file: TYPES_FILE.into(),
                body: Body::Fields(vec![FieldDef { name: "json".into(), ty: Ty::Value, label: Label::Plain, doc: None, in_oneof: false }]),
                oneof: None,
            });
        }
        name.to_string()
    }

    fn blob_types(&mut self) {
        if self.defs.contains_key("BlobChunk") {
            return;
        }
        let field = |name: &str, ty: Ty, label: Label, doc: &str, in_oneof: bool| FieldDef {
            name: name.into(),
            ty,
            label,
            doc: Some(doc.into()),
            in_oneof,
        };
        self.add_def(MessageDef {
            name: "BlobChunk".into(),
            doc: Some("One piece of a byte stream: the first carries the header, the others the bytes in order.".into()),
            file: TYPES_FILE.into(),
            body: Body::Fields(vec![
                field("header", Ty::Message("BlobHeader".into()), Label::Plain, "What the stream holds; first only.", true),
                field("data", Ty::Scalar(Scalar::Bytes), Label::Plain, "The next bytes.", true),
            ]),
            oneof: Some("part".into()),
        });
        self.add_def(MessageDef {
            name: "BlobHeader".into(),
            doc: Some("What a byte stream holds, sent before its bytes.".into()),
            file: TYPES_FILE.into(),
            body: Body::Fields(vec![
                field("content_type", Ty::Scalar(Scalar::String), Label::Plain, "The media type, as REST's `Content-Type`.", false),
                field("length", Ty::Scalar(Scalar::Uint64), Label::Optional, "The number of bytes that follow, when known.", false),
                field("name", Ty::Scalar(Scalar::String), Label::Optional, "A file name, as REST's `Content-Disposition`.", false),
                field("range", Ty::Scalar(Scalar::String), Label::Optional, "The part sent, as REST's `Content-Range`, for a ranged request.", false),
            ]),
            oneof: None,
        });
    }

    fn add_def(&mut self, def: MessageDef) {
        self.defs.insert(def.name.clone(), def);
    }

    fn comp_kind(&mut self, name: &str) -> CompKind {
        if let Some(k) = self.comp_kinds.get(name) {
            return *k;
        }
        if self.in_progress.contains(name) {
            // A cycle through this component: only messages can recurse.
            return CompKind::Def;
        }
        let Some(schema) = self.schemas.get(name).cloned() else {
            return CompKind::Transparent;
        };
        self.in_progress.insert(name.to_string());
        let kind = match self.shape_inner(&schema, 0).0 {
            Shape::Object(_) => CompKind::Def,
            Shape::Enum(values) if enum_values_ok(name, &values) => CompKind::Def,
            Shape::Union(alts) => match self.union_kind(&alts) {
                UnionKind::Untyped => CompKind::Transparent,
                _ => CompKind::Def,
            },
            _ => CompKind::Transparent,
        };
        self.in_progress.remove(name);
        self.comp_kinds.insert(name.to_string(), kind);
        kind
    }

    /// The shape of `schema` and whether it may be null.
    fn shape(&mut self, schema: &Value, depth: usize) -> (Shape, bool) {
        if let Some(name) = ref_name(schema) {
            let name = name.to_string();
            if depth > 32 {
                return (Shape::Any, false);
            }
            return match self.comp_kind(&name) {
                CompKind::Def => (Shape::Named(name), false),
                CompKind::Transparent => match self.schemas.get(&name).cloned() {
                    Some(s) => self.shape(&s, depth + 1),
                    None => (Shape::Any, false),
                },
            };
        }
        self.shape_inner(schema, depth)
    }

    fn shape_inner(&mut self, schema: &Value, depth: usize) -> (Shape, bool) {
        let Some(obj) = schema.as_object() else {
            return (Shape::Any, false);
        };
        if let Some(name) = ref_name(schema) {
            // A component's own schema can be a bare `$ref` to another.
            let name = name.to_string();
            return match self.schemas.get(&name).cloned() {
                Some(s) if depth < 32 => self.shape(&s, depth + 1),
                _ => (Shape::Any, false),
            };
        }
        for key in ["oneOf", "anyOf"] {
            if let Some(alts) = obj.get(key).and_then(Value::as_array) {
                let nullable = alts.iter().any(is_null_schema);
                let rest: Vec<Value> = alts.iter().filter(|a| !is_null_schema(a)).cloned().collect();
                return match rest.len() {
                    0 => (Shape::Any, true),
                    1 => {
                        let (s, n) = self.shape(&rest[0], depth + 1);
                        (s, n || nullable)
                    }
                    _ => (Shape::Union(rest), nullable),
                };
            }
        }
        if let Some(parts) = obj.get("allOf").and_then(Value::as_array) {
            if parts.len() == 1 {
                return self.shape(&parts[0], depth + 1);
            }
            let mut merged = ObjView { schema: schema.clone(), doc: description(schema), ..Default::default() };
            for part in parts {
                match self.obj_view(part, depth + 1) {
                    Some(view) => {
                        for (p, s) in view.props {
                            if let Some(slot) = merged.props.iter_mut().find(|(q, _)| *q == p) {
                                slot.1 = s;
                            } else {
                                merged.props.push((p, s));
                            }
                        }
                        merged.required.extend(view.required);
                    }
                    None => return (Shape::Any, false),
                }
            }
            return (Shape::Object(merged), false);
        }

        let (ty, nullable) = match obj.get("type") {
            Some(Value::String(t)) => (Some(t.as_str()), false),
            Some(Value::Array(ts)) => {
                let nullable = ts.iter().any(|t| t == "null");
                let rest: Vec<&str> = ts.iter().filter_map(Value::as_str).filter(|t| *t != "null").collect();
                match rest.as_slice() {
                    [one] => (Some(*one), nullable),
                    [] => return (Shape::Any, true),
                    _ => return (Shape::Any, nullable),
                }
            }
            _ => (None, false),
        };
        let format = obj.get("format").and_then(Value::as_str);
        let unsigned = obj.get("minimum").and_then(Value::as_f64).is_some_and(|m| m >= 0.0);
        let shape = match ty {
            Some("string") => match obj.get("enum").and_then(Value::as_array) {
                Some(values) => match values.iter().map(|v| v.as_str().map(str::to_string)).collect::<Option<Vec<_>>>() {
                    Some(values) => Shape::Enum(values),
                    None => Shape::Scalar(Scalar::String),
                },
                None if format == Some("binary") => Shape::Scalar(Scalar::Bytes),
                None => Shape::Scalar(Scalar::String),
            },
            Some("integer") => Shape::Scalar(match (format, unsigned) {
                (Some("int32"), false) => Scalar::Int32,
                (Some("int32"), true) => Scalar::Uint32,
                (Some("uint32"), _) => Scalar::Uint32,
                (Some("int64"), false) => Scalar::Int64,
                (_, true) => Scalar::Uint64,
                _ => Scalar::Int64,
            }),
            Some("number") => Shape::Scalar(if format == Some("float") { Scalar::Float } else { Scalar::Double }),
            Some("boolean") => Shape::Scalar(Scalar::Bool),
            Some("array") => match obj.get("items") {
                Some(items) => {
                    let (inner, null_items) = self.shape(items, depth + 1);
                    if null_items { Shape::Array(Box::new(Shape::Any)) } else { Shape::Array(Box::new(inner)) }
                }
                None => Shape::Array(Box::new(Shape::Any)),
            },
            Some("object") | None => {
                let has_props = obj.get("properties").and_then(Value::as_object).is_some_and(|p| !p.is_empty());
                let extra = obj.get("additionalProperties").filter(|a| **a != Value::Bool(false));
                match (has_props, extra) {
                    // Named fields plus any others (a flattened map): proto has no such message.
                    (true, Some(_)) => Shape::Any,
                    (true, None) => match self.obj_view(schema, depth) {
                        Some(view) => Shape::Object(view),
                        None => Shape::Any,
                    },
                    (false, Some(Value::Object(ap))) if !ap.is_empty() => {
                        let (inner, null_values) = self.shape(&Value::Object(ap.clone()), depth + 1);
                        if null_values { Shape::Map(Box::new(Shape::Any)) } else { Shape::Map(Box::new(inner)) }
                    }
                    _ if ty == Some("object") => Shape::Struct,
                    _ => match obj.get("enum").and_then(Value::as_array) {
                        Some(values) => match values.iter().map(|v| v.as_str().map(str::to_string)).collect::<Option<Vec<_>>>() {
                            Some(values) => Shape::Enum(values),
                            None => Shape::Any,
                        },
                        None => Shape::Any,
                    },
                }
            }
            Some(_) => Shape::Any,
        };
        (shape, nullable)
    }

    /// The fields of an object schema (through `$ref` and `allOf`).
    fn obj_view(&mut self, schema: &Value, depth: usize) -> Option<ObjView> {
        if depth > 32 {
            return None;
        }
        if let Some(name) = ref_name(schema) {
            let s = self.schemas.get(name)?.clone();
            return self.obj_view(&s, depth + 1);
        }
        let obj = schema.as_object()?;
        if obj.contains_key("allOf") {
            return match self.shape_inner(schema, depth).0 {
                Shape::Object(view) => Some(view),
                _ => None,
            };
        }
        let props = obj.get("properties").and_then(Value::as_object)?;
        if obj.get("additionalProperties").is_some_and(|a| *a != Value::Bool(false)) {
            return None;
        }
        Some(ObjView {
            props: props.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            required: obj
                .get("required")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect(),
            doc: description(schema),
            schema: schema.clone(),
        })
    }

    fn union_kind(&mut self, alts: &[Value]) -> UnionKind {
        let views: Option<Vec<ObjView>> = alts.iter().map(|a| self.obj_view(a, 0)).collect();
        let Some(views) = views else {
            return UnionKind::Untyped;
        };
        // Externally tagged: every alternative is `{"variant": value}`.
        let external = views.iter().all(|v| v.props.len() == 1 && v.required.contains(&v.props[0].0));
        if external {
            let variants: Vec<(String, Value)> = views.iter().map(|v| v.props[0].clone()).collect();
            let names: BTreeSet<&String> = variants.iter().map(|(n, _)| n).collect();
            let fits = names.len() == variants.len()
                && variants.iter().all(|(n, s)| {
                    is_ident(n) && !matches!(self.shape(s, 0), (Shape::Array(_) | Shape::Map(_), _) | (_, true))
                });
            return if fits { UnionKind::External(variants) } else { UnionKind::Untyped };
        }
        // Internally tagged: one property, required everywhere, is a one-value string enum.
        let candidates: Vec<String> = views[0]
            .props
            .iter()
            .map(|(p, _)| p.clone())
            .filter(|p| views[0].required.contains(p))
            .collect();
        for tag in candidates {
            let values: Option<Vec<String>> = views
                .iter()
                .map(|v| {
                    if !v.required.contains(&tag) {
                        return None;
                    }
                    let s = &v.props.iter().find(|(p, _)| *p == tag)?.1;
                    match s.get("enum").and_then(Value::as_array).map(Vec::as_slice) {
                        Some([one]) => one.as_str().map(str::to_string),
                        _ => s.get("const").and_then(Value::as_str).map(str::to_string),
                    }
                })
                .collect();
            if let Some(values) = values
                && values.iter().collect::<BTreeSet<_>>().len() == values.len()
            {
                return UnionKind::Internal { tag, values, variants: views };
            }
        }
        UnionKind::Untyped
    }

    fn ensure_component(&mut self, name: &str) {
        if self.defs.contains_key(name) || self.merged.contains(name) || self.in_progress.contains(name) {
            return;
        }
        let Some(schema) = self.schemas.get(name).cloned() else {
            return;
        };
        self.in_progress.insert(name.to_string());
        let doc = description(&schema);
        let shape = self.shape_inner(&schema, 0).0;
        self.build_def(name, TYPES_FILE, doc, shape, &schema);
        self.in_progress.remove(name);
    }

    /// Makes the message (or enum wrapper) `name` for an object, enum or typed union shape.
    fn build_def(&mut self, name: &str, file: &str, doc: Option<String>, shape: Shape, schema: &Value) {
        // Reserve the name first so recursive references resolve to it.
        self.add_def(MessageDef { name: name.into(), doc: doc.clone(), file: file.into(), body: Body::Fields(vec![]), oneof: None });
        let (body, oneof) = match shape {
            Shape::Object(view) => {
                let fields = view
                    .props
                    .iter()
                    .map(|(p, s)| self.field(name, file, p, s, view.required.contains(p)))
                    .collect();
                self.sources.insert(name.into(), SampleSource::Schema(schema.clone()));
                (Body::Fields(fields), None)
            }
            Shape::Enum(values) => (Body::Enum(values), None),
            Shape::Union(alts) => match self.union_kind(&alts) {
                UnionKind::External(variants) => {
                    let fields = variants
                        .iter()
                        .map(|(v, s)| {
                            let mut f = self.field(name, file, v, s, true);
                            f.in_oneof = true;
                            f.label = Label::Plain;
                            f
                        })
                        .collect::<Vec<_>>();
                    let oneof = if fields.iter().any(|f| f.name == "variant") { "variant_" } else { "variant" };
                    self.sources.insert(name.into(), SampleSource::Schema(schema.clone()));
                    (Body::Fields(fields), Some(oneof.to_string()))
                }
                UnionKind::Internal { tag, values, variants } => {
                    let mut fields: Vec<FieldDef> = vec![FieldDef {
                        name: tag.clone(),
                        ty: Ty::Scalar(Scalar::String),
                        label: Label::Plain,
                        doc: Some(format!(
                            "Which variant this is: {}.",
                            values.iter().map(|v| format!("`{v}`")).collect::<Vec<_>>().join(", ")
                        )),
                        in_oneof: false,
                    }];
                    for view in &variants {
                        for (p, s) in &view.props {
                            if *p == tag {
                                continue;
                            }
                            let f = self.field(name, file, p, s, false);
                            match fields.iter_mut().find(|g| g.name == *p) {
                                Some(g) if g.ty == f.ty && g.label == f.label => {}
                                Some(g) => {
                                    // The variants disagree on this field's type.
                                    g.ty = Ty::Value;
                                    g.label = Label::Plain;
                                }
                                None => fields.push(f),
                            }
                        }
                    }
                    self.sources.insert(name.into(), SampleSource::Schema(schema.clone()));
                    (Body::Fields(fields), None)
                }
                UnionKind::Untyped => (Body::Fields(vec![]), None),
            },
            _ => (Body::Fields(vec![]), None),
        };
        self.add_def(MessageDef { name: name.into(), doc, file: file.into(), body, oneof });
    }

    fn field(&mut self, owner: &str, file: &str, name: &str, schema: &Value, required: bool) -> FieldDef {
        let (shape, nullable) = self.shape(schema, 0);
        let optional = nullable || !required;
        let (ty, label) = self.ty_of(shape, owner, file, name, optional, schema);
        let doc = if ref_name(schema).is_some() { None } else { description(schema) };
        FieldDef { name: name.into(), ty, label, doc, in_oneof: false }
    }

    fn ty_of(&mut self, shape: Shape, owner: &str, file: &str, field: &str, optional: bool, schema: &Value) -> (Ty, Label) {
        let opt = if optional { Label::Optional } else { Label::Plain };
        match shape {
            Shape::Array(inner) => match self.elem_ty(*inner, owner, file, field, schema) {
                Some(ty) => (ty, Label::Repeated),
                None => (Ty::Value, Label::Repeated),
            },
            Shape::Map(inner) => match self.elem_ty(*inner, owner, file, field, schema) {
                Some(ty) => (ty, Label::Map),
                None => (Ty::Value, Label::Map),
            },
            other => match self.elem_ty(other, owner, file, field, schema) {
                Some(Ty::Scalar(s)) => (Ty::Scalar(s), opt),
                Some(Ty::Enum(e)) => (Ty::Enum(e), opt),
                Some(ty) => (ty, Label::Plain),
                None => (Ty::Value, Label::Plain),
            },
        }
    }

    /// The type of a single value (a field, a list item, a map value); `None` for a list or map,
    /// which proto cannot nest.
    fn elem_ty(&mut self, shape: Shape, owner: &str, file: &str, field: &str, schema: &Value) -> Option<Ty> {
        Some(match shape {
            Shape::Scalar(s) => Ty::Scalar(s),
            Shape::Named(n) => {
                self.ensure_component(&n);
                match self.defs.get(&n).map(|d| &d.body) {
                    Some(Body::Enum(_)) => Ty::Enum(n),
                    _ => Ty::Message(n),
                }
            }
            Shape::Array(_) | Shape::Map(_) => return None,
            Shape::Object(view) => {
                let name = self.inline_name(owner, field);
                if !self.defs.contains_key(&name) {
                    let s = view.schema.clone();
                    self.build_def(&name, file, view.doc.clone(), Shape::Object(view), &s);
                }
                Ty::Message(name)
            }
            Shape::Enum(values) => {
                let name = self.inline_name(owner, field);
                if !enum_values_ok(&name, &values) {
                    return Some(Ty::Scalar(Scalar::String));
                }
                if !self.defs.contains_key(&name) {
                    self.build_def(&name, file, None, Shape::Enum(values), schema);
                }
                Ty::Enum(name)
            }
            Shape::Union(alts) => {
                if matches!(self.union_kind(&alts), UnionKind::Untyped) {
                    return Some(Ty::Value);
                }
                let name = self.inline_name(owner, field);
                if !self.defs.contains_key(&name) {
                    let union_schema = serde_json::json!({ "oneOf": alts });
                    self.build_def(&name, file, description(schema), Shape::Union(alts), &union_schema);
                }
                Ty::Message(name)
            }
            Shape::Any => Ty::Value,
            Shape::Struct => Ty::Struct,
        })
    }

    fn inline_name(&mut self, owner: &str, field: &str) -> String {
        let key = (owner.to_string(), field.to_string());
        if let Some(n) = self.inline_names.get(&key) {
            return n.clone();
        }
        let base = format!("{owner}{}", pascal(field));
        let taken = |g: &Self, n: &str| g.schemas.contains_key(n) || g.defs.contains_key(n) || g.inline_names.values().any(|v| v == n);
        let mut name = base.clone();
        let mut i = 2;
        while taken(self, &name) {
            name = format!("{base}{i}");
            i += 1;
        }
        self.inline_names.insert(key, name.clone());
        name
    }
}

fn count_refs(v: &Value, counts: &mut HashMap<String, usize>) {
    match v {
        Value::Object(map) => {
            if let Some(name) = ref_name(v) {
                *counts.entry(name.to_string()).or_default() += 1;
            }
            map.values().for_each(|v| count_refs(v, counts));
        }
        Value::Array(items) => items.iter().for_each(|v| count_refs(v, counts)),
        _ => {}
    }
}

fn ref_name(schema: &Value) -> Option<&str> {
    schema.get("$ref")?.as_str()?.strip_prefix("#/components/schemas/")
}

fn is_null_schema(s: &Value) -> bool {
    s.get("type").and_then(Value::as_str) == Some("null")
}

fn description(schema: &Value) -> Option<String> {
    schema
        .get("description")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(str::to_string)
}

pub(crate) fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Enum values become proto value names verbatim (that is what keeps the JSON equal), so each
/// must be an identifier, and distinct once prost turns them into Rust variants.
fn enum_values_ok(name: &str, values: &[String]) -> bool {
    let unspecified = format!("{}_UNSPECIFIED", screaming(name));
    let mut seen = BTreeSet::new();
    seen.insert(fold(&unspecified));
    !values.is_empty() && values.iter().all(|v| is_ident(v) && seen.insert(fold(v)))
}

fn fold(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect()
}

/// `get_integration` → `GetIntegration`.
pub(crate) fn pascal(s: &str) -> String {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut chars = p.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

/// `AgentStatus` → `AGENT_STATUS`.
pub(crate) fn screaming(s: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = s.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        if !c.is_ascii_alphanumeric() {
            if !out.ends_with('_') {
                out.push('_');
            }
            continue;
        }
        let boundary = i > 0
            && c.is_ascii_uppercase()
            && (chars[i - 1].is_ascii_lowercase()
                || chars[i - 1].is_ascii_digit()
                || (chars[i - 1].is_ascii_uppercase() && chars.get(i + 1).is_some_and(|n| n.is_ascii_lowercase())));
        if boundary && !out.ends_with('_') {
            out.push('_');
        }
        out.push(c.to_ascii_uppercase());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(pascal("get_integration"), "GetIntegration");
        assert_eq!(pascal("agent_custom_tools"), "AgentCustomTools");
        assert_eq!(screaming("AgentStatus"), "AGENT_STATUS");
        assert_eq!(screaming("MCPServerKind"), "MCP_SERVER_KIND");
    }

    #[test]
    fn enum_values_must_be_identifiers() {
        assert!(enum_values_ok("Mode", &["fast".into(), "slow_down".into()]));
        assert!(!enum_values_ok("Mode", &["signed-in".into()]));
        assert!(!enum_values_ok("Mode", &["a_b".into(), "ab".into()]));
    }
}
