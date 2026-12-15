//! Tells dependents where the `vizier.v1` proto lives (`DEP_VIZIER_SCHEMA_PROTO` in their build
//! scripts), so `vizier-grpc` finds it both in the workspace and as a published crate, where
//! `../vizier-schema` does not exist.

fn main() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("proto");
    println!("cargo:proto={}", dir.display());
    println!("cargo:rerun-if-changed=build.rs");
}
