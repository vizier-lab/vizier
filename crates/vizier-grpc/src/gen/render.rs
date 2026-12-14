//! Writes the generated definitions out as `.proto` text, numbering fields from the lock.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::{Body, FieldDef, FieldNumbers, Label, MessageDef, PACKAGE, ServiceDef, TYPES_FILE, Ty, screaming};

const HEADER: &str = "\
// Generated from the REST API's OpenAPI document by crates/vizier-grpc/src/gen. Do not edit:
// regenerate with `UPDATE_PROTO=1 cargo test -p vizier-grpc --test proto_in_sync`.
";

pub(super) fn files(
    defs: &BTreeMap<String, MessageDef>,
    services: &BTreeMap<String, ServiceDef>,
    numbers: &mut FieldNumbers,
) -> BTreeMap<String, String> {
    let mut by_file: BTreeMap<String, (Vec<&ServiceDef>, Vec<&MessageDef>)> = BTreeMap::new();
    for s in services.values() {
        by_file.entry(s.file.clone()).or_default().0.push(s);
    }
    for d in defs.values() {
        by_file.entry(d.file.clone()).or_default().1.push(d);
    }
    let mut out = BTreeMap::new();
    for (file, (services, messages)) in by_file {
        let mut body = String::new();
        let mut uses_struct = false;
        let mut uses_types = false;
        let mut note = |ty: &Ty| match ty {
            Ty::Value | Ty::Struct => uses_struct = true,
            Ty::Message(n) | Ty::Enum(n) => {
                if file != TYPES_FILE && defs.get(n).is_some_and(|d| d.file == TYPES_FILE) {
                    uses_types = true;
                }
            }
            Ty::Scalar(_) => {}
        };
        for s in &services {
            for r in &s.rpcs {
                note(&Ty::Message(r.request.clone()));
                note(&Ty::Message(r.response.clone()));
            }
            service(&mut body, s);
        }
        for m in &messages {
            if let Body::Fields(fields) = &m.body {
                fields.iter().for_each(|f| note(&f.ty));
            }
            message(&mut body, m, defs, numbers);
        }

        let mut text = String::from(HEADER);
        text.push_str("syntax = \"proto3\";\n\n");
        let _ = writeln!(text, "package {PACKAGE};\n");
        let mut imports = BTreeSet::new();
        if uses_struct {
            imports.insert("google/protobuf/struct.proto".to_string());
        }
        if uses_types {
            imports.insert(format!("vizier/v1/{TYPES_FILE}"));
        }
        for i in &imports {
            let _ = writeln!(text, "import \"{i}\";");
        }
        if !imports.is_empty() {
            text.push('\n');
        }
        text.push_str(body.trim_end());
        text.push('\n');
        out.insert(file, text);
    }
    out
}

fn comment(out: &mut String, indent: &str, doc: Option<&str>) {
    if let Some(doc) = doc {
        for line in doc.lines() {
            let line = line.trim_end();
            if line.is_empty() {
                let _ = writeln!(out, "{indent}//");
            } else {
                let _ = writeln!(out, "{indent}// {line}");
            }
        }
    }
}

fn service(out: &mut String, s: &ServiceDef) {
    comment(out, "", s.doc.as_deref());
    let _ = writeln!(out, "service {} {{", s.name);
    for r in &s.rpcs {
        comment(out, "  ", r.doc.as_deref());
        let _ = writeln!(
            out,
            "  rpc {}({}{}) returns ({}{});",
            r.name,
            if r.client_stream { "stream " } else { "" },
            r.request,
            if r.server_stream { "stream " } else { "" },
            r.response,
        );
    }
    out.push_str("}\n\n");
}

fn type_name(ty: &Ty) -> String {
    match ty {
        Ty::Scalar(s) => s.proto().to_string(),
        Ty::Message(n) => n.clone(),
        Ty::Enum(n) => format!("{n}.Enum"),
        Ty::Value => "google.protobuf.Value".into(),
        Ty::Struct => "google.protobuf.Struct".into(),
    }
}

fn field_line(f: &FieldDef, number: u32) -> String {
    let ty = type_name(&f.ty);
    match f.label {
        Label::Plain => format!("{ty} {} = {number};", f.name),
        Label::Optional => format!("optional {ty} {} = {number};", f.name),
        Label::Repeated => format!("repeated {ty} {} = {number};", f.name),
        Label::Map => format!("map<string, {ty}> {} = {number};", f.name),
    }
}

fn message(out: &mut String, m: &MessageDef, _defs: &BTreeMap<String, MessageDef>, numbers: &mut FieldNumbers) {
    comment(out, "", m.doc.as_deref());
    let _ = writeln!(out, "message {} {{", m.name);
    match &m.body {
        Body::Enum(values) => {
            let scope = format!("{}.Enum", m.name);
            let (nums, reserved) = numbers.assign(&scope, values);
            out.push_str("  enum Enum {\n");
            let _ = writeln!(out, "    {}_UNSPECIFIED = 0;", screaming(&m.name));
            let mut lines: Vec<(u32, &String)> = nums.into_iter().zip(values).collect();
            lines.sort();
            for (n, v) in lines {
                let _ = writeln!(out, "    {v} = {n};");
            }
            reserved_lines(out, "    ", &reserved);
            out.push_str("  }\n");
        }
        Body::Fields(fields) => {
            let names: Vec<String> = fields.iter().map(|f| f.name.clone()).collect();
            let (nums, reserved) = numbers.assign(&m.name, &names);
            let mut plain: Vec<(u32, &FieldDef)> = Vec::new();
            let mut oneof: Vec<(u32, &FieldDef)> = Vec::new();
            for (n, f) in nums.into_iter().zip(fields) {
                if f.in_oneof { oneof.push((n, f)) } else { plain.push((n, f)) }
            }
            plain.sort_by_key(|(n, _)| *n);
            oneof.sort_by_key(|(n, _)| *n);
            for (n, f) in plain {
                comment(out, "  ", f.doc.as_deref());
                let _ = writeln!(out, "  {}", field_line(f, n));
            }
            if let Some(name) = &m.oneof
                && !oneof.is_empty()
            {
                let _ = writeln!(out, "  oneof {name} {{");
                for (n, f) in oneof {
                    comment(out, "    ", f.doc.as_deref());
                    let _ = writeln!(out, "    {}", field_line(f, n));
                }
                out.push_str("  }\n");
            }
            reserved_lines(out, "  ", &reserved);
        }
    }
    out.push_str("}\n\n");
}

fn reserved_lines(out: &mut String, indent: &str, reserved: &[(String, u32)]) {
    if reserved.is_empty() {
        return;
    }
    let numbers: Vec<String> = reserved.iter().map(|(_, n)| n.to_string()).collect();
    let names: Vec<String> = reserved.iter().map(|(name, _)| format!("\"{name}\"")).collect();
    let _ = writeln!(out, "{indent}reserved {};", numbers.join(", "));
    let _ = writeln!(out, "{indent}reserved {};", names.join(", "));
}
