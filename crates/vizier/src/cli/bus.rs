//! Choosing and connecting the bus a node talks on, from `fleet.bus`.
//!
//! Bus credentials are read here, from the environment, and nowhere else: never from the config
//! file or the command line, and never by the engine.

use std::future::Future;
use std::pin::Pin;

use anyhow::{Result, anyhow};
use vizier_core::config::VizierConfig;
use vizier_core::config::fleet::FleetBusConfig;
use vizier_core::server_role::ServerRoleSet;
use vizier_schema::{Bus, InProcess};

type Connecting = Pin<Box<dyn Future<Output = Result<Bus>> + Send>>;

/// What connecting a bus of one kind is given.
pub struct BusTarget {
    pub config: FleetBusConfig,
    /// The name the bus servers show for this connection.
    pub client_name: String,
}

type ConnectFn = fn(BusTarget) -> Connecting;

/// The bus kinds this build can connect, by the name `fleet.bus.kind` uses.
pub struct BusKinds {
    kinds: Vec<(&'static str, ConnectFn)>,
}

impl BusKinds {
    /// `in-process` always; `nats` when built with `bus-nats`; `vizier` with `bus-vizier`.
    pub fn builtin() -> Self {
        // Without the bus features nothing is pushed.
        #[allow(unused_mut)]
        let mut kinds: Vec<(&'static str, ConnectFn)> = vec![("in-process", in_process)];
        #[cfg(feature = "bus-nats")]
        kinds.push(("nats", nats::connect));
        #[cfg(feature = "bus-vizier")]
        kinds.push(("vizier", vizier::connect));
        Self { kinds }
    }

    pub fn names(&self) -> Vec<&'static str> {
        self.kinds.iter().map(|(name, _)| *name).collect()
    }

    /// Connect `target`, refusing a kind this build lacks by listing the ones it has.
    pub async fn connect(&self, target: BusTarget) -> Result<Bus> {
        let kind = target.config.kind.clone();
        let Some((_, connect)) = self.kinds.iter().find(|(name, _)| *name == kind) else {
            return Err(anyhow!(
                "fleet.bus.kind: \"{kind}\" is not in this build (have: {})",
                self.names().join(", ")
            ));
        };
        connect(target).await
    }
}

fn in_process(_: BusTarget) -> Connecting {
    Box::pin(async { Ok(InProcess::new().bus()) })
}

/// The refusal for a bus that could not be joined at startup: the bus said no, or did not answer.
pub fn connect_problem(error: &anyhow::Error) -> vizier_fleet::ConfigProblem {
    #[cfg(feature = "bus-vizier")]
    if let Some(vizier_bus_vizier::client::ConnectError::Refused(_)) =
        error.downcast_ref::<vizier_bus_vizier::client::ConnectError>()
    {
        return vizier_fleet::ConfigProblem::new(vizier_fleet::codes::BUS_REFUSED, error.to_string());
    }
    vizier_fleet::ConfigProblem::new(vizier_fleet::codes::BUS_UNREACHABLE, format!("fleet.bus: cannot connect: {error:#}"))
}

/// The bus this node serves to the others, and how to stop serving it.
pub struct HostedBus {
    pub bus: Bus,
    stop: Box<dyn FnOnce() + Send>,
}

impl HostedBus {
    pub fn stop(self) {
        (self.stop)()
    }
}

/// Why this node could not start serving the bus.
pub enum HostError {
    /// The configuration cannot work: refused before anything starts.
    Config(vizier_fleet::ConfigProblem),
    /// The address could not be taken, which a restart may fix.
    Failed(anyhow::Error),
}

/// Start serving the vizier bus from `fleet.bus_server`, with the secret from the environment.
#[cfg(feature = "role-bus")]
pub async fn host(config: &VizierConfig) -> std::result::Result<HostedBus, HostError> {
    use std::path::PathBuf;

    use vizier_bus_vizier::server::{BusServer, ListenOptions, ServerError};
    use vizier_bus_vizier::{BusToken, TokenError};
    use vizier_fleet::{ConfigProblem, codes};

    let token = BusToken::from_env(|name| std::env::var(name).ok()).map_err(|error| {
        let code = match error {
            TokenError::Ambiguous => codes::BUS_TOKEN_AMBIGUOUS,
            _ => codes::BUS_TOKEN_MISSING,
        };
        HostError::Config(ConfigProblem::new(code, error.to_string()))
    })?;
    let settings = config.fleet.as_ref().and_then(|fleet| fleet.bus_server.clone()).unwrap_or_default();
    let tls = match settings.tls {
        None => None,
        Some(tls) => match (tls.cert_file, tls.key_file) {
            (Some(cert), Some(key)) => Some((PathBuf::from(cert), PathBuf::from(key))),
            _ => {
                return Err(HostError::Config(ConfigProblem::new(
                    codes::BUS_SERVER_TLS_INCOMPLETE,
                    "fleet.bus_server.tls: set both cert_file and key_file",
                )));
            }
        },
    };
    let server = BusServer::new(token);
    let options = ListenOptions { listen: settings.listen, tls, allow_insecure_network: settings.allow_insecure_network };
    let listening = server.listen(options).await.map_err(|error| match error {
        ServerError::OpenBind => HostError::Config(ConfigProblem::new(codes::BUS_SERVER_OPEN_BIND, error.to_string())),
        ServerError::Tls(_) => HostError::Config(ConfigProblem::new(codes::BUS_SERVER_TLS_INCOMPLETE, error.to_string())),
        ServerError::BadAddress(_) => HostError::Config(ConfigProblem::new(codes::BUS_SERVER_OPEN_BIND, error.to_string())),
        ServerError::Bind(_) => HostError::Failed(anyhow!("{error}")),
    })?;
    tracing::info!(addr = %listening.addr, "serving the vizier bus");
    Ok(HostedBus { bus: server.bus(), stop: Box::new(move || listening.stop()) })
}

/// A build without `role-bus` never gets here: `--role` refuses the bus first.
#[cfg(not(feature = "role-bus"))]
pub async fn host(_: &VizierConfig) -> std::result::Result<HostedBus, HostError> {
    Err(HostError::Config(vizier_fleet::ConfigProblem::new(
        vizier_fleet::codes::ROLE_NOT_BUILT,
        "this build has no bus role: rebuild with --no-default-features --features role-bus",
    )))
}

/// The bus `config.fleet.bus` names, connected; `None` without one, which leaves the engine on
/// its own in-process bus exactly as before Fleet.
pub async fn from_config(config: &VizierConfig, roles: ServerRoleSet) -> Result<Option<Bus>> {
    let Some(fleet) = &config.fleet else { return Ok(None) };
    let Some(bus) = &fleet.bus else { return Ok(None) };
    let node = fleet.node_id.as_deref().unwrap_or("unnamed");
    let target = BusTarget {
        config: bus.clone(),
        client_name: format!("vizier/{} {node} {roles}", env!("CARGO_PKG_VERSION")),
    };
    BusKinds::builtin().connect(target).await.map(Some)
}

#[cfg(feature = "bus-nats")]
mod nats {
    use std::path::PathBuf;

    use anyhow::{Result, anyhow};
    use vizier_bus_nats::{NatsConfig, NatsCredentials, NatsTls};

    use super::{BusTarget, Connecting};

    pub(super) fn connect(target: BusTarget) -> Connecting {
        Box::pin(async move {
            let credentials = credentials(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))?;
            let config = NatsConfig {
                urls: target.config.urls(),
                tls: target.config.tls.as_ref().map(|tls| NatsTls {
                    ca_file: tls.ca_file.as_ref().map(PathBuf::from),
                    require: tls.require,
                }),
                replicas: target.config.replicas as usize,
                client_name: target.client_name,
            };
            vizier_bus_nats::connect(config, credentials).await.map_err(|e| anyhow!("{e}"))
        })
    }

    /// The first credential set in the environment: a creds file, a token, or a user and password.
    pub(super) fn credentials(var: impl Fn(&str) -> Option<String>) -> Result<NatsCredentials> {
        if let Some(path) = var("VIZIER_NATS_CREDS") {
            return Ok(NatsCredentials::CredsFile(PathBuf::from(path)));
        }
        if let Some(token) = var("VIZIER_NATS_TOKEN") {
            return Ok(NatsCredentials::Token(token));
        }
        match (var("VIZIER_NATS_USER"), var("VIZIER_NATS_PASSWORD")) {
            (Some(user), Some(password)) => Ok(NatsCredentials::UserPassword { user, password }),
            (None, None) => Ok(NatsCredentials::None),
            (Some(_), None) => Err(anyhow!("VIZIER_NATS_USER is set without VIZIER_NATS_PASSWORD")),
            (None, Some(_)) => Err(anyhow!("VIZIER_NATS_PASSWORD is set without VIZIER_NATS_USER")),
        }
    }
}

#[cfg(feature = "bus-vizier")]
mod vizier {
    use std::path::PathBuf;

    use anyhow::anyhow;
    use vizier_bus_vizier::BusToken;
    use vizier_bus_vizier::client::{self, ClientOptions, ClientTls};

    use super::{BusTarget, Connecting};

    pub(super) fn connect(target: BusTarget) -> Connecting {
        Box::pin(async move {
            let token = BusToken::from_env(|name| std::env::var(name).ok()).map_err(|e| anyhow!("{e}"))?;
            let options = ClientOptions {
                url: target.config.url.clone().unwrap_or_default().trim().to_string(),
                tls: target
                    .config
                    .tls
                    .as_ref()
                    .map(|tls| ClientTls { ca_file: tls.ca_file.as_ref().map(PathBuf::from) }),
                client_name: target.client_name,
            };
            // Kept as its type, so a refusal can be told apart from a bus that did not answer.
            client::connect(options, token).await.map_err(anyhow::Error::new)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(kind: &str) -> BusTarget {
        BusTarget {
            config: FleetBusConfig { kind: kind.into(), url: None, replicas: 1, tls: None },
            client_name: "test".into(),
        }
    }

    #[tokio::test]
    async fn an_unknown_kind_lists_what_this_build_has() {
        let err = BusKinds::builtin().connect(target("carrier-pigeon")).await.unwrap_err().to_string();
        assert!(err.contains("\"carrier-pigeon\""), "{err}");
        assert!(err.contains("in-process"), "{err}");
        #[cfg(feature = "bus-nats")]
        assert!(err.contains("nats"), "{err}");
    }

    #[cfg(feature = "bus-vizier")]
    #[test]
    fn this_build_knows_the_vizier_kind() {
        assert!(BusKinds::builtin().names().contains(&"vizier"));
    }

    #[tokio::test]
    async fn in_process_connects() {
        let bus = BusKinds::builtin().connect(target("in-process")).await.unwrap();
        assert!(bus.has(vizier_schema::Capability::Leases));
    }

    #[tokio::test]
    async fn no_fleet_bus_means_no_bus() {
        let config = VizierConfig::default();
        assert!(from_config(&config, ServerRoleSet::default()).await.unwrap().is_none());
    }

    #[cfg(feature = "bus-nats")]
    #[test]
    fn nats_credentials_come_in_a_fixed_order() {
        use std::collections::HashMap;

        use vizier_bus_nats::NatsCredentials;

        let env = |pairs: &[(&str, &str)]| {
            let map: HashMap<String, String> =
                pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            move |name: &str| map.get(name).cloned()
        };
        assert!(matches!(nats::credentials(env(&[])).unwrap(), NatsCredentials::None));
        assert!(matches!(
            nats::credentials(env(&[("VIZIER_NATS_TOKEN", "t"), ("VIZIER_NATS_CREDS", "/c")])).unwrap(),
            NatsCredentials::CredsFile(_)
        ));
        assert!(matches!(
            nats::credentials(env(&[("VIZIER_NATS_USER", "u"), ("VIZIER_NATS_PASSWORD", "p")])).unwrap(),
            NatsCredentials::UserPassword { .. }
        ));
        let half = nats::credentials(env(&[("VIZIER_NATS_USER", "u")])).unwrap_err().to_string();
        assert!(half.contains("VIZIER_NATS_PASSWORD"), "{half}");
    }
}
