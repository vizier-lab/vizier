//! One cluster node: a single engine running whichever roles it was given, with what each role
//! adds around the engine. A node can be a control node and a worker at once; it then has one
//! engine, one heartbeat naming both roles, the leader lease and the placement follower.

use std::sync::Arc;

use tokio::sync::watch;
use tokio::task::JoinHandle;
use vizier_core::agents::AgentHostHandle;
use vizier_core::config::VizierConfig;
use vizier_core::error::VizierError;
use vizier_core::runtime::{RuntimeOptions, VizierRuntime};
use vizier_core::server_role::{ServerRole, ServerRoleSet};
use vizier_schema::Bus;

use crate::control::{ClaimedLeader, ControlPieces};
use crate::gates::ReaderGate;
use crate::nodes::{Heartbeat, NodeRecord};
use crate::options::NodeOptions;
use crate::worker;

/// How long a reader lease lasts when the config names none.
const DEFAULT_READER_TTL: std::time::Duration = std::time::Duration::from_secs(30);

pub struct Node {
    node_id: String,
    bus: Bus,
    runtime: VizierRuntime,
    leader_gate: Option<Arc<ClaimedLeader>>,
    reader_gate: Option<Arc<ReaderGate>>,
    host: Option<AgentHostHandle>,
    /// Sent on shutdown; dropping the node drops it too, which ends the background tasks the
    /// same way.
    stop: watch::Sender<bool>,
    leader: Option<JoinHandle<()>>,
    /// The follower owns the heartbeat while it runs (it reports the load) and hands it back.
    follower: Option<JoinHandle<Arc<Heartbeat>>>,
    heartbeat: Option<Arc<Heartbeat>>,
}

impl Node {
    /// Start a node with `roles` on `bus` under `node_id`.
    pub async fn start(
        bus: Bus,
        config: VizierConfig,
        node_id: impl Into<String>,
        roles: ServerRoleSet,
        options: NodeOptions,
    ) -> vizier_core::Result<Self> {
        let node_id = node_id.into();
        let control = match roles.contains(ServerRole::Control) {
            true => Some(ControlPieces::prepare(&bus, &config, &options).await?),
            false => None,
        };
        let is_worker = roles.contains(ServerRole::Worker);
        let reader_gate = roles.contains(ServerRole::Channels).then(|| {
            let ttl = config
                .fleet
                .as_ref()
                .map_or(DEFAULT_READER_TTL, |fleet| *fleet.leases.reader_ttl);
            Arc::new(ReaderGate::new(bus.leases.clone(), ttl))
        });
        let agent_ttl = worker::agent_ttl(&config);
        let drain_deadline = options.drain_deadline.unwrap_or_else(|| worker::drain_deadline(&config));
        let runtime = VizierRuntime::start(RuntimeOptions {
            config,
            roles,
            gate: control.as_ref().map(ControlPieces::gate),
            control_claim: control.as_ref().map(ControlPieces::claim),
            reader_gate: reader_gate.clone().map(|gate| gate as Arc<dyn vizier_core::runtime::Gate>),
            bus: Some(bus.clone()),
            node_id: Some(node_id.clone()),
            // A worker holds nothing at start: every agent arrives through placement and its lease.
            placement: is_worker.then(worker::unplaced),
            database: options.database.clone(),
            key_policy: options.key_policy,
            addons: options.kinds.clone(),
            ..Default::default()
        })
        .await?;

        let names = ServerRole::ALL
            .into_iter()
            .filter(|role| roles.contains(*role))
            .map(|role| role.as_str().to_string())
            .collect::<Vec<_>>();
        let role_list = names.join(",");
        let record = NodeRecord::new(
            node_id.clone(),
            names,
            options.schema.clone(),
            options.capabilities.clone(),
            env!("CARGO_PKG_VERSION"),
        );
        let heartbeat = Arc::new(Heartbeat::start_with(
            bus.state.clone(),
            record,
            options.heartbeat_every,
            options.node_ttl,
        ));
        let (stop, stop_rx) = watch::channel(false);

        // Every task the node spawns below runs under this span, so its logs and spans carry
        // the node and its roles.
        let span = tracing::info_span!("vizier.node", vizier.node = %node_id, vizier.role = %role_list);
        let _entered = span.enter();
        let leader_gate = control.as_ref().map(|pieces| pieces.gate.clone());
        let leader = control.map(|pieces| pieces.spawn(runtime.deps().clone(), node_id.clone(), stop_rx.clone()));
        let (host, follower, heartbeat) = if is_worker {
            let host = runtime
                .agent_host()
                .ok_or_else(|| VizierError("the worker runtime has no agent host".into()))?;
            let follower = worker::follow(
                node_id.clone(),
                host.clone(),
                bus.clone(),
                runtime.deps().storage.clone(),
                agent_ttl,
                drain_deadline,
                heartbeat,
                stop_rx,
                options.heartbeat_every,
            );
            (Some(host), Some(follower), None)
        } else {
            (None, None, Some(heartbeat))
        };
        Ok(Self { node_id, bus, runtime, leader_gate, reader_gate, host, stop, leader, follower, heartbeat })
    }

    pub fn bus(&self) -> &Bus {
        &self.bus
    }

    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    /// The engine this node runs.
    pub fn runtime(&self) -> &VizierRuntime {
        &self.runtime
    }

    pub fn runtime_mut(&mut self) -> &mut VizierRuntime {
        &mut self.runtime
    }

    /// Whether this node leads the control role now: it holds the lease and has claimed control
    /// under it. Always `false` on a node without the role.
    pub fn is_leader(&self) -> bool {
        use vizier_core::runtime::Gate;
        self.leader_gate.as_ref().is_some_and(|gate| gate.may_run())
    }

    /// The agents this node holds now, sorted; empty on a node without the worker role.
    pub async fn held(&self) -> Vec<String> {
        match &self.host {
            Some(host) => host.held().await.unwrap_or_default(),
            None => vec![],
        }
    }

    /// The integrations whose reader lease this node holds now, sorted; empty on a node without
    /// the channels role.
    pub fn reading(&self) -> Vec<String> {
        self.reader_gate.as_ref().map(|gate| gate.held()).unwrap_or_default()
    }

    /// Stop gracefully: let the leader lease go so a standby takes over at once, release every
    /// agent and its lease, delete the heartbeat so control sees this node leave, and stop the
    /// engine.
    pub async fn shutdown(mut self) -> vizier_core::Result<()> {
        let _ = self.stop.send(true);
        if let Some(leader) = self.leader.take() {
            let _ = leader.await;
        }
        // The engine keeps the gate, and so the keeper, for as long as it lives: the lease is
        // let go of here, explicitly, rather than when the last copy drops.
        if let Some(gate) = &self.leader_gate {
            gate.keeper.halt().await;
        }
        if let Some(gate) = &self.reader_gate {
            // The readers stop first, so no bot is read by two nodes once its lease is free.
            self.runtime.stop_channel_readers().await;
            gate.release_all().await;
        }
        if let Some(follower) = self.follower.take()
            && let Ok(heartbeat) = follower.await
        {
            self.heartbeat = Some(heartbeat);
        }
        if let Some(heartbeat) = self.heartbeat.take()
            && let Ok(heartbeat) = Arc::try_unwrap(heartbeat)
        {
            heartbeat.stop().await;
        }
        self.runtime.shutdown().await
    }
}
