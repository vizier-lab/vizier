use anyhow::Result;

use clap::{Parser, Subcommand};

mod agent;
mod agent_file;
mod bus;
mod fleet;
pub mod config_resolve;
mod logo;
mod onboard;
mod plugin;
mod roles;
mod run;
mod server;
mod shutdown;
mod cleanup;
mod skill;
mod storage;
pub mod telemetry_init;

#[derive(Parser, Debug)]
#[command(version, about, long_about=None)]
#[command(propagate_version = true)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Run vizier agents, servers and channels
    Run(run::RunArgs),
    /// Stops vizier agents, servers and channels
    Shutdown(shutdown::ShutdownArgs),
    /// Delete old conversations and files now, with the periods in the config file
    Cleanup(cleanup::CleanupArgs),
    /// Onboard new user, and generate configurations
    Onboard(onboard::OnboardArgs),
    /// Manage skills (install, list, uninstall, update)
    Skill(skill::SkillArgs),
    /// Install, update and remove plugins
    Plugin(plugin::PluginArgs),
    /// Manage and inspect agents
    Agent(agent::AgentArgs),
    /// Move a workspace between storage backends
    Storage(storage::StorageArgs),
    /// Helpers for running vizier as a cluster
    Fleet(fleet::FleetArgs),
}

pub fn start() -> Result<()> {
    let cli = Cli::parse();

    match &cli.command {
        Commands::Onboard(args) => onboard::onboard(args.clone())?,
        Commands::Run(args) => run::run(args.clone())?,
        Commands::Shutdown(args) => shutdown::shutdown(args.clone())?,
        Commands::Cleanup(args) => cleanup::cleanup(args.clone())?,
        Commands::Skill(args) => skill::skill(args.clone())?,
        Commands::Plugin(args) => plugin::plugin(args.clone())?,
        Commands::Agent(args) => agent::agent(args.clone())?,
        Commands::Storage(args) => storage::storage(args.clone())?,
        Commands::Fleet(args) => fleet::fleet(args.clone())?,
    }

    Ok(())
}
