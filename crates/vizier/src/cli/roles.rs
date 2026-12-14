//! What `--role` asks a node to run: the engine's roles, and whether it also serves the bus.
//!
//! The bus is a role of the binary, not of the engine: a node serving it holds the cluster's
//! bus in its own memory and hands the engine that bus, so the engine never knows.

use std::fmt;
use std::str::FromStr;

use vizier_core::server_role::{ServerRole, ServerRoleSet};

/// The engine roles `master` stands for: every role but the worker.
pub fn master_roles() -> ServerRoleSet {
    ServerRoleSet::only(ServerRole::GatewayHttp)
        .with(ServerRole::GatewayGrpc)
        .with(ServerRole::Channels)
        .with(ServerRole::Control)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeRoles {
    pub engine: ServerRoleSet,
    /// This node serves the vizier bus to the others.
    pub bus: bool,
}

impl NodeRoles {
    pub fn all() -> Self {
        Self { engine: ServerRoleSet::all(), bus: false }
    }

    /// One process doing everything on its own in-process bus, as before clusters.
    pub fn is_single_node(self) -> bool {
        self.engine.is_all() && !self.bus
    }
}

impl Default for NodeRoles {
    fn default() -> Self {
        Self::all()
    }
}

impl FromStr for NodeRoles {
    type Err = String;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let names = "all, master, bus, or a comma list of gateway-http, gateway-grpc, worker, channels, control, bus";
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(format!("a role set cannot be empty ({names})"));
        }
        let mut engine = ServerRoleSet::none();
        let mut bus = false;
        let mut all = false;
        for part in trimmed.split(',').map(str::trim) {
            if part.is_empty() {
                return Err(format!("{raw:?} has an empty role ({names})"));
            }
            match part.to_ascii_lowercase().as_str() {
                "all" => all = true,
                "bus" => bus = true,
                "master" => {
                    engine = union(engine, master_roles());
                    bus = true;
                }
                other => {
                    let role = other.parse::<ServerRole>().map_err(|_| format!("not a role: {part:?} ({names})"))?;
                    engine.insert(role);
                }
            }
        }
        if all {
            if bus || !engine.is_empty() {
                return Err(
                    "all is a whole single node on its in-process bus and takes no other role; use master,worker for one node that also serves the bus"
                        .into(),
                );
            }
            return Ok(Self::all());
        }
        Ok(Self { engine, bus })
    }
}

fn union(mut a: ServerRoleSet, b: ServerRoleSet) -> ServerRoleSet {
    for role in b.iter() {
        a.insert(role);
    }
    a
}

impl fmt::Display for NodeRoles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_single_node() {
            return f.write_str("all");
        }
        if self.bus && self.engine == master_roles() {
            return f.write_str("master");
        }
        let mut names: Vec<&str> = self.engine.iter().map(ServerRole::as_str).collect();
        if self.bus {
            names.push("bus");
        }
        f.write_str(&names.join(","))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(raw: &str) -> NodeRoles {
        raw.parse().unwrap_or_else(|e| panic!("{raw}: {e}"))
    }

    #[test]
    fn the_shorthands() {
        assert_eq!(parse("all"), NodeRoles::all());
        assert_eq!(parse("master"), NodeRoles { engine: master_roles(), bus: true });
        assert_eq!(parse("bus"), NodeRoles { engine: ServerRoleSet::none(), bus: true });
        assert!(!master_roles().contains(ServerRole::Worker));
        assert_eq!(master_roles().iter().count(), 4);
    }

    #[test]
    fn lists_are_unions() {
        assert_eq!(
            parse("worker,bus"),
            NodeRoles { engine: ServerRoleSet::only(ServerRole::Worker), bus: true }
        );
        let every = parse("master,worker");
        assert!(every.engine.is_all() && every.bus, "every role plus the bus");
        assert!(!every.is_single_node());
        assert_eq!(parse("worker,worker"), parse("worker"));
        assert_eq!(parse("master,bus,control"), parse("master"));
        assert_eq!(parse(" Worker , BUS "), parse("worker,bus"));
    }

    #[test]
    fn all_takes_nothing_else() {
        for raw in ["all,bus", "master,all", "all,worker"] {
            let err = raw.parse::<NodeRoles>().unwrap_err();
            assert!(err.contains("master,worker"), "{raw}: {err}");
        }
        assert_eq!(parse("all,all"), NodeRoles::all());
    }

    #[test]
    fn nonsense_is_refused() {
        for raw in ["", " ", "worker,", "nats", "master;worker"] {
            assert!(raw.parse::<NodeRoles>().is_err(), "{raw:?}");
        }
    }

    #[test]
    fn display() {
        for (raw, shown) in [
            ("all", "all"),
            ("master", "master"),
            ("bus,control,gateway-grpc,channels,gateway-http", "master"),
            ("bus", "bus"),
            ("worker,bus", "worker,bus"),
            ("control,gateway-http", "gateway-http,control"),
            ("master,worker", "gateway-http,gateway-grpc,worker,channels,control,bus"),
        ] {
            assert_eq!(parse(raw).to_string(), shown, "{raw}");
        }
    }
}
