use anyhow::{Result, bail};
use clap::Args;

use crate::command::{NotRunning, VizierCommandClient};
use vizier_core::config::VizierConfig;

#[derive(Debug, Args, Clone)]
pub struct ShutdownArgs {
    #[arg(
        short,
        long,
        value_name = "PATH",
        value_hint = clap::ValueHint::DirPath,
        help = "path to .vizier.yaml or .vizier/config.yaml (optional, uses defaults if omitted)",
    )]
    config: Option<std::path::PathBuf>,
}

pub fn shutdown(args: ShutdownArgs) -> Result<()> {
    let config = super::config_resolve::resolve(args.config.clone())?;

    tokio::runtime::Runtime::new()?.block_on(async move {
        let connection = VizierCommandClient::new(config)?;
        match connection
            .send_command(vizier_core::schema::CommandRequest::Exit)
            .await
        {
            Ok(res) => tracing::info!("{}", res),
            Err(e) if e.is::<NotRunning>() => bail!(e),
            // A process on its way out may close the socket before it answers.
            Err(_) => {}
        }
        Ok(())
    })
}
