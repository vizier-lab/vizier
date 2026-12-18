use anyhow::{Result, bail};
use clap::Args;

use crate::command::{NotRunning, VizierCommandClient};
use vizier_core::schema::cleanup::{CleanupAnswer, CleanupPreview, CleanupRun, SkipReason};
use vizier_core::schema::{CommandRequest, CommandResponse};

#[derive(Debug, Args, Clone)]
pub struct CleanupArgs {
    /// Only count what would be deleted, with the periods in the config file; delete nothing
    #[arg(long)]
    dry_run: bool,

    #[arg(
        short,
        long,
        value_name = "PATH",
        value_hint = clap::ValueHint::DirPath,
        help = "path to .vizier.yaml or .vizier/config.yaml (optional, uses defaults if omitted)",
    )]
    config: Option<std::path::PathBuf>,
}

pub fn cleanup(args: CleanupArgs) -> Result<()> {
    let config = super::config_resolve::resolve(args.config.clone())?;

    tokio::runtime::Runtime::new()?.block_on(async move {
        let client = VizierCommandClient::new(config)?;
        let response = match client.send_command(CommandRequest::Cleanup { dry_run: args.dry_run }).await {
            Ok(response) => response,
            Err(e) if e.is::<NotRunning>() => bail!("vizier is not running"),
            Err(e) => bail!(e),
        };
        let answer = match response {
            CommandResponse::Ok(json) => serde_json::from_str::<CleanupAnswer>(&json)?,
            CommandResponse::Error(e) if e.starts_with("unsupported command") || e.starts_with("not a command") => {
                bail!("this server doesn't support cleanup; upgrade it")
            }
            CommandResponse::Error(e) => bail!(e),
        };
        match answer {
            CleanupAnswer::Preview(preview) => {
                print_preview(&preview);
                Ok(())
            }
            CleanupAnswer::Run(run) => {
                print_run(&run);
                if run.errors > 0 {
                    for message in &run.error_messages {
                        eprintln!("  {message}");
                    }
                    bail!("the cleanup finished with {} error(s)", run.errors);
                }
                Ok(())
            }
            CleanupAnswer::InProgress => bail!("a cleanup is already running"),
            CleanupAnswer::NothingToClean => bail!("nothing to clean up: set vizier.cleanup in the config"),
        }
    })
}

fn print_preview(preview: &CleanupPreview) {
    println!("Would remove (nothing was deleted):");
    println!("conversations deleted: {}", count(preview.conversations_to_delete as u64));
    println!("messages trimmed: {}", count(preview.messages_to_trim as u64));
    println!("conversations with files cleared: {}", count(preview.conversations_files_to_clear as u64));
    println!("files removed: {} ({})", count(preview.files_to_remove as u64), size(preview.bytes_to_free));
}

fn print_run(run: &CleanupRun) {
    println!("conversations deleted: {}", count(run.conversations_deleted as u64));
    println!("messages trimmed: {}", count(run.messages_trimmed as u64));
    println!("conversations with files cleared: {}", count(run.conversations_files_cleared as u64));
    println!("files removed: {} ({})", count(run.files_removed as u64), size(run.bytes_freed));
    if !run.skipped.is_empty() {
        let reasons: Vec<String> = run
            .skipped
            .iter()
            .map(|s| {
                let why = match s.reason {
                    SkipReason::TurnActive => "a turn was running",
                    SkipReason::LearningPending => "learning not done yet",
                    SkipReason::WorkerRunning => "work was still running",
                };
                format!("{} ({why})", count(s.count as u64))
            })
            .collect();
        println!("skipped: {}", reasons.join(", "));
    }
    if !run.complete {
        println!("stopped at its time limit; the rest is cleaned up at the next check");
    }
}

/// `3402` as `3,402`.
fn count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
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
    fn counts_and_sizes_read_like_the_contract() {
        assert_eq!(count(3402), "3,402");
        assert_eq!(count(12), "12");
        assert_eq!(count(1_000_000), "1,000,000");
        assert_eq!(size(2_300_000_000), "2.3 GB");
        assert_eq!(size(512), "512 B");
    }
}
