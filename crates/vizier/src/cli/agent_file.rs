//! `vizier agent export` and `vizier agent import`: both ask the running daemon, which applies
//! the same rules as the WebUI.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use clap::Args;

use crate::command::{NotRunning, VizierCommandClient};
use vizier_core::agent_file::{ExportChoice, Part, PartSize};
use vizier_core::schema::{AgentExportAnswer, AgentExportCommand, CommandRequest, CommandResponse};

#[derive(Debug, Args, Clone)]
pub struct ExportArgs {
    /// The agent to save
    agent_id: String,

    /// What to put in the archive, comma-separated: memories, journal, artifacts, history
    #[arg(long, value_delimiter = ',', conflicts_with = "no_parts", default_value = "memories,journal,artifacts")]
    parts: Vec<String>,

    /// Save a Vizierfile only: settings, skills, functions and requirements
    #[arg(long)]
    no_parts: bool,

    /// Include schedules, each with its on or off
    #[arg(long)]
    schedules: bool,

    /// Include triggers, each with its on or off
    #[arg(long)]
    triggers: bool,

    /// Where to write: ./<id>.vz, or ./<Name>.Vizierfile with --no-parts
    #[arg(short, long, value_name = "FILE", conflicts_with = "unpacked")]
    output: Option<PathBuf>,

    /// Write the archive's files into this folder instead of a zip; it must be new or empty
    #[arg(long, value_name = "DIR")]
    unpacked: Option<PathBuf>,

    /// Check as this user instead of the install's administrator
    #[arg(long = "as", value_name = "USER")]
    as_user: Option<String>,
}

pub fn export(args: ExportArgs, config_path: Option<PathBuf>) -> Result<()> {
    let config = super::config_resolve::resolve(config_path)?;
    let mut parts = Vec::new();
    if !args.no_parts {
        for name in &args.parts {
            let Some(part) = Part::parse(name.trim()) else {
                eprintln!("error: unknown part '{name}' (memories, journal, artifacts, history)");
                std::process::exit(2);
            };
            if !parts.contains(&part) {
                parts.push(part);
            }
        }
    }
    let choice = ExportChoice { parts, schedules: args.schedules, triggers: args.triggers };
    let (output, unpacked) = match (&args.unpacked, &args.output) {
        (Some(dir), _) => {
            if dir.read_dir().is_ok_and(|mut entries| entries.next().is_some()) {
                bail!("{} isn't empty", dir.display());
            }
            (dir.clone(), true)
        }
        (None, Some(file)) => (file.clone(), false),
        // The name comes back from the daemon only with the file, so the default is the ID.
        (None, None) if choice.parts.is_empty() => (PathBuf::from(format!("{}.Vizierfile", args.agent_id)), false),
        (None, None) => (PathBuf::from(format!("{}.vz", args.agent_id)), false),
    };
    let output = absolute(&output)?;

    tokio::runtime::Runtime::new()?.block_on(async move {
        let client = VizierCommandClient::new(config)?;
        let command = AgentExportCommand { agent_id: args.agent_id, choice, output, unpacked, as_user: args.as_user };
        let answer = match client.send_command(CommandRequest::AgentExport(command)).await {
            Ok(CommandResponse::Ok(json)) => serde_json::from_str::<AgentExportAnswer>(&json)?,
            Ok(CommandResponse::Error(e)) if e.starts_with("unsupported command") || e.starts_with("not a command") => {
                bail!("this server can't export agents; upgrade it")
            }
            Ok(CommandResponse::Error(e)) => bail!(e),
            Err(e) if e.is::<NotRunning>() => bail!("vizier is not running"),
            Err(e) => bail!(e),
        };
        println!("{}", wrote_line(&answer));
        Ok(())
    })
}

fn absolute(path: &Path) -> Result<PathBuf> {
    Ok(if path.is_absolute() { path.to_path_buf() } else { std::env::current_dir()?.join(path) })
}

fn wrote_line(answer: &AgentExportAnswer) -> String {
    let name = answer.output.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let counted: Vec<String> = answer
        .parts
        .iter()
        .map(|(part, PartSize { count, .. })| {
            let noun = match part {
                Part::Memories => "memories",
                Part::Journal => "journal entries",
                Part::Artifacts => "artifacts",
                Part::History => "conversations",
            };
            format!("{count} {noun}")
        })
        .collect();
    if counted.is_empty() {
        format!("Wrote {name} ({})", size(answer.bytes))
    } else {
        format!("Wrote {name} ({}: {})", size(answer.bytes), counted.join(", "))
    }
}

fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 { format!("{bytes} B") } else { format!("{value:.1} {}", UNITS[unit]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wrote_line_counts_each_part() {
        let mut parts = std::collections::BTreeMap::new();
        parts.insert(Part::Memories, PartSize { count: 214, bytes: 0 });
        parts.insert(Part::Journal, PartSize { count: 61, bytes: 0 });
        let answer = AgentExportAnswer { output: PathBuf::from("/tmp/pele.vz"), bytes: 4_800_000, parts };
        assert_eq!(wrote_line(&answer), "Wrote pele.vz (4.8 MB: 214 memories, 61 journal entries)");
        let bare = AgentExportAnswer { output: PathBuf::from("Pele.Vizierfile"), bytes: 900, parts: Default::default() };
        assert_eq!(wrote_line(&bare), "Wrote Pele.Vizierfile (900 B)");
    }
}
