use std::collections::HashSet;

use serde_json::json;

use super::*;

fn known() -> HashSet<String> {
    ["current_time", "memory_search", "get_secret"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

fn function(name: &str, script: &str) -> AppFunction {
    AppFunction {
        name: name.into(),
        description: "does a thing".into(),
        input_schema: json!({"type": "object", "properties": {}}),
        output_schema: None,
        script: script.into(),
        calls: vec!["ignored".into()],
    }
}

fn patch(value: serde_json::Value) -> ManifestPatch {
    serde_json::from_value(value).unwrap()
}

fn named() -> Manifest {
    Manifest {
        name: "Habits".into(),
        icon: Some("square-check".into()),
        ..Manifest::draft()
    }
}

fn codes(manifest: &mut Manifest, applied: &[Migration]) -> Vec<String> {
    let known = known();
    validate(
        manifest,
        &Checks {
            known: Some(&known),
            applied,
        },
    )
    .into_iter()
    .map(|p| p.code)
    .collect()
}

fn ok(manifest: &mut Manifest) {
    assert_eq!(codes(manifest, &[]), Vec::<String>::new());
}

#[test]
fn an_app_needs_a_name_and_may_have_no_icon() {
    let mut unnamed = Manifest::draft();
    assert_eq!(codes(&mut unnamed, &[]), vec!["name_required"]);
    unnamed.name = "Habits".into();
    ok(&mut unnamed);
    ok(&mut named());
}

#[test]
fn a_patch_keeps_applied_migrations_and_appends_new_ones() {
    let applied = vec![
        Migration { seq: 1, sql: "CREATE TABLE a (x)".into() },
        Migration { seq: 2, sql: "CREATE TABLE b (x)".into() },
    ];
    // The running version is older than the database (a rollback).
    let mut base = named();
    base.migrations = applied[..1].to_vec();
    let next = base.patched(
        &patch(json!({"migrations": {"append": ["CREATE TABLE c (x)"]}})),
        &applied,
    );
    assert_eq!(next.migrations.len(), 3);
    assert_eq!(next.migrations[2], Migration { seq: 3, sql: "CREATE TABLE c (x)".into() });

    let mut changed = next.clone();
    changed.migrations[0].sql = "CREATE TABLE z (x)".into();
    assert!(codes(&mut changed, &applied).contains(&"migrations_not_append_only".to_string()));
    let mut gap = next;
    gap.migrations[2].seq = 7;
    assert!(codes(&mut gap, &applied).contains(&"migration_number".to_string()));
}

#[test]
fn a_patch_upserts_and_removes_by_name() {
    let base = named().patched(
        &patch(json!({
            "functions": {"upsert": [
                {"name": "a", "description": "A", "script": "result = 1"},
                {"name": "b", "description": "B", "script": "result = 2"}
            ]},
            "page_callable": {"add": ["a", "b"]},
        })),
        &[],
    );
    assert_eq!(base.page_callable, vec!["a", "b"]);
    let next = base.patched(
        &patch(json!({
            "functions": {"upsert": [{"name": "b", "description": "B2", "script": "result = 3"}], "remove": ["a"]},
            "requires": {"set": {"secrets": ["CAL_TOKEN"]}},
        })),
        &[],
    );
    assert_eq!(next.functions.len(), 1);
    assert_eq!(next.functions[0].description, "B2");
    assert_eq!(next.page_callable, vec!["b"]);
    assert_eq!(next.requires.secrets, vec!["CAL_TOKEN"]);
}

#[test]
fn functions_are_checked_and_their_calls_read_from_the_script() {
    let mut manifest = named();
    manifest.functions = vec![
        function("stamp", "now = current_time()\nresult = app_query(sql='select 1', mode='read')"),
        function("both", "result = stamp()"),
    ];
    ok(&mut manifest);
    assert_eq!(manifest.functions[0].calls, vec!["app_query", "current_time"]);
    assert_eq!(manifest.functions[1].calls, vec!["stamp"]);
}

#[test]
fn a_function_cannot_call_an_unknown_tool_or_edit_the_app() {
    let mut manifest = named();
    manifest.functions = vec![function("f", "result = no_such_tool()")];
    assert_eq!(codes(&mut manifest, &[]), vec!["unknown_tool"]);
    for change in ["app_save()", "app_write(path='a.js', content='')", "app_discard()"] {
        manifest.functions = vec![function("f", &format!("result = {change}"))];
        let found = codes(&mut manifest, &[]);
        assert!(found.contains(&"app_change_in_function".to_string()), "{change}: {found:?}");
    }
    manifest.functions = vec![function("f", "result = (")];
    assert_eq!(codes(&mut manifest, &[]), vec!["script_syntax"]);
}

#[test]
fn names_do_not_clash() {
    for bad in ["app_query", "memory_search", "print", "Bad-Name", "execute_python"] {
        let mut manifest = named();
        manifest.functions = vec![function(bad, "result = 1")];
        assert_eq!(codes(&mut manifest, &[]), vec!["name_invalid"], "{bad}");
    }
    let mut manifest = named();
    manifest.functions = vec![function("a", "result = 1"), function("a", "result = 2")];
    assert!(codes(&mut manifest, &[]).contains(&"duplicate_name".to_string()));

    let mut manifest = named();
    manifest.functions = vec![function("a", "result = 1")];
    manifest.tools = vec![serde_json::from_value(json!({"name": "a", "description": "x"})).unwrap()];
    assert!(codes(&mut manifest, &[]).contains(&"duplicate_name".to_string()));
}

#[test]
fn functions_may_not_call_each_other_in_a_circle() {
    let mut manifest = named();
    manifest.functions = vec![
        function("a", "result = b()"),
        function("b", "result = c()"),
        function("c", "result = a()"),
    ];
    assert_eq!(codes(&mut manifest, &[]), vec!["cycle"]);
    manifest.functions = vec![function("a", "result = a()")];
    assert_eq!(codes(&mut manifest, &[]), vec!["cycle"]);
}

#[test]
fn page_callable_and_schedules_name_real_functions() {
    let mut manifest = named();
    manifest.page_callable = vec!["gone".into()];
    assert_eq!(codes(&mut manifest, &[]), vec!["unknown_function"]);

    let mut manifest = named();
    manifest.functions = vec![function("tick", "result = 1")];
    let schedule = |value: serde_json::Value| serde_json::from_value::<Schedule>(value).unwrap();
    manifest.schedules = vec![
        schedule(json!({"name": "ok", "cron": "0 8 * * *", "run": "tick"})),
        schedule(json!({"name": "review", "cron": "0 18 * * 0", "ask": "Summarise the week."})),
    ];
    ok(&mut manifest);
    manifest.schedules = vec![
        schedule(json!({"name": "a", "cron": "nope", "run": "tick"})),
        schedule(json!({"name": "b", "cron": "0 8 * * *"})),
        schedule(json!({"name": "c", "cron": "0 8 * * *", "run": "gone"})),
        schedule(json!({"name": "d", "cron": "0 8 * * *", "ask": " "})),
    ];
    assert_eq!(
        codes(&mut manifest, &[]),
        vec!["cron_invalid", "schedule_action", "unknown_function", "ask_invalid"]
    );
}

#[test]
fn page_tools_follow_the_client_tool_rules() {
    let mut manifest = named();
    manifest.tools = vec![
        serde_json::from_value(json!({
            "name": "highlight_row", "description": "Highlight a row.",
            "input_schema": {"type": "object", "properties": {"id": {"type": "integer"}}}
        }))
        .unwrap(),
    ];
    ok(&mut manifest);
    manifest.tools[0].input_schema = json!({"type": "string"});
    assert_eq!(codes(&mut manifest, &[]), vec!["schema_not_object"]);
}

#[test]
fn limits_are_enforced() {
    let mut manifest = named();
    manifest.name = "x".repeat(MAX_NAME_CHARS + 1);
    assert_eq!(codes(&mut manifest, &[]), vec!["name_too_long"]);

    let mut manifest = named();
    manifest.functions = (0..MAX_FUNCTIONS + 1)
        .map(|i| function(&format!("f{i}"), "result = 1"))
        .collect();
    assert_eq!(codes(&mut manifest, &[]), vec!["too_many_functions"]);

    let mut manifest = named();
    manifest.functions = vec![function("big", &format!("x = '{}'", "a".repeat(MAX_SCRIPT_BYTES)))];
    assert!(codes(&mut manifest, &[]).contains(&"script_too_large".to_string()));
}

#[test]
fn a_manifest_from_before_files_has_none() {
    let old = r#"{"manifest_version":1,"name":"Habits","entry":"page","migrations":[],"functions":[]}"#;
    let manifest: Manifest = serde_json::from_str(old).unwrap();
    assert!(manifest.assets.is_empty());
    assert!(!serde_json::to_string(&manifest).unwrap().contains("assets"));
}

#[test]
fn file_paths_are_checked() {
    let file = || crate::apps::assets::AssetRef {
        sha256: "0".repeat(64),
        media_type: "text/javascript".into(),
        size: 1,
    };
    let mut manifest = named();
    manifest.assets.insert("src/main.js".into(), file());
    assert!(codes(&mut manifest, &[]).is_empty());
    for (path, code) in [("../x.js", "file_path_invalid"), ("about.html", "file_html"), ("index.html", "file_path_invalid")] {
        let mut manifest = named();
        manifest.assets.insert(path.into(), file());
        assert!(codes(&mut manifest, &[]).contains(&code.to_string()), "{path}");
    }
}

#[test]
fn files_do_not_count_toward_the_manifest_size() {
    let mut manifest = named();
    for i in 0..5000 {
        manifest.assets.insert(
            format!("assets/file-{i:05}.js"),
            crate::apps::assets::AssetRef { sha256: "0".repeat(64), media_type: "text/javascript".into(), size: 1 },
        );
    }
    assert!(!codes(&mut manifest, &[]).contains(&"manifest_too_large".to_string()));
}
