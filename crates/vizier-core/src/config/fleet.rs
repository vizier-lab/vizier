//! The `fleet` section of the config: what a node of a cluster needs to find the bus, how long
//! its leases last, and how its gRPC gateway listens.
//!
//! Plain data. Nothing here connects, and no credential lives here: bus credentials come from the
//! environment and are read by the binary, never by the engine. With no `fleet` section a node
//! runs as the whole deployment on an in-process bus.

use std::time::Duration;

use duration_string::DurationString;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq, Eq)]
pub struct FleetConfig {
    /// This node's name in the cluster. Unset, the binary makes one up at every start (the
    /// hostname and a random suffix), so a restarted node is a new node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    /// Unset means the in-process bus, which only works when one node runs every role.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus: Option<FleetBusConfig>,
    #[serde(default)]
    pub leases: FleetLeasesConfig,
    /// Read only when the gRPC gateway role runs.
    #[serde(default)]
    pub grpc: FleetGrpcConfig,
    /// How this node serves the bus to the others; read only when it runs the `bus` role.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus_server: Option<FleetBusServerConfig>,
    /// How long a worker lets an agent's running turns finish before handing the agent to the
    /// worker placement moved it to (60s unset; 0s hands it over at once, cutting the turns,
    /// which the next owner resumes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drain_deadline: Option<DurationString>,
}

impl FleetConfig {
    /// The drain deadline, defaulted.
    pub fn drain_deadline(&self) -> Duration {
        self.drain_deadline.map(Duration::from).unwrap_or(DEFAULT_DRAIN_DEADLINE)
    }
}

/// How long a planned move waits for running turns when `fleet.drain_deadline` is unset.
pub const DEFAULT_DRAIN_DEADLINE: Duration = Duration::from_secs(60);

/// The vizier bus as this node serves it to other nodes. The shared secret is not here: it
/// comes from `VIZIER_BUS_TOKEN` or `VIZIER_BUS_TOKEN_FILE`.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct FleetBusServerConfig {
    /// The address other nodes connect to.
    #[serde(default = "default_bus_listen")]
    pub listen: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls: Option<FleetBusServerTlsConfig>,
    /// Listen on an address other machines can reach without TLS. The shared secret and every
    /// message then cross the network in the clear: only for a private network.
    #[serde(default)]
    pub allow_insecure_network: bool,
}

fn default_bus_listen() -> String {
    "0.0.0.0:7420".into()
}

impl Default for FleetBusServerConfig {
    fn default() -> Self {
        Self { listen: default_bus_listen(), tls: None, allow_insecure_network: false }
    }
}

/// The certificate the bus presents. Both files are PEM.
#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq, Eq)]
pub struct FleetBusServerTlsConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cert_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_file: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct FleetBusConfig {
    /// A bus kind this build registers, such as `nats` or `in-process`.
    pub kind: String,
    /// The servers to reach, comma-separated. A URL may not carry a password: credentials come
    /// from the environment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// How many copies the bus keeps of its shared state; 1 is for development only.
    #[serde(default = "default_bus_replicas")]
    pub replicas: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls: Option<FleetBusTlsConfig>,
}

impl FleetBusConfig {
    /// The seed URLs, trimmed, empty entries dropped.
    pub fn urls(&self) -> Vec<String> {
        self.url
            .as_deref()
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .map(String::from)
            .collect()
    }
}

fn default_bus_replicas() -> u32 {
    3
}

#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq, Eq)]
pub struct FleetBusTlsConfig {
    /// The CA that signed the bus servers' certificates, when it is not a public one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ca_file: Option<String>,
    /// Refuse a connection that is not TLS.
    #[serde(default)]
    pub require: bool,
}

/// How long each kind of lease lasts without a renewal. A holder renews every third of it and
/// gives the work up before it runs out, so a shorter TTL means a faster failover and more
/// bus traffic.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct FleetLeasesConfig {
    #[serde(default = "default_lease_ttl")]
    pub leader_ttl: DurationString,
    #[serde(default = "default_lease_ttl")]
    pub agent_ttl: DurationString,
    #[serde(default = "default_lease_ttl")]
    pub reader_ttl: DurationString,
}

fn default_lease_ttl() -> DurationString {
    Duration::from_secs(15).into()
}

impl Default for FleetLeasesConfig {
    fn default() -> Self {
        Self {
            leader_ttl: default_lease_ttl(),
            agent_ttl: default_lease_ttl(),
            reader_ttl: default_lease_ttl(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct FleetGrpcConfig {
    /// The address the gRPC gateway listens on.
    #[serde(default = "default_grpc_listen")]
    pub listen: String,
    #[serde(default)]
    pub auth: GrpcAuth,
    /// The username every call runs as when `auth` is `none`; required then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub act_as: Option<String>,
    /// Allow `auth: none` on an address other machines can reach. Anyone who can connect then
    /// acts as `act_as`.
    #[serde(default)]
    pub allow_unauthenticated_network: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls: Option<FleetGrpcTlsConfig>,
}

fn default_grpc_listen() -> String {
    "0.0.0.0:50051".into()
}

impl Default for FleetGrpcConfig {
    fn default() -> Self {
        Self {
            listen: default_grpc_listen(),
            auth: GrpcAuth::default(),
            act_as: None,
            allow_unauthenticated_network: false,
            tls: None,
        }
    }
}

/// Whether a gRPC call must carry credentials.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GrpcAuth {
    /// Every call carries a bearer token (a JWT or an API key), as the REST API asks.
    #[default]
    Required,
    /// No credentials; every call runs as `act_as`.
    None,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct FleetGrpcTlsConfig {
    pub cert_file: String,
    pub key_file: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_documented_example_parses() {
        let yaml = r#"
node_id: worker-1
bus:
  kind: nats
  url: nats://nats-1:4222, nats://nats-2:4222,nats://nats-3:4222
  replicas: 3
  tls:
    ca_file: /etc/vizier/nats-ca.pem
    require: true
leases:
  leader_ttl: 15s
  agent_ttl: 20s
  reader_ttl: 30s
grpc:
  listen: 0.0.0.0:50051
  auth: required
  act_as: null
  allow_unauthenticated_network: false
  tls:
    cert_file: /etc/vizier/grpc.pem
    key_file: /etc/vizier/grpc-key.pem
"#;
        let fleet: FleetConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(fleet.node_id.as_deref(), Some("worker-1"));
        let bus = fleet.bus.as_ref().unwrap();
        assert_eq!(bus.kind, "nats");
        assert_eq!(
            bus.urls(),
            ["nats://nats-1:4222", "nats://nats-2:4222", "nats://nats-3:4222"]
        );
        assert_eq!(bus.tls, Some(FleetBusTlsConfig { ca_file: Some("/etc/vizier/nats-ca.pem".into()), require: true }));
        assert_eq!(Duration::from(fleet.leases.agent_ttl), Duration::from_secs(20));
        assert_eq!(Duration::from(fleet.leases.reader_ttl), Duration::from_secs(30));
        assert_eq!(fleet.grpc.auth, GrpcAuth::Required);
        assert_eq!(fleet.grpc.tls.unwrap().key_file, "/etc/vizier/grpc-key.pem");
    }

    #[test]
    fn the_bus_server_and_drain_settings_parse() {
        let yaml = r#"
bus_server:
  listen: 0.0.0.0:7421
  tls:
    cert_file: /etc/vizier/bus.pem
    key_file: /etc/vizier/bus-key.pem
drain_deadline: 90s
"#;
        let fleet: FleetConfig = serde_yaml::from_str(yaml).unwrap();
        let server = fleet.bus_server.clone().unwrap();
        assert_eq!(server.listen, "0.0.0.0:7421");
        assert!(!server.allow_insecure_network);
        assert_eq!(server.tls.unwrap().key_file.as_deref(), Some("/etc/vizier/bus-key.pem"));
        assert_eq!(fleet.drain_deadline(), Duration::from_secs(90));

        let defaults: FleetConfig = serde_yaml::from_str("bus_server: {}").unwrap();
        assert_eq!(defaults.bus_server.as_ref().map(|s| s.listen.as_str()), Some("0.0.0.0:7420"));
        assert_eq!(defaults.drain_deadline(), DEFAULT_DRAIN_DEADLINE);
        let off: FleetConfig = serde_yaml::from_str("drain_deadline: 0s").unwrap();
        assert_eq!(off.drain_deadline(), Duration::ZERO);
    }

    #[test]
    fn an_empty_section_takes_the_defaults() {
        let fleet: FleetConfig = serde_yaml::from_str("{}").unwrap();
        assert_eq!(fleet, FleetConfig::default());
        assert_eq!(fleet.bus, None);
        for ttl in [&fleet.leases.leader_ttl, &fleet.leases.agent_ttl, &fleet.leases.reader_ttl] {
            assert_eq!(Duration::from(*ttl), Duration::from_secs(15));
        }
        assert_eq!(fleet.grpc.listen, "0.0.0.0:50051");
        assert_eq!(fleet.grpc.auth, GrpcAuth::Required);
        assert!(!fleet.grpc.allow_unauthenticated_network);

        let bus: FleetBusConfig = serde_yaml::from_str("kind: in-process").unwrap();
        assert_eq!(bus.replicas, 3);
        assert!(bus.urls().is_empty());
    }

    #[test]
    fn auth_none_is_spelled_as_in_the_docs() {
        let grpc: FleetGrpcConfig = serde_yaml::from_str("auth: none\nact_as: robot").unwrap();
        assert_eq!(grpc.auth, GrpcAuth::None);
        assert_eq!(grpc.act_as.as_deref(), Some("robot"));
    }

    #[test]
    fn a_config_without_a_fleet_section_has_none() {
        let plain = serde_yaml::to_string(&crate::config::VizierConfig::default()).unwrap();
        assert!(!plain.contains("fleet"), "an unset section is not written: {plain}");
        let config: crate::config::VizierConfig = serde_yaml::from_str(&plain).unwrap();
        assert_eq!(config.fleet, None);

        let with = format!("{plain}fleet:\n  bus:\n    kind: nats\n    url: nats://n:4222\n");
        let config: crate::config::VizierConfig = serde_yaml::from_str(&with).unwrap();
        assert_eq!(config.fleet.unwrap().bus.unwrap().kind, "nats");
    }
}
