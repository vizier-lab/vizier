//! The `gateway-grpc` role's bus contract: the same traffic as the HTTP gateway, over another
//! transport. It reaches agents only through the seam and takes no lease.
//!
//! `gateway.*.client` stands for `gateway.{self}.client`: client tool calls for sockets this node
//! holds. The permission template narrows it to the node's own id.

use super::RoleContract;

pub const CONTRACT: RoleContract = RoleContract {
    role: "gateway-grpc",
    subscribes: &["session.>", "inbox.events", "gateway.*.client"],
    publishes: &[
        "agent.*.req",
        "agent.*.cmd",
        "agents.cmd",
        "integration.changed",
        "skill.changed",
        "files.cmd",
        "dream.cmd",
    ],
    leases: &[],
};
