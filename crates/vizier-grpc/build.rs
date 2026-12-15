//! Compiles the checked-in `vizier.v1` proto (`crates/vizier-schema/proto/`) with `protox`, so
//! no `protoc` is needed on any target: prost messages, tonic services, pbjson serde impls, the
//! encoded descriptor set (for reflection and the JSON fix-ups) and a registry of every message
//! by name (for the round-trip test and the conformance harness).

use std::{error::Error, fmt::Write as _, path::PathBuf};

use heck::ToUpperCamelCase;
use prost::Message as _;

fn main() -> Result<(), Box<dyn Error>> {
    // Set by vizier-schema's build script (`links`): a sibling path in the workspace, the
    // unpacked vizier-schema crate when built from crates.io.
    let root = PathBuf::from(std::env::var("DEP_VIZIER_SCHEMA_PROTO")?);
    let dir = root.join("vizier/v1");
    println!("cargo:rerun-if-changed={}", dir.display());

    // No proto yet (a fresh checkout before the first `UPDATE_PROTO=1` run): build an empty API
    // so the generator test can run and write it.
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".proto"))
        .map(|n| format!("vizier/v1/{n}"))
        .collect();
    files.sort();
    for f in &files {
        println!("cargo:rerun-if-changed={}", root.join(f).display());
    }

    let out = PathBuf::from(std::env::var("OUT_DIR")?);
    if files.is_empty() {
        std::fs::write(out.join("vizier_descriptor.bin"), [])?;
        std::fs::write(out.join("vizier.v1.rs"), "")?;
        std::fs::write(out.join("vizier.v1.serde.rs"), "")?;
        std::fs::write(
            out.join("registry.rs"),
            "pub fn json_round_trip(_: &str, _: serde_json::Value) -> Option<Result<serde_json::Value, String>> { None }\npub const MESSAGES: &[&str] = &[];\n",
        )?;
        return Ok(());
    }
    let fds = protox::compile(&files, [&root])?;
    let bytes = fds.encode_to_vec();
    std::fs::write(out.join("vizier_descriptor.bin"), &bytes)?;

    let mut config = tonic_prost_build::Config::new();
    config.enable_type_names();
    tonic_prost_build::configure()
        // pbjson serde impls exist for these well-known types, not for prost-types'.
        .compile_well_known_types(true)
        .extern_path(".google.protobuf", "::pbjson_types")
        .build_client(true)
        .build_server(true)
        // Services are filled in one handler at a time; an rpc without one answers UNIMPLEMENTED.
        .generate_default_stubs(true)
        .compile_fds_with_config(fds.clone(), config)?;

    pbjson_build::Builder::new()
        .register_descriptors(&bytes)?
        .preserve_proto_field_names()
        .emit_fields()
        .build(&[".vizier.v1"])?;

    let mut registry = String::from(
        "/// Every generated message by full name: REST JSON in, the same JSON back out through the\n\
         /// message (`None` for a name that is not a message).\n\
         pub fn json_round_trip(full_name: &str, json: serde_json::Value) -> Option<Result<serde_json::Value, String>> {\n    \
         Some(match full_name {\n",
    );
    let mut names = Vec::new();
    for file in fds.file.iter().filter(|f| f.package() == "vizier.v1") {
        for m in &file.message_type {
            names.push(m.name().to_string());
        }
    }
    names.sort();
    for name in &names {
        let _ = writeln!(
            registry,
            "        \"vizier.v1.{name}\" => crate::convert::json_round_trip::<crate::proto::{}>(json),",
            name.to_upper_camel_case()
        );
    }
    registry.push_str("        _ => return None,\n    })\n}\n\n/// The full name of every generated message.\npub const MESSAGES: &[&str] = &[\n");
    for name in &names {
        let _ = writeln!(registry, "    \"vizier.v1.{name}\",");
    }
    registry.push_str("];\n");
    std::fs::write(out.join("registry.rs"), registry)?;
    Ok(())
}
