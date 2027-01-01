//! Apps on the person's machine: each app's page, data, files and versions live here, and an
//! agent reaches them only through client tools.

pub mod assets;
pub mod bundle;
pub mod commands;
pub mod database;
pub mod frame;
pub mod host;
pub mod limits;
pub mod manifest;
pub mod routes;
pub mod staged;
pub mod staging;
pub mod store;
pub mod testrun;
pub mod tools;

/// What every app id starts with.
pub const APP_ID_PREFIX: &str = "ap_";

fn epoch_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64)
}
