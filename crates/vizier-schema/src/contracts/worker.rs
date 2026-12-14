//! The `worker` role's bus contract.
//!
//! The worker holds agents and answers for them: it takes the turns of `agent.{id}.req` and the
//! lifecycle commands of `agent.{id}.cmd`, dream requests, and file requests. A worker
//! subscribes to `agent.{id}.cmd` only for the agents it holds, so a command is answered by
//! exactly one handler (the bus delivers at most once, so a command consumed by a non-owner is
//! lost). Integration and skill changes tell it to refresh what its agents use.
//!
//! It publishes each session's frames, inbox notices, and client tool calls to the gateway node
//! holding the client's socket.
//!
//! The lease names are the shape `lease.agent.{id}`: the holder of an agent's lease is its
//! owner. The fleet-wide creates of `agents.cmd` belong to the control leader in a cluster; in a
//! single node the one local host answers them, outside any role contract.

use super::RoleContract;

pub const CONTRACT: RoleContract = RoleContract {
    role: "worker",
    subscribes: &[
        "agent.*.req",
        "agent.*.cmd",
        "dream.cmd",
        "integration.changed",
        "skill.changed",
        "files.cmd",
    ],
    publishes: &["session.*.events", "inbox.events", "gateway.*.client"],
    leases: &["lease.agent.*"],
};
