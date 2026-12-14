//! Every operation in the OpenAPI document names the resource it belongs to and has an id of
//! its own: typed clients and the gRPC surface are generated from them, one service per tag and
//! one call per operation id.

use std::collections::BTreeMap;

use utoipa::openapi::path::Operation;

fn operations() -> Vec<(String, &'static str, Operation)> {
    let doc = vizier_http::openapi();
    let mut out = Vec::new();
    for (path, item) in doc.paths.paths {
        let methods = [
            ("get", item.get),
            ("put", item.put),
            ("post", item.post),
            ("delete", item.delete),
            ("options", item.options),
            ("head", item.head),
            ("patch", item.patch),
            ("trace", item.trace),
        ];
        for (method, op) in methods {
            if let Some(op) = op {
                out.push((path.clone(), method, op));
            }
        }
    }
    out
}

#[test]
fn every_operation_has_a_tag() {
    let missing: Vec<String> = operations()
        .into_iter()
        .filter(|(_, _, op)| op.tags.as_ref().is_none_or(|t| t.is_empty()))
        .map(|(path, method, _)| format!("{method} {path}"))
        .collect();
    assert!(missing.is_empty(), "operations without a tag: {missing:#?}");
}

#[test]
fn every_operation_has_one_tag() {
    let several: Vec<String> = operations()
        .into_iter()
        .filter(|(_, _, op)| op.tags.as_ref().is_some_and(|t| t.len() > 1))
        .map(|(path, method, _)| format!("{method} {path}"))
        .collect();
    assert!(several.is_empty(), "operations with several tags: {several:#?}");
}

#[test]
fn operation_ids_are_unique() {
    let mut seen: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut missing = Vec::new();
    for (path, method, op) in operations() {
        match op.operation_id {
            Some(id) if !id.is_empty() => seen.entry(id).or_default().push(format!("{method} {path}")),
            _ => missing.push(format!("{method} {path}")),
        }
    }
    assert!(missing.is_empty(), "operations without an id: {missing:#?}");
    let duplicates: BTreeMap<_, _> = seen.into_iter().filter(|(_, at)| at.len() > 1).collect();
    assert!(duplicates.is_empty(), "duplicate operation ids: {duplicates:#?}");
}

#[test]
fn tags_and_operation_ids_are_lower_snake_case() {
    let snake = |s: &str| {
        !s.is_empty()
            && s.starts_with(|c: char| c.is_ascii_lowercase())
            && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    };
    let bad: Vec<String> = operations()
        .into_iter()
        .flat_map(|(_, _, op)| {
            op.tags
                .unwrap_or_default()
                .into_iter()
                .chain(op.operation_id)
                .collect::<Vec<_>>()
        })
        .filter(|s| !snake(s))
        .collect();
    assert!(bad.is_empty(), "not lower_snake_case: {bad:#?}");
}
