use anyhow::Result;
use clap::{Args, Subcommand};

use crate::command::VizierCommandClient;
use vizier_core::{config::VizierConfig, schema::{AgentRunState, ChannelState, CommandRequest}};

#[derive(Debug, Args, Clone)]
pub struct AgentArgs {
    #[arg(
        short,
        long,
        value_name = "PATH",
        value_hint = clap::ValueHint::DirPath,
        help = "path to .vizier.yaml or .vizier/config.yaml (optional, uses defaults if omitted)",
    )]
    config: Option<std::path::PathBuf>,

    #[command(subcommand)]
    pub command: AgentCommand,
}

#[derive(Debug, Subcommand, Clone)]
pub enum AgentCommand {
    /// Show running agent processes and their status
    Ps,
    /// Save an agent to a .vz archive or a Vizierfile
    Export(super::agent_file::ExportArgs),
    /// Create an agent from a .vz archive, a Vizierfile or an unpacked folder
    Import(super::agent_file::ImportArgs),
}

pub fn agent(args: AgentArgs) -> Result<()> {
    match args.command {
        AgentCommand::Ps => ps(args.config),
        AgentCommand::Export(export) => super::agent_file::export(export, args.config),
        AgentCommand::Import(import) => super::agent_file::import(import, args.config),
    }
}

fn ps(config_path: Option<std::path::PathBuf>) -> Result<()> {
    let config = super::config_resolve::resolve(config_path)?;

    tokio::runtime::Runtime::new()?.block_on(async move {
        let client = VizierCommandClient::new(config)?;

        // Which roles this process runs (Fleet, #161). A daemon from before the command exists
        // answers "unsupported command"; then the line is simply absent.
        let roles = match client.send_command(CommandRequest::Roles).await {
            Ok(vizier_core::schema::CommandResponse::Ok(body)) => Some(body),
            _ => None,
        };

        // A cluster node also says where everything runs; a single node answers with an error
        // and prints as before.
        let cluster: Option<vizier_fleet::ClusterView> = match client.send_command(CommandRequest::Cluster).await {
            Ok(vizier_core::schema::CommandResponse::Ok(body)) => serde_json::from_str(&body).ok(),
            _ => None,
        };
        if let Some(cluster) = &cluster {
            print_cluster(cluster);
        }

        match client.send_command(CommandRequest::HealthCheck).await {
            Ok(vizier_core::schema::CommandResponse::Ok(body)) => {
                let statuses: Vec<vizier_core::schema::AgentHealthStatus> =
                    serde_json::from_str(&body).unwrap_or_default();

                let d = "\x1b[2m";
                let g = "\x1b[32m";
                let r = "\x1b[31m";
                let reset = "\x1b[0m";

                println!();
                if let Some(roles) = &roles {
                    println!("  {}Roles               {}{}", d, roles, reset);
                    println!();
                }

                if statuses.is_empty() {
                    println!("No agents running.");
                    return Ok(());
                }

                println!("  {}Agent ID           Status{}", d, reset);
                println!("  {}------------------- --------{}", d, reset);

                let y = "\x1b[33m";
                for status in &statuses {
                    let (indicator, color) = match status.state {
                        AgentRunState::Running => ("\u{25cf} online", g),
                        AgentRunState::Starting => ("\u{25cc} starting", y),
                        AgentRunState::Failed => ("\u{25cb} failed", r),
                        AgentRunState::Stopped => ("\u{25cb} stopped", r),
                    };
                    println!("  {:<20} {}{}{}", status.agent_id, color, indicator, reset);
                    if let Some(model) = &status.model {
                        let context = model
                            .context_window
                            .map(|w| format!("context {w} ({:?})", model.context_source).to_lowercase())
                            .unwrap_or_else(|| "context unknown".into());
                        println!(
                            "  {:<20} {}{}/{} · {}{}",
                            "", d, model.provider, model.model, context, reset
                        );
                    }
                    for warning in &status.warnings {
                        println!("  {:<20} {}! {}{}", "", y, warning, reset);
                    }
                    if let Some(error) = &status.last_error {
                        let retry = status
                            .next_retry_at
                            .map(|at| format!(", retrying at {}", at.format("%H:%M:%S %:z")))
                            .unwrap_or_default();
                        println!(
                            "  {:<20} {}{} (failure {}{}){}",
                            "", d, error, status.failures, retry, reset
                        );
                    }
                    for channel in &status.channels {
                        let (indicator, color) = match channel.state {
                            ChannelState::Running => ("\u{25cf} running", g),
                            ChannelState::Reconnecting => ("\u{25cc} reconnecting", y),
                            ChannelState::Failed => ("\u{25cb} failed", r),
                        };
                        let error = channel
                            .last_error
                            .as_ref()
                            .map(|e| format!(" {d}({e}){reset}"))
                            .unwrap_or_default();
                        println!(
                            "  {:<20}   {} {}{}{}{}",
                            "", channel.platform, color, indicator, reset, error
                        );
                    }
                }

                let online = statuses.iter().filter(|s| s.alive).count();
                let total = statuses.len();
                println!();
                println!(
                    "  {}{} agent(s): {} online, {} offline{}",
                    d,
                    total,
                    online,
                    total - online,
                    reset
                );
                println!();

                Ok(())
            }
            Ok(vizier_core::schema::CommandResponse::Error(e)) => {
                eprintln!("Error: {}", e);
                std::process::exit(1);
            }
            Err(e) => {
                eprintln!("Failed to connect to vizier: {}", e);
                std::process::exit(1);
            }
        }
    })
}

/// The cluster part of `agent ps`: nodes, leases and where each agent is placed.
fn print_cluster(cluster: &vizier_fleet::ClusterView) {
    let d = "\x1b[2m";
    let y = "\x1b[33m";
    let reset = "\x1b[0m";
    println!();
    println!("  {d}NODES{reset}");
    for node in &cluster.nodes {
        println!(
            "  {:<24} {}  {d}v{} · {} turn(s) · {} agent(s){reset}{}",
            node.node_id,
            node.roles.join(","),
            node.version,
            node.running_turns,
            node.held_agents,
            if node.draining { format!("  {y}draining{reset}") } else { String::new() }
        );
    }
    if let Some(bus) = &cluster.bus {
        println!();
        println!("  {d}BUS{reset}");
        let since = bus.since.as_deref().map_or_else(String::new, |since| {
            chrono::DateTime::parse_from_rfc3339(since)
                .map_or_else(|_| format!(" since {since}"), |t| t.format(" since %Y-%m-%d %H:%M:%S").to_string())
        });
        let colour = if bus.state == "connected" { "" } else { y };
        println!("  {:<24} {colour}{}{since}{reset}", bus.kind, bus.state);
    }
    println!();
    println!("  {d}LEASES{reset}");
    println!("  {:<24} {}", "leader", cluster.leader.as_deref().unwrap_or("none"));
    for reader in &cluster.readers {
        println!("  {:<24} {}", format!("reader {}", reader.integration), reader.node);
    }
    println!();
    println!("  {d}PLACEMENT{reset}");
    for agent in &cluster.agents {
        if let Some(drain) = &agent.draining {
            let left = chrono::DateTime::parse_from_rfc3339(&drain.deadline_at)
                .map(|at| (at.timestamp() - vizier_core::time::now().timestamp()).max(0))
                .unwrap_or(0);
            let to = drain.to.as_deref().unwrap_or("next worker");
            println!(
                "  {:<24} {}  {y}draining → {to} (deadline in {left}s){reset}",
                agent.agent_id, drain.from
            );
            continue;
        }
        match (&agent.node, &agent.unplaceable) {
            (Some(node), _) => println!("  {:<24} {}", agent.agent_id, node),
            (None, Some(reason)) => println!("  {:<24} {y}unplaceable ({reason}){reset}", agent.agent_id),
            (None, None) => println!("  {:<24} {d}not placed yet{reset}", agent.agent_id),
        }
    }
}
