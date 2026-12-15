//! What this build was compiled with, as capability names a client can read.
//!
//! A capability name is the Cargo flag with its first `-` turned into `/` (`channel-discord` →
//! `channel/discord`). The engine's own flags are known here through `cfg!`; the host binary's
//! flags (`role-*`, `gateway-grpc`, `bus-nats`, `bus-vizier`) are listed in [`HOST_FEATURES`] and the binary
//! says which of them it was built with through [`register_host`], since this crate cannot see
//! another crate's `cfg`.

use std::sync::OnceLock;

use serde::Serialize;

/// One optional Cargo flag and whether this build has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Feature {
    pub flag: &'static str,
    pub name: &'static str,
    pub enabled: bool,
    /// Whether the shipped default build has it.
    pub default: bool,
}

const fn row(flag: &'static str, name: &'static str, enabled: bool) -> Feature {
    // The binary always builds the engine with `full`, so the shipped build has every engine flag.
    Feature { flag, name, enabled, default: true }
}

/// The engine's optional flags.
pub const FEATURES: &[Feature] = &[
    row("channel-discord", "channel/discord", cfg!(feature = "channel-discord")),
    row("channel-telegram", "channel/telegram", cfg!(feature = "channel-telegram")),
    row("channel-whatsapp", "channel/whatsapp", cfg!(feature = "channel-whatsapp")),
    row("provider-media", "provider/media", cfg!(feature = "provider-media")),
    row("addon-docker", "addon/docker", cfg!(feature = "addon-docker")),
    row("addon-documents", "addon/documents", cfg!(feature = "addon-documents")),
    row("addon-searxng", "addon/searxng", cfg!(feature = "addon-searxng")),
    row("addon-metavizier", "addon/metavizier", cfg!(feature = "addon-metavizier")),
    row("telemetry", "telemetry", cfg!(feature = "telemetry")),
];

/// The host binary's flags, with whether its default build has them. `enabled` is unused here:
/// the binary reports what it has through [`register_host`].
pub const HOST_FEATURES: &[Feature] = &[
    Feature { flag: "role-gateway-http", name: "role/gateway-http", enabled: false, default: true },
    Feature { flag: "role-gateway-grpc", name: "role/gateway-grpc", enabled: false, default: true },
    Feature { flag: "role-worker", name: "role/worker", enabled: false, default: true },
    Feature { flag: "role-channels", name: "role/channels", enabled: false, default: true },
    Feature { flag: "role-control", name: "role/control", enabled: false, default: true },
    Feature { flag: "role-bus", name: "role/bus", enabled: false, default: true },
    Feature { flag: "gateway-grpc", name: "gateway/grpc", enabled: false, default: true },
    Feature { flag: "bus-nats", name: "bus/nats", enabled: false, default: true },
    Feature { flag: "bus-vizier", name: "bus/vizier", enabled: false, default: true },
];

/// Flags that are not capabilities: umbrellas over other flags, build plumbing, and `subapp`
/// (reported as `apps`).
pub const NOT_CAPABILITIES: &[&str] = &["default", "full", "utoipa", "subapp", "role-all"];

static HOST: OnceLock<Vec<&'static str>> = OnceLock::new();

/// Called once by the host binary with the flags of [`HOST_FEATURES`] it was built with. A flag
/// not in that table is ignored. Later calls are ignored too: a build does not change.
pub fn register_host(enabled: Vec<&'static str>) {
    for flag in &enabled {
        if !HOST_FEATURES.iter().any(|f| f.flag == *flag) {
            warn!(flag, "unknown host build flag, not reported");
        }
    }
    let _ = HOST.set(enabled);
}

fn host_rows() -> Option<Vec<Feature>> {
    let enabled = HOST.get()?;
    Some(
        HOST_FEATURES
            .iter()
            .map(|f| Feature { enabled: enabled.contains(&f.flag), ..*f })
            .collect(),
    )
}

/// Every row this build reports: the engine's, and the host's once it registered.
pub fn rows() -> Vec<Feature> {
    let mut rows = FEATURES.to_vec();
    rows.extend(host_rows().unwrap_or_default());
    rows
}

/// Whether this build has the capability `name` (`addon/docker`).
pub fn has(name: &str) -> bool {
    rows().iter().any(|f| f.name == name && f.enabled)
}

/// The engine row for a Cargo flag, or `None` for a flag the engine does not know.
pub fn engine_flag(flag: &str) -> Option<&'static Feature> {
    FEATURES.iter().find(|f| f.flag == flag)
}

/// Whether the engine was built with `flag`. An unknown flag counts as present, so a typo in a
/// requirement never locks a feature away.
pub fn has_flag(flag: &str) -> bool {
    engine_flag(flag).is_none_or(|f| f.enabled)
}

/// Which kind of build this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Flavour {
    /// Every optional flag.
    Full,
    /// Exactly what the shipped default build has.
    Default,
    /// Anything else.
    Custom,
}

pub fn flavour() -> Flavour {
    flavour_of(&rows())
}

fn flavour_of(rows: &[Feature]) -> Flavour {
    if rows.iter().all(|f| f.enabled) {
        Flavour::Full
    } else if rows.iter().all(|f| f.enabled == f.default) {
        Flavour::Default
    } else {
        Flavour::Custom
    }
}

/// What a client may read about this build. Named apart from the bus's `Capabilities`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct BuildCapabilities {
    /// Sorted capability names this build has.
    pub features: Vec<String>,
    /// The engine's version.
    pub version: String,
    pub flavour: Flavour,
}

impl BuildCapabilities {
    pub fn current() -> Self {
        let rows = rows();
        let mut features: Vec<String> = rows.iter().filter(|f| f.enabled).map(|f| f.name.to_string()).collect();
        features.sort();
        Self { features, version: env!("CARGO_PKG_VERSION").to_string(), flavour: flavour_of(&rows) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The flag names of a manifest's `[features]` table.
    fn manifest_features(path: &std::path::Path) -> Option<Vec<String>> {
        let text = std::fs::read_to_string(path).ok()?;
        let mut inside = false;
        let mut flags = vec![];
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                inside = line == "[features]";
                continue;
            }
            if !inside || line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((flag, _)) = line.split_once('=') {
                flags.push(flag.trim().to_string());
            }
        }
        Some(flags)
    }

    fn unlisted(flags: &[String], table: &[Feature]) -> Vec<String> {
        flags
            .iter()
            .filter(|flag| !NOT_CAPABILITIES.contains(&flag.as_str()))
            .filter(|flag| !table.iter().any(|f| f.flag == flag.as_str()))
            .cloned()
            .collect()
    }

    #[test]
    fn every_engine_flag_has_a_row() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let flags = manifest_features(&dir.join("Cargo.toml")).expect("vizier-core's manifest");
        assert!(flags.contains(&"channel-discord".to_string()), "the manifest was read");
        assert_eq!(unlisted(&flags, FEATURES), Vec::<String>::new(), "add a row to build::FEATURES or to NOT_CAPABILITIES");
    }

    #[test]
    fn every_binary_flag_has_a_row() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        // Absent from a packaged crate, where the workspace is not around it.
        let Some(flags) = manifest_features(&dir.join("../vizier/Cargo.toml")) else {
            return;
        };
        assert!(flags.contains(&"role-worker".to_string()), "the manifest was read");
        assert_eq!(unlisted(&flags, HOST_FEATURES), Vec::<String>::new(), "add a row to build::HOST_FEATURES or to NOT_CAPABILITIES");
    }

    #[test]
    fn names_are_the_flag_with_its_first_dash_a_slash() {
        for f in FEATURES.iter().chain(HOST_FEATURES) {
            assert_eq!(f.name, f.flag.replacen('-', "/", 1), "{}", f.flag);
        }
    }

    #[test]
    fn rows_follow_the_cfg() {
        assert_eq!(engine_flag("channel-discord").map(|f| f.enabled), Some(cfg!(feature = "channel-discord")));
        assert_eq!(has("addon/docker"), cfg!(feature = "addon-docker"));
        assert!(has_flag("not-a-flag"));
    }

    #[test]
    fn flavours() {
        let on = |enabled: bool, default: bool| Feature { flag: "a-b", name: "a/b", enabled, default };
        assert_eq!(flavour_of(&[on(true, true), on(true, false)]), Flavour::Full);
        assert_eq!(flavour_of(&[on(true, true), on(false, false)]), Flavour::Default);
        assert_eq!(flavour_of(&[on(false, true)]), Flavour::Custom);
    }

    #[test]
    fn current_is_sorted_and_versioned() {
        let current = BuildCapabilities::current();
        let mut sorted = current.features.clone();
        sorted.sort();
        assert_eq!(current.features, sorted);
        assert_eq!(current.version, env!("CARGO_PKG_VERSION"));
    }
}
