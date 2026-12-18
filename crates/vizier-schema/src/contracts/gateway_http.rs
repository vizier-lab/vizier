//! The `gateway-http` role's bus contract.
//!
//! The gateway reaches an agent only through the seam, and the seam addresses the agent and
//! never a host: a turn travels on `agent.{id}.req` and a lifecycle command on
//! `agent.{id}.cmd`, so the command reaches exactly the agent it names. Creating an agent has
//! no owner yet, so it travels on the fleet-wide `agents.cmd`.
//!
//! It follows sessions and the inbox for its clients, announces integration and skill changes,
//! asks a worker for files, and asks the scheduler to dream or clean up. `gateway.*.client`
//! stands for `gateway.{self}.client`: client tool calls for sockets this node holds; the
//! permission template narrows it to the node's id.
//!
//! The gateway takes no lease: it owns no agent and starts no work.

use super::RoleContract;

pub const CONTRACT: RoleContract = RoleContract {
    role: "gateway-http",
    subscribes: &["session.>", "inbox.events", "gateway.*.client"],
    publishes: &[
        "agent.*.req",
        "agent.*.cmd",
        "agents.cmd",
        "integration.changed",
        "skill.changed",
        "files.cmd",
        "dream.cmd",
        "cleanup.cmd",
    ],
    leases: &[],
};
