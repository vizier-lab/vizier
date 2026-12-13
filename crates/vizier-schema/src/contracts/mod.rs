//! What each Fleet role subscribes to, publishes and leases.
//!
//! Every role's row matches the subject table of the Fleet bus contract docs.
//! [`RoleContract::validate`] checks each one, so a bad pattern or a duplicate fails a test
//! rather than a deployment.

use std::collections::HashSet;

use crate::subject::SubjectPattern;

pub mod channels;
pub mod control;
pub mod gateway_grpc;
pub mod gateway_http;
pub mod worker;

/// What every node subscribes to, whatever its roles: each engine's event pump hears every
/// event family, answers its own command socket, and serves file commands.
pub const EVERY_NODE_SUBSCRIBES: &[&str] = &[
    "session.>",
    "inbox.events",
    "app.>",
    "integration.changed",
    "skill.changed",
    "files.cmd",
    "process.*.cmd",
];

/// What every node may publish, whatever its roles: the events of the work it does (a session's
/// frames, an inbox notice, an app or integration change) and its own command socket's commands.
pub const EVERY_NODE_PUBLISHES: &[&str] = &[
    "session.*.events",
    "inbox.events",
    "app.>",
    "integration.changed",
    "skill.changed",
    "process.*.cmd",
];

/// One role's bus contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoleContract {
    pub role: &'static str,
    /// Subject patterns the role subscribes to.
    pub subscribes: &'static [&'static str],
    /// Subjects (or subject shapes, with `*` for an identifier) the role publishes to.
    pub publishes: &'static [&'static str],
    /// Lease names the role takes.
    pub leases: &'static [&'static str],
}

impl RoleContract {
    /// Every pattern parses, no list repeats an entry, and every lease name is non-empty.
    pub fn validate(&self) -> Result<(), String> {
        let role = self.role;
        for (what, list) in [("subscribes", self.subscribes), ("publishes", self.publishes)] {
            for entry in list {
                SubjectPattern::parse(*entry).map_err(|e| format!("{role} {what}: {e}"))?;
            }
            no_duplicates(role, what, list)?;
        }
        for lease in self.leases {
            if lease.trim().is_empty() {
                return Err(format!("{role} leases: an empty lease name"));
            }
        }
        no_duplicates(role, "leases", self.leases)
    }

    /// What a node of this role subscribes to: its own subjects and [`EVERY_NODE_SUBSCRIBES`].
    pub fn all_subscribes(&self) -> Vec<&'static str> {
        merged(self.subscribes, EVERY_NODE_SUBSCRIBES)
    }

    /// What a node of this role publishes on: its own subjects and [`EVERY_NODE_PUBLISHES`].
    pub fn all_publishes(&self) -> Vec<&'static str> {
        merged(self.publishes, EVERY_NODE_PUBLISHES)
    }

    /// Every role, in a fixed order.
    pub const ALL: [RoleContract; 5] = [
        gateway_http::CONTRACT,
        gateway_grpc::CONTRACT,
        worker::CONTRACT,
        channels::CONTRACT,
        control::CONTRACT,
    ];
}

fn no_duplicates(role: &str, what: &str, list: &[&str]) -> Result<(), String> {
    let mut seen = HashSet::new();
    match list.iter().find(|entry| !seen.insert(**entry)) {
        Some(dup) => Err(format!("{role} {what}: {dup:?} is listed twice")),
        None => Ok(()),
    }
}

fn merged(own: &[&'static str], every: &[&'static str]) -> Vec<&'static str> {
    let mut all: Vec<&'static str> = own.to_vec();
    all.extend(every.iter().filter(|s| !own.contains(s)));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_role_contract_validates() {
        for contract in RoleContract::ALL {
            contract.validate().unwrap_or_else(|e| panic!("{e}"));
        }
    }

    #[test]
    fn every_role_has_a_distinct_name() {
        let names: HashSet<_> = RoleContract::ALL.iter().map(|c| c.role).collect();
        assert_eq!(names.len(), RoleContract::ALL.len());
    }

    #[test]
    fn a_bad_pattern_is_rejected() {
        let bad = RoleContract { role: "x", subscribes: &["a.>.b"], publishes: &[], leases: &[] };
        assert!(bad.validate().unwrap_err().contains("subscribes"));
        let bad = RoleContract { role: "x", subscribes: &[], publishes: &["ag*nt"], leases: &[] };
        assert!(bad.validate().unwrap_err().contains("publishes"));
    }

    #[test]
    fn a_duplicate_is_rejected() {
        let bad = RoleContract { role: "x", subscribes: &["a.b", "a.b"], publishes: &[], leases: &[] };
        assert!(bad.validate().unwrap_err().contains("twice"));
        let bad = RoleContract { role: "x", subscribes: &[], publishes: &[], leases: &["leader", "leader"] };
        assert!(bad.validate().unwrap_err().contains("twice"));
    }

    #[test]
    fn an_empty_lease_name_is_rejected() {
        let bad = RoleContract { role: "x", subscribes: &[], publishes: &[], leases: &[" "] };
        assert!(bad.validate().is_err());
    }
}
