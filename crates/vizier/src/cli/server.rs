//! The server process: the engine plus the HTTP and command servers, under the restart rule
//! of #51 (any subsystem that stops exits the process with 1, so Docker or systemd starts
//! vizier again whole; a requested exit or OS termination signal is 0).

use std::time::Duration;

use anyhow::Result;

use crate::command::VizierCommandServer;
use vizier_core::{
    config::VizierConfig,
    runtime::{RuntimeExit, RuntimeOptions, Subsystems, VizierRuntime},
    server_role::{ServerRole, ServerRoleSet},
};
use vizier_http::health::HealthHandle;

/// What this process runs: today's single node, or a cluster node with its roles' parts.
#[allow(clippy::large_enum_variant)]
enum Engine {
    Single(VizierRuntime),
    Node(vizier_fleet::Node),
}

impl Engine {
    /// A single node keeps today's path. A subset of the roles, or any bus the config names,
    /// makes this a cluster node: it shares the database and the bus with the others, so it
    /// takes only the operator's encryption key.
    async fn start(config: VizierConfig, roles: ServerRoleSet, bus: Option<vizier_schema::Bus>) -> Result<Self> {
        if roles.is_all() && bus.is_none() {
            let runtime = VizierRuntime::start(RuntimeOptions { config, roles, ..Default::default() }).await?;
            return Ok(Self::Single(runtime));
        }
        let bus = bus.unwrap_or_else(|| vizier_schema::InProcess::new().bus());
        let node_id = node_id(&config);
        let capabilities: Vec<String> = vizier_core::build::rows()
            .into_iter()
            .filter(|feature| feature.enabled)
            .map(|feature| feature.name.to_string())
            .collect();

        // The database is opened once, here, so it can be checked before the engine writes.
        let database = vizier_core::storage::open_store(&config)?;
        if let Some(problem) = vizier_fleet::check_projects(&database)? {
            refuse(&[problem]);
        }
        let schema = vizier_core::storage::sql::facts::applied_schema(&database)?.unwrap_or_default();
        // The binary's own flags (roles, bus, gRPC server) say what this node runs, not what data
        // it understands, so lean per-role builds join one cluster; the engine's must all match.
        let engine_capabilities = capabilities
            .iter()
            .filter(|name| !vizier_core::build::HOST_FEATURES.iter().any(|host| host.name == name.as_str()))
            .cloned();
        let mine = vizier_fleet::ClusterVersion::new(vizier_schema::FLEET_PROTOCOL, schema.clone(), engine_capabilities);
        match vizier_fleet::check_or_create(bus.state.as_ref(), &mine).await {
            Ok(vizier_fleet::Joined::Ready) => {}
            // Opening the database brought it to this build's schema: the cluster record says so.
            Ok(vizier_fleet::Joined::SchemaBehind { cluster }) => {
                tracing::info!(from = %cluster, to = %schema, "the cluster's schema moved forward");
                vizier_fleet::rewrite_schema(bus.state.as_ref(), &schema)
                    .await
                    .map_err(|e| anyhow::anyhow!("cannot record the new schema in the cluster: {e}"))?;
            }
            Err(vizier_fleet::ClusterError::Refused(problems)) => refuse(&problems),
            Err(error) => return Err(anyhow::anyhow!("cannot read the cluster record: {error}")),
        }

        let options = vizier_fleet::NodeOptions {
            database: Some(database),
            schema,
            capabilities,
            ..Default::default()
        };
        tracing::info!(node = %node_id, roles = %roles, "starting a cluster node");
        let node = vizier_fleet::Node::start(bus, config, node_id, roles, options).await?;
        Ok(Self::Node(node))
    }

    fn runtime(&self) -> &VizierRuntime {
        match self {
            Self::Single(runtime) => runtime,
            Self::Node(node) => node.runtime(),
        }
    }

    fn runtime_mut(&mut self) -> &mut VizierRuntime {
        match self {
            Self::Single(runtime) => runtime,
            Self::Node(node) => node.runtime_mut(),
        }
    }

    async fn shutdown(self) -> vizier_core::Result<()> {
        match self {
            Self::Single(runtime) => runtime.shutdown().await,
            Self::Node(node) => node.shutdown().await,
        }
    }
}

/// Stop before anything is written, naming every problem, with the exit code that tells a
/// workload manager not to restart a node whose configuration cannot work.
pub fn refuse(problems: &[vizier_fleet::ConfigProblem]) -> ! {
    for problem in problems {
        tracing::error!(code = problem.code, "{}", problem.message);
    }
    tracing::error!("vizier cannot start with this configuration");
    std::process::exit(2);
}

/// `fleet.node_id`, else the host's name and a random suffix: a restarted node is a new node.
fn node_id(config: &VizierConfig) -> String {
    if let Some(id) = config.fleet.as_ref().and_then(|fleet| fleet.node_id.clone()) {
        return id;
    }
    let host = std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .unwrap_or_else(|_| "node".into());
    let suffix = uuid::Uuid::new_v4().simple().to_string();
    format!("{}-{}", host.to_lowercase(), &suffix[..6])
}

enum Stop {
    Graceful(&'static str),
    Failed { name: &'static str, outcome: String },
}

pub fn run_server(
    config: VizierConfig,
    node_roles: super::roles::NodeRoles,
    shutdown_grace: Duration,
) -> Result<()> {
    let roles = node_roles.engine;
    // A worker's graceful stop lets its agents' running turns end first: the grace covers that.
    let shutdown_grace = match (roles.contains(ServerRole::Worker), &config.fleet) {
        (true, Some(fleet)) if !roles.is_all() || fleet.bus.is_some() => {
            shutdown_grace.max(fleet.drain_deadline() + Duration::from_secs(5))
        }
        _ => shutdown_grace,
    };
    let mut builder = tokio::runtime::Builder::new_multi_thread();
    builder.worker_threads(config.worker_threads);

    let runtime = builder.enable_all().build()?;

    runtime.block_on(async move {
        // A node serving the bus starts it first and runs on it in-process; the others join it.
        let hosted = match node_roles.bus {
            false => None,
            true => match super::bus::host(&config).await {
                Ok(hosted) => Some(hosted),
                Err(super::bus::HostError::Config(problem)) => refuse(&[problem]),
                Err(super::bus::HostError::Failed(error)) => return Err(error),
            },
        };
        if roles.is_empty() {
            let Some(hosted) = hosted else {
                anyhow::bail!("a node with no role has nothing to run");
            };
            return serve_bus_only(hosted).await;
        }
        let bus = match &hosted {
            Some(hosted) => Some(hosted.bus.clone()),
            None => match super::bus::from_config(&config, roles).await {
                Ok(bus) => bus,
                Err(error) => refuse(&[super::bus::connect_problem(&error)]),
            },
        };
        let mut engine = Engine::start(config.clone(), roles, bus).await?;

        // A backend that lacks something a selected role needs is refused here, by name, rather
        // than failing on first use.
        for role in ServerRole::ALL {
            if roles.contains(role) {
                engine.runtime().transport().bus().require(&vizier_fleet::needs(role)).map_err(|e| {
                    anyhow::anyhow!("the bus cannot serve the {} role: {e}", role.as_str())
                })?;
            }
        }

        // The binary's own subsystems, next to the engine's.
        let mut servers = Subsystems::default();
        let health = HealthHandle::new();
        let mut http_shutdown = None;
        if roles.contains(ServerRole::GatewayHttp) {
            if let Some(http_config) = config.channels.http.clone() {
                let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel();
                http_shutdown = Some(shutdown_tx);
                let serve = vizier_http::serve_with_shutdown(
                    engine.runtime(),
                    http_config,
                    health.clone(),
                    async move {
                        let _ = shutdown_rx.await;
                    },
                );
                servers.spawn("http channel", serve);
            }
        } else {
            // A process without the gateway answers nobody over HTTP; the WebUI and the API
            // are served by whichever node runs it (#169).
            tracing::info!("the gateway-http role is not in this process: nothing is served");
        }

        let grpc_shutdown: Option<tokio::sync::oneshot::Sender<()>> = match roles.contains(ServerRole::GatewayGrpc) {
            false => None,
            #[cfg(feature = "gateway-grpc")]
            true => {
                let grpc_config = config.fleet.as_ref().map(|fleet| fleet.grpc.clone()).unwrap_or_default();
                let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
                let serve = vizier_grpc::serve_with_shutdown(engine.runtime(), grpc_config, async move {
                    let _ = shutdown_rx.await;
                });
                servers.spawn("grpc gateway", serve);
                Some(shutdown_tx)
            }
            #[cfg(not(feature = "gateway-grpc"))]
            true => {
                refuse(&[vizier_fleet::ConfigProblem::new(
                    vizier_fleet::codes::ROLE_NOT_BUILT,
                    "the gateway-grpc role needs a build with the `gateway-grpc` feature (its server)".to_string(),
                )]);
            }
        };

        // A cluster node can say what the cluster looks like, over the command socket and on
        // `/health/cluster`.
        let cluster = match &engine {
            Engine::Single(_) => None,
            Engine::Node(node) => {
                let watch = vizier_fleet::ClusterWatch::start(node.bus().state.clone(), node.runtime().deps().storage.clone())
                    .await
                    .map_err(|e| anyhow::anyhow!("cannot watch the cluster: {e}"))?
                    .with_bus(bus_kind(&config, node_roles.bus), node.bus().clone());
                let watch = std::sync::Arc::new(watch);
                let source = watch.clone();
                health.set_cluster(std::sync::Arc::new(move || {
                    let source = source.clone();
                    Box::pin(async move { serde_json::to_value(source.view().await).unwrap_or_default() })
                }));
                Some(watch)
            }
        };
        let commands = VizierCommandServer::new(engine.runtime().deps().clone(), node_roles.to_string(), cluster)?;
        servers.spawn("command server", async move { commands.run().await });

        tracing::info!(roles = %node_roles, "vizier is running!");

        // Every subsystem runs for the life of the process, so one that stops, for whatever
        // reason, leaves vizier half-working. Exit instead, and let the workload manager start
        // it again whole (#51).
        let stop = tokio::select! {
            exit = engine.runtime_mut().wait() => match exit {
                RuntimeExit::Requested => Stop::Graceful("shutdown command"),
                RuntimeExit::SubsystemStopped { name, outcome } => Stop::Failed { name, outcome },
            },
            (name, outcome) = servers.next_stopped() => Stop::Failed { name, outcome },
            signal = shutdown_signal() => match signal {
                Ok(signal) => Stop::Graceful(signal),
                Err(error) => Stop::Failed {
                    name: "signal handler",
                    outcome: error.to_string(),
                },
            },
        };

        match stop {
            Stop::Failed { name, outcome } => {
                tracing::error!("{name} stopped ({outcome}); exiting so vizier can be restarted");
                std::process::exit(1);
            }
            Stop::Graceful(reason) => {
                health.begin_shutdown();
                tracing::info!(
                    reason,
                    grace_seconds = shutdown_grace.as_secs(),
                    "graceful shutdown started"
                );
                let http_started = http_shutdown.is_some();
                if let Some(shutdown) = http_shutdown {
                    let _ = shutdown.send(());
                }
                if let Some(shutdown) = grpc_shutdown {
                    let _ = shutdown.send(());
                }

                let shutdown = async move {
                    // The HTTP subsystem returns only after accepted requests and WebSockets
                    // close. A deadline still bounds clients that refuse to disconnect.
                    if http_started {
                        let _ = servers.next_stopped().await;
                    }
                    servers.abort_all();
                    let stopped = engine.shutdown().await;
                    // Last, so the engine could still say goodbye on the bus it serves.
                    if let Some(hosted) = hosted {
                        hosted.stop();
                    }
                    stopped
                };

                match tokio::time::timeout(shutdown_grace, shutdown).await {
                    Ok(result) => result?,
                    Err(_) => tracing::warn!(
                        grace_seconds = shutdown_grace.as_secs(),
                        "graceful shutdown deadline reached; remaining work was stopped"
                    ),
                }
                tracing::info!("vizier stopped");
                Ok(())
            }
        }
    })
}

/// How `agent ps` names the bus this node is on.
fn bus_kind(config: &VizierConfig, serves_bus: bool) -> String {
    if serves_bus {
        return "vizier (local)".into();
    }
    config
        .fleet
        .as_ref()
        .and_then(|fleet| fleet.bus.as_ref())
        .map_or_else(|| "in-process".into(), |bus| bus.kind.trim().to_string())
}

/// A node that only serves the bus: no storage, engine or gateway, just the listener until the
/// process is told to stop.
async fn serve_bus_only(hosted: super::bus::HostedBus) -> Result<()> {
    tracing::info!(roles = "bus", "vizier is running!");
    let reason = shutdown_signal().await?;
    tracing::info!(reason, "stopping the vizier bus");
    hosted.stop();
    tracing::info!("vizier stopped");
    Ok(())
}

async fn shutdown_signal() -> std::io::Result<&'static str> {
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        tokio::select! {
            result = tokio::signal::ctrl_c() => {
                result?;
                Ok("SIGINT")
            }
            _ = terminate.recv() => Ok("SIGTERM"),
        }
    }

    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c().await?;
        Ok("interrupt signal")
    }
}
