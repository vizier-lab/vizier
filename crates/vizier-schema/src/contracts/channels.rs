//! The `channels` role's bus contract.
//!
//! A channels node reads platform messages and hands each one to the agent it is for; replies
//! come back on the session's events. One node reads a given bot token at a time, holding
//! `lease.reader.{integration}`, and a change to an integration tells it to reconnect.

use super::RoleContract;

pub const CONTRACT: RoleContract = RoleContract {
    role: "channels",
    subscribes: &["session.>", "integration.changed"],
    publishes: &["agent.*.req", "agent.*.cmd"],
    leases: &["lease.reader.*"],
};
