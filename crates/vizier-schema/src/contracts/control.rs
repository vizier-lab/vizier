//! The `control` role's bus contract.
//!
//! One leader at a time holds `lease.leader`. While leader it serves the fleet-wide creates of
//! `agents.cmd` (store the agent, place it, forward the create to its owner on `agent.{id}.cmd`),
//! sends scheduled task runs and dreams to the owning agent, and raises inbox notices. A
//! person's "dream now" reaches the scheduler on `dream.cmd`, and "clean up now" on `cleanup.cmd`.

use super::RoleContract;

pub const CONTRACT: RoleContract = RoleContract {
    role: "control",
    subscribes: &["agents.cmd", "dream.cmd", "cleanup.cmd"],
    publishes: &["agent.*.req", "agent.*.cmd", "dream.cmd", "cleanup.cmd", "inbox.events"],
    leases: &["lease.leader"],
};
