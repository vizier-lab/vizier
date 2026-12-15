//! Startup validation for a node that runs only some roles.
//!
//! A cluster node shares its database, blobs and bus with every other node, so a config that
//! would quietly work on one machine (SQLite, local files, a generated encryption key) is wrong
//! here. Every problem is collected and reported at once, before anything is written, so an
//! operator fixes the config in one pass. A message names the setting at fault and never a
//! value: the environment is seen only through [`EnvView`]'s presence flags, so no credential
//! can reach a message.

use std::fmt;
use std::net::{IpAddr, SocketAddr};

use vizier_core::config::VizierConfig;
use vizier_core::config::fleet::{FleetConfig, GrpcAuth};
use vizier_core::config::storage::{ObjectsConfig, StorageConfig};
use vizier_core::server_role::{ServerRole, ServerRoleSet};
use vizier_core::storage::sql::SqlStore;

/// The bus kind that lives inside one process; it cannot connect two nodes.
pub const IN_PROCESS_BUS: &str = "in-process";

/// The bus kind vizier serves itself, from a node running the `bus` role.
pub const VIZIER_BUS: &str = "vizier";

/// The refusal codes of a cluster node's startup, stable for scripts and supervisors.
pub mod codes {
    pub const STORAGE_NOT_SHARED: &str = "storage_not_shared";
    pub const BLOBS_NOT_SHARED: &str = "blobs_not_shared";
    pub const BUS_MISSING: &str = "bus_missing";
    pub const BUS_KIND_UNKNOWN: &str = "bus_kind_unknown";
    pub const BUS_IN_PROCESS: &str = "bus_in_process";
    pub const BUS_UNREACHABLE: &str = "bus_unreachable";
    pub const BUS_TOO_OLD: &str = "bus_too_old";
    pub const ENCRYPTION_KEY_MISSING: &str = "encryption_key_missing";
    pub const PROJECTS_UNSUPPORTED: &str = "projects_unsupported";
    pub const APPS_UNSUPPORTED: &str = "apps_unsupported";
    pub const GRPC_ACT_AS_MISSING: &str = "grpc_act_as_missing";
    pub const GRPC_OPEN_BIND: &str = "grpc_open_bind";
    /// A role is selected whose server this binary was built without.
    pub const ROLE_NOT_BUILT: &str = "role_not_built";
    pub const PROTOCOL_MISMATCH: &str = "protocol_mismatch";
    pub const SCHEMA_MISMATCH: &str = "schema_mismatch";
    pub const CAPABILITIES_MISMATCH: &str = "capabilities_mismatch";
    pub const BUS_ROLE_WITH_ALL: &str = "bus_role_with_all";
    pub const BUS_TOKEN_MISSING: &str = "bus_token_missing";
    pub const BUS_TOKEN_AMBIGUOUS: &str = "bus_token_ambiguous";
    pub const BUS_SERVER_OPEN_BIND: &str = "bus_server_open_bind";
    pub const BUS_SERVER_TLS_INCOMPLETE: &str = "bus_server_tls_incomplete";
    pub const BUS_KIND_WITH_LOCAL_BUS: &str = "bus_kind_with_local_bus";
    pub const BUS_URL_LIST: &str = "bus_url_list";
    pub const BUS_REFUSED: &str = "bus_refused";
}

/// One reason a node refuses to start. `message` names a setting, never its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigProblem {
    pub code: &'static str,
    pub message: String,
}

impl ConfigProblem {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }

    /// The bus did not answer in time. `error_class` is a kind of failure (`timeout`,
    /// `connection refused`, `tls`), never the error text, which may carry the URL.
    pub fn bus_unreachable(error_class: &str) -> Self {
        Self::new(
            codes::BUS_UNREACHABLE,
            format!("fleet.bus.url: could not reach the bus within 10s ({error_class})"),
        )
    }

    /// The bus server is older than the version the cluster needs.
    pub fn bus_too_old(have: &str) -> Self {
        Self::new(
            codes::BUS_TOO_OLD,
            format!("fleet.bus: NATS server {have} is older than the required 2.11"),
        )
    }

    fn projects_unsupported(agents: u64) -> Self {
        Self::new(
            codes::PROJECTS_UNSUPPORTED,
            format!("projects: projects are not supported in a cluster ({agents} agents use one)"),
        )
    }
}

impl fmt::Display for ConfigProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ConfigProblem {}

/// What the binary saw in the environment, as presence only: the values never leave it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EnvView {
    /// `VIZIER_ENCRYPTION_KEY` is set and not blank.
    pub encryption_key: bool,
    /// `VIZIER_ENCRYPTION_KEY_FILE` is set and not blank.
    pub encryption_key_file: bool,
    /// `VIZIER_BUS_TOKEN` is set and not blank.
    pub bus_token: bool,
    /// `VIZIER_BUS_TOKEN_FILE` is set and not blank.
    pub bus_token_file: bool,
}

/// Everything [`validate`] needs beyond the config and the roles, all decided by the binary.
#[derive(Debug, Clone, Copy, Default)]
pub struct ValidateInput<'a> {
    pub env: EnvView,
    /// The bus kinds this build registers, for the unknown-kind message.
    pub known_bus_kinds: &'a [&'a str],
    /// Whether this node was asked to host agent apps (a desktop-only feature).
    pub apps_requested: bool,
    /// Whether this node runs the `bus` role, serving the vizier bus to the others.
    pub serves_bus: bool,
    /// Whether `--role` named `all` alongside the bus, which cannot work.
    pub all_with_bus: bool,
}

/// Check a config for running `roles` as part of a cluster.
///
/// `all` is one process doing everything and is always accepted, as it was before clusters.
/// For any other set, every problem found is returned together. Whether the bus answers and
/// whether the database holds projects are checked elsewhere (the bus connect step and
/// [`check_projects`]), since both need a connection.
pub fn validate(
    config: &VizierConfig,
    roles: ServerRoleSet,
    input: &ValidateInput<'_>,
) -> Result<(), Vec<ConfigProblem>> {
    if input.all_with_bus {
        return Err(vec![ConfigProblem::new(
            codes::BUS_ROLE_WITH_ALL,
            "--role: bus cannot be combined with all, which runs on its in-process bus; use master,worker for one node that also serves the bus",
        )]);
    }
    if roles.is_all() && !input.serves_bus {
        return Ok(());
    }
    let mut problems = Vec::new();
    let fleet = config.fleet.clone().unwrap_or_default();
    bus_problems(&fleet, input, &mut problems);
    // A node that only serves the bus keeps no data and decrypts nothing.
    if roles.is_empty() {
        return if problems.is_empty() { Ok(()) } else { Err(problems) };
    }

    if !matches!(config.storage, StorageConfig::Postgres(_)) {
        problems.push(ConfigProblem::new(
            codes::STORAGE_NOT_SHARED,
            format!("storage: the {roles} role needs PostgreSQL; this config uses SQLite"),
        ));
    }
    if !matches!(config.objects, ObjectsConfig::S3(_)) {
        problems.push(ConfigProblem::new(
            codes::BLOBS_NOT_SHARED,
            format!("blobs: the {roles} role needs S3-compatible storage; this config uses local files"),
        ));
    }

    match &fleet.bus {
        // A node serving the bus uses it in-process; `bus_problems` checked what it may name.
        _ if input.serves_bus => {}
        Some(bus) if bus.kind.trim() == IN_PROCESS_BUS => problems.push(ConfigProblem::new(
            codes::BUS_IN_PROCESS,
            "fleet.bus.kind: in-process only works with --role all",
        )),
        Some(bus) if !input.known_bus_kinds.contains(&bus.kind.trim()) => {
            problems.push(ConfigProblem::new(
                codes::BUS_KIND_UNKNOWN,
                format!(
                    "fleet.bus.kind: \"{}\" is not in this build (have: {})",
                    bus.kind.trim(),
                    input.known_bus_kinds.join(", ")
                ),
            ))
        }
        Some(bus) if !bus.urls().is_empty() => {}
        _ => problems.push(ConfigProblem::new(
            codes::BUS_MISSING,
            "fleet.bus: a cluster role needs a bus; set fleet.bus.kind and fleet.bus.url",
        )),
    }

    if !input.env.encryption_key && !input.env.encryption_key_file {
        problems.push(ConfigProblem::new(
            codes::ENCRYPTION_KEY_MISSING,
            "encryption: set VIZIER_ENCRYPTION_KEY or VIZIER_ENCRYPTION_KEY_FILE; a cluster never uses a generated key",
        ));
    }

    if input.apps_requested {
        problems.push(ConfigProblem::new(codes::APPS_UNSUPPORTED, "apps: agent apps are desktop-only"));
    }

    if roles.contains(ServerRole::GatewayGrpc) && fleet.grpc.auth == GrpcAuth::None {
        let act_as = fleet.grpc.act_as.as_deref().map(str::trim).unwrap_or_default();
        if act_as.is_empty() {
            problems.push(ConfigProblem::new(
                codes::GRPC_ACT_AS_MISSING,
                "fleet.grpc.act_as: required when fleet.grpc.auth is none",
            ));
        }
        if !fleet.grpc.allow_unauthenticated_network && !is_loopback(&fleet.grpc.listen) {
            problems.push(ConfigProblem::new(
                codes::GRPC_OPEN_BIND,
                "fleet.grpc.listen: refusing a non-loopback address without authentication (set allow_unauthenticated_network to override)",
            ));
        }
    }

    if problems.is_empty() { Ok(()) } else { Err(problems) }
}

/// What the vizier bus needs: its secret, wherever it is used, and on the node serving it a
/// listen address that is not open to the network in the clear.
fn bus_problems(fleet: &FleetConfig, input: &ValidateInput<'_>, problems: &mut Vec<ConfigProblem>) {
    let names_vizier = fleet.bus.as_ref().is_some_and(|bus| bus.kind.trim() == VIZIER_BUS);
    if !input.serves_bus && !names_vizier {
        return;
    }
    match (input.env.bus_token, input.env.bus_token_file) {
        (false, false) => problems.push(ConfigProblem::new(
            codes::BUS_TOKEN_MISSING,
            "bus: set VIZIER_BUS_TOKEN or VIZIER_BUS_TOKEN_FILE; the vizier bus never runs without a secret",
        )),
        (true, true) => problems.push(ConfigProblem::new(
            codes::BUS_TOKEN_AMBIGUOUS,
            "bus: set only one of VIZIER_BUS_TOKEN and VIZIER_BUS_TOKEN_FILE",
        )),
        _ => {}
    }
    if input.serves_bus {
        if let Some(bus) = &fleet.bus
            && bus.kind.trim() != VIZIER_BUS
        {
            problems.push(ConfigProblem::new(
                codes::BUS_KIND_WITH_LOCAL_BUS,
                "fleet.bus.kind: this node runs the bus, so its bus kind can only be vizier (or leave fleet.bus out)",
            ));
        }
        let server = fleet.bus_server.clone().unwrap_or_default();
        let tls = server.tls.as_ref().map(|tls| (tls.cert_file.is_some(), tls.key_file.is_some()));
        match tls {
            Some((true, false)) | Some((false, true)) | Some((false, false)) => problems.push(ConfigProblem::new(
                codes::BUS_SERVER_TLS_INCOMPLETE,
                "fleet.bus_server.tls: set both cert_file and key_file",
            )),
            Some((true, true)) => {}
            None => {
                if !server.allow_insecure_network && !is_loopback(&server.listen) {
                    problems.push(ConfigProblem::new(
                        codes::BUS_SERVER_OPEN_BIND,
                        "fleet.bus_server.listen: refusing a non-loopback address without TLS (set fleet.bus_server.tls, or allow_insecure_network on a private network)",
                    ));
                }
            }
        }
    } else if fleet.bus.as_ref().is_some_and(|bus| bus.urls().len() > 1) {
        problems.push(ConfigProblem::new(
            codes::BUS_URL_LIST,
            "fleet.bus.url: the vizier bus has one address; a list is for nats",
        ));
    }
}

/// Refuse a database where agents still have projects: a project is a folder on one machine,
/// which no other node of the cluster can reach.
pub fn check_projects(store: &SqlStore) -> anyhow::Result<Option<ConfigProblem>> {
    let agents = vizier_core::storage::sql::facts::agents_with_projects(store)?;
    Ok((agents > 0).then(|| ConfigProblem::projects_unsupported(agents)))
}

/// Whether `listen` only accepts connections from this machine. Anything that does not parse
/// as such counts as reachable, so a typo errs on the side of refusing.
fn is_loopback(listen: &str) -> bool {
    let listen = listen.trim();
    if let Ok(addr) = listen.parse::<SocketAddr>() {
        return addr.ip().is_loopback();
    }
    let host = listen.rsplit_once(':').map_or(listen, |(host, _)| host);
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost") || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_addresses_are_recognised() {
        for yes in ["127.0.0.1:50051", "[::1]:50051", "localhost:50051", "LOCALHOST:1"] {
            assert!(is_loopback(yes), "{yes}");
        }
        for no in ["0.0.0.0:50051", "[::]:50051", "10.0.0.5:50051", "grpc.internal:50051", "nonsense"] {
            assert!(!is_loopback(no), "{no}");
        }
    }
}
