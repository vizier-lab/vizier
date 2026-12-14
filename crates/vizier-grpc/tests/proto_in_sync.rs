//! The checked-in proto is what the OpenAPI document produces: changing a REST type changes the
//! proto in the same change. `UPDATE_PROTO=1` rewrites the files and the lock instead of failing.

use std::path::PathBuf;

fn proto_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../vizier-schema/proto/vizier/v1")
}

/// Git may check text out with CRLF on Windows; the generator writes LF.
fn read(path: &std::path::Path) -> Option<String> {
    std::fs::read_to_string(path).ok().map(|s| s.replace("\r\n", "\n"))
}

#[test]
fn proto_matches_the_openapi_document() {
    let doc = serde_json::to_value(vizier_http::openapi()).expect("the OpenAPI document serializes");
    let dir = proto_dir();
    let lock_path = dir.join("field-numbers.lock");
    let lock = read(&lock_path).unwrap_or_default();
    let generated = vizier_grpc::generator::generate(&doc, &lock).expect("the proto generates");

    let on_disk: Vec<String> = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".proto"))
                .collect()
        })
        .unwrap_or_default();

    if std::env::var_os("UPDATE_PROTO").is_some() {
        std::fs::create_dir_all(&dir).unwrap();
        for stale in on_disk.iter().filter(|n| !generated.files.contains_key(*n)) {
            std::fs::remove_file(dir.join(stale)).unwrap();
        }
        for (name, text) in &generated.files {
            std::fs::write(dir.join(name), text).unwrap();
        }
        std::fs::write(&lock_path, &generated.lock).unwrap();
        return;
    }

    let mut problems = Vec::new();
    for stale in on_disk.iter().filter(|n| !generated.files.contains_key(*n)) {
        problems.push(format!("{stale} is no longer generated"));
    }
    for (name, text) in &generated.files {
        match read(&dir.join(name)) {
            None => problems.push(format!("{name} is missing")),
            Some(disk) if disk != *text => problems.push(format!("{name} differs")),
            Some(_) => {}
        }
    }
    if lock != generated.lock {
        problems.push("field-numbers.lock differs".into());
    }
    assert!(
        problems.is_empty(),
        "the proto is out of date with the OpenAPI document ({}); regenerate with \
         `UPDATE_PROTO=1 cargo test -p vizier-grpc --test proto_in_sync` and commit the result",
        problems.join("; ")
    );
}
