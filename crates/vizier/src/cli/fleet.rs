//! `vizier fleet`: helpers for running vizier as a cluster.

use anyhow::{Result, bail};
use clap::{Args, Subcommand};
use vizier_core::server_role::ServerRole;
use vizier_schema::contracts::RoleContract;

#[derive(Debug, Args, Clone)]
pub struct FleetArgs {
    #[command(subcommand)]
    command: FleetCommand,
}

#[derive(Debug, Subcommand, Clone)]
pub enum FleetCommand {
    /// Print NATS authorization blocks, one user per role, allowing exactly the subjects each
    /// role's bus contract names
    NatsPermissions {
        /// Only this role (gateway-http, gateway-grpc, worker, channels, control)
        #[arg(long)]
        role: Option<String>,
    },
}

pub fn fleet(args: FleetArgs) -> Result<()> {
    match args.command {
        FleetCommand::NatsPermissions { role } => {
            let contracts: Vec<&RoleContract> = match role {
                Some(name) => {
                    let Some(contract) = RoleContract::ALL.iter().find(|c| c.role == name) else {
                        let names: Vec<&str> = RoleContract::ALL.iter().map(|c| c.role).collect();
                        bail!("no role named {name}; the roles are {}", names.join(", "));
                    };
                    vec![contract]
                }
                None => RoleContract::ALL.iter().collect(),
            };
            // Plain output: this is meant to be piped into a NATS server configuration.
            print!("{}", nats_permissions(&contracts));
            Ok(())
        }
    }
}

/// The two buckets every node reads and writes, and the inboxes replies come back on.
fn shared_subjects(contract: &RoleContract) -> Vec<String> {
    let mut subjects = vec!["_INBOX.>".to_string(), "$KV.vizier_state.>".to_string()];
    if !contract.leases.is_empty() {
        subjects.push("$KV.vizier_leases.>".to_string());
    }
    // Key-value reads, watches and expiry go through the JetStream API.
    subjects.push("$JS.API.>".to_string());
    subjects
}

fn quoted(list: &[String]) -> String {
    list.iter().map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(", ")
}

pub fn nats_permissions(contracts: &[&RoleContract]) -> String {
    let mut out = String::from("authorization {\n  users = [\n");
    for contract in contracts {
        let shared = shared_subjects(contract);
        let mut publish: Vec<String> = contract.all_publishes().iter().map(|s| s.to_string()).collect();
        publish.extend(shared.iter().cloned());
        let mut subscribe: Vec<String> = contract.all_subscribes().iter().map(|s| s.to_string()).collect();
        subscribe.extend(shared);
        let env = contract.role.to_uppercase().replace('-', "_");
        out.push_str(&format!(
            "    {{\n      user: \"{role}\"\n      password: ${env}_NATS_PASSWORD\n      permissions: {{\n        publish: {{ allow: [{publish}] }}\n        subscribe: {{ allow: [{subscribe}] }}\n      }}\n    }}\n",
            role = contract.role,
            publish = quoted(&publish),
            subscribe = quoted(&subscribe),
        ));
    }
    out.push_str("  ]\n}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_role_gets_a_user_with_its_contract_and_the_shared_buckets() {
        let all: Vec<&RoleContract> = RoleContract::ALL.iter().collect();
        let text = nats_permissions(&all);
        for role in ServerRole::ALL {
            assert!(text.contains(&format!("user: \"{}\"", role.as_str())), "{role:?}");
        }
        assert!(text.contains("\"agent.*.req\""));
        assert!(text.contains("\"$KV.vizier_state.>\""));
    }

    #[test]
    fn a_role_without_leases_gets_no_lease_bucket() {
        let gateway = RoleContract::ALL.iter().find(|c| c.role == "gateway-http").unwrap();
        assert!(gateway.leases.is_empty());
        assert!(!nats_permissions(&[gateway]).contains("vizier_leases"));
    }
}
