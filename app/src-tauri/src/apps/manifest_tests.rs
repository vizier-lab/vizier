use serde_json::json;

use super::*;
use crate::apps::assets::AssetRef;

fn named() -> Manifest {
    Manifest {
        name: "Habits".into(),
        ..Manifest::draft()
    }
}

fn codes(manifest: &Manifest, applied: &[Migration]) -> Vec<String> {
    validate(manifest, applied).into_iter().map(|p| p.code).collect()
}

#[test]
fn a_patch_appends_migrations_after_the_applied_ones_and_keys_page_tools_by_name() {
    let applied = vec![Migration { seq: 1, sql: "create table a(x)".into() }];
    let patch: ManifestPatch = serde_json::from_value(json!({
        "tools": {"upsert": [{"name": "show", "description": "Show"}]},
        "migrations": {"append": ["create table b(x)"]},
    }))
    .unwrap();
    let next = named().patched(&patch, &applied);
    assert_eq!(next.migrations.iter().map(|m| m.seq).collect::<Vec<_>>(), vec![1, 2]);
    assert_eq!(next.tools.len(), 1);
    assert!(codes(&next, &applied).is_empty());

    let gone: ManifestPatch = serde_json::from_value(json!({"tools": {"remove": ["show"]}})).unwrap();
    assert!(next.patched(&gone, &next.migrations).tools.is_empty());
}

#[test]
fn an_applied_migration_may_not_change() {
    let applied = vec![Migration { seq: 1, sql: "create table a(x)".into() }];
    let mut manifest = named();
    manifest.migrations = vec![Migration { seq: 1, sql: "create table other(x)".into() }];
    assert_eq!(codes(&manifest, &applied), vec!["migrations_not_append_only"]);
}

#[test]
fn a_name_is_required_and_page_tool_names_are_checked() {
    assert_eq!(codes(&Manifest::draft(), &[]), vec!["name_required"]);
    let tool = |name: &str| serde_json::from_value::<PageTool>(json!({"name": name, "description": "x"})).unwrap();
    let mut manifest = named();
    manifest.tools = vec![tool("Bad Name")];
    assert_eq!(codes(&manifest, &[]), vec!["name_invalid"]);
    manifest.tools = vec![tool("a"), tool("a")];
    assert_eq!(codes(&manifest, &[]), vec!["duplicate_name"]);
}

#[test]
fn files_are_kept_by_clean_paths_only() {
    let file = AssetRef { sha256: "0".repeat(64), media_type: "text/javascript".into(), size: 1 };
    let mut manifest = named();
    manifest.assets.insert("../up.js".into(), file);
    assert_eq!(codes(&manifest, &[]).len(), 1);
}

#[test]
fn a_manifest_from_before_apps_moved_still_reads() {
    let old = r#"{"manifest_version":1,"name":"Habits","entry":"page","migrations":[],"functions":[],"schedules":[],"requires":{}}"#;
    assert_eq!(serde_json::from_str::<Manifest>(old).unwrap().name, "Habits");
}
