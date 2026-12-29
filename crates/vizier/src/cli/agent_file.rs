//! `vizier agent export` and `vizier agent import`: both ask the running daemon, which applies
//! the same rules as the WebUI.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use clap::Args;

use crate::command::{NotRunning, VizierCommandClient};
use vizier_core::agent_file::{ExportChoice, ImportOptions, ImportPreview, Part, PartSize};
use vizier_core::schema::{
    AgentExportAnswer, AgentExportCommand, AgentImportAnswer, AgentImportCommand, CommandRequest, CommandResponse,
};

#[derive(Debug, Args, Clone)]
pub struct ExportArgs {
    /// The agent to save
    agent_id: String,

    /// What to put in the archive, comma-separated: memories, journal, artifacts, history
    #[arg(long, value_delimiter = ',', conflicts_with = "no_parts", default_value = "memories,journal,artifacts")]
    parts: Vec<String>,

    /// Save a Vizierfile only: the agent, its skills and functions, and the names of its connections without their settings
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
    let choice = ExportChoice {
        parts,
        schedules: args.schedules.into(),
        triggers: args.triggers.into(),
        ..Default::default()
    };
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

#[derive(Debug, Args, Clone)]
pub struct ImportArgs {
    /// A .vz archive, a Vizierfile, or an unpacked folder
    path: PathBuf,

    /// Show what would be imported and what is missing, and create nothing
    #[arg(long)]
    dry_run: bool,

    /// The new agent's ID (default: the file's, or the next free one)
    #[arg(long)]
    id: Option<String>,

    /// The new agent's name
    #[arg(long)]
    name: Option<String>,

    /// The model to use instead of the file's, as provider/model
    #[arg(long, value_name = "PROVIDER/MODEL")]
    model: Option<String>,

    /// A key or setting a connection needs, as NAME.PATH=VALUE; VALUE may be env:VAR or file:PATH, and a list is JSON
    #[arg(long = "integration", value_name = "NAME.PATH=VALUE")]
    integrations: Vec<String>,

    /// A secret's value, as NAME=VALUE; VALUE may be env:VAR or file:PATH
    #[arg(long = "secret", value_name = "NAME=VALUE")]
    secrets: Vec<String>,

    /// Leave an integration or secret out
    #[arg(long, value_name = "NAME")]
    drop: Vec<String>,

    /// A part not to bring in: memories, journal, artifacts or history
    #[arg(long = "skip-part", value_name = "PART")]
    skip_parts: Vec<String>,

    /// Bring in no schedules
    #[arg(long)]
    no_schedules: bool,

    /// Bring in no triggers
    #[arg(long)]
    no_triggers: bool,

    /// Bring in this schedule or trigger switched off
    #[arg(long, value_name = "SLUG")]
    off: Vec<String>,

    /// The new agent's owner, and whose role is checked, instead of the administrator
    #[arg(long = "as", value_name = "USER")]
    as_user: Option<String>,
}

/// A value given on the command line: itself, `env:VAR` or `file:PATH`. Read here, so the
/// daemon never sees where it came from and nothing is printed.
fn value_of(given: &str) -> Result<String> {
    if let Some(var) = given.strip_prefix("env:") {
        return std::env::var(var).map_err(|_| anyhow::anyhow!("the environment has no {var}"));
    }
    if let Some(path) = given.strip_prefix("file:") {
        return Ok(std::fs::read_to_string(path).map_err(|e| anyhow::anyhow!("can't read {path}: {e}"))?.trim_end().to_string());
    }
    Ok(given.to_string())
}

fn import_options(args: &ImportArgs) -> Result<ImportOptions> {
    let mut options = ImportOptions {
        id: args.id.clone(),
        name: args.name.clone(),
        model: args.model.clone(),
        drop: args.drop.clone(),
        schedules: !args.no_schedules,
        triggers: !args.no_triggers,
        off: args.off.clone(),
        ..Default::default()
    };
    for given in &args.integrations {
        let (target, value) = given.split_once('=').ok_or_else(|| anyhow::anyhow!("--integration takes NAME.PATH=VALUE, not '{given}'"))?;
        let (name, path) = target.split_once('.').ok_or_else(|| anyhow::anyhow!("--integration takes NAME.PATH=VALUE, not '{given}'"))?;
        options.keys.entry(name.to_string()).or_default().insert(path.to_string(), value_of(value)?);
    }
    for given in &args.secrets {
        let (name, value) = given.split_once('=').ok_or_else(|| anyhow::anyhow!("--secret takes NAME=VALUE, not '{given}'"))?;
        options.secrets.insert(name.to_string(), value_of(value)?);
    }
    for name in &args.skip_parts {
        let part = Part::parse(name.trim()).ok_or_else(|| anyhow::anyhow!("unknown part '{name}' (memories, journal, artifacts, history)"))?;
        options.skip_parts.push(part);
    }
    Ok(options)
}

pub fn import(args: ImportArgs, config_path: Option<PathBuf>) -> Result<()> {
    let config = super::config_resolve::resolve(config_path)?;
    let options = match import_options(&args) {
        Ok(options) => options,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    };
    let path = absolute(&args.path)?;
    let dry_run = args.dry_run;

    tokio::runtime::Runtime::new()?.block_on(async move {
        let client = VizierCommandClient::new(config)?;
        let command = AgentImportCommand { path, options, dry_run, as_user: args.as_user };
        let json = match client.send_command(CommandRequest::AgentImport(command)).await {
            Ok(CommandResponse::Ok(json)) => json,
            Ok(CommandResponse::Error(e)) if e.starts_with("unsupported command") || e.starts_with("not a command") => {
                bail!("this server can't import agents; upgrade it")
            }
            Ok(CommandResponse::Error(e)) => {
                eprintln!("{e}");
                eprintln!("Nothing was created.");
                std::process::exit(1);
            }
            Err(e) if e.is::<NotRunning>() => bail!("vizier is not running"),
            Err(e) => bail!(e),
        };
        if dry_run {
            let preview: ImportPreview = serde_json::from_str(&json)?;
            println!("{}", preview_text(&args.path, &preview));
            if !preview.missing.is_empty() {
                std::process::exit(1);
            }
        } else {
            let answer: AgentImportAnswer = serde_json::from_str(&json)?;
            println!("Imported {} as {}", answer.name, answer.agent_id);
            for warning in answer.warnings {
                println!("  {warning}");
            }
        }
        Ok(())
    })
}

/// A dry run, one line per thing the file brings.
fn preview_text(path: &Path, preview: &ImportPreview) -> String {
    let plan = &preview.plan;
    let s = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
    let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut out = vec![format!(
        "{}  ({file}, {}, Vizier {})",
        s(&plan["agent"]["name"]),
        size(plan["file"]["bytes"].as_u64().unwrap_or(0)),
        s(&plan["file"]["vizier_version"])
    )];
    out.push(format!("  id         {}", s(&plan["agent"]["agent_id"])));
    let connected = if plan["model"]["state"] == "provider_not_connected" { "not connected" } else { "connected" };
    out.push(format!("  model      {}/{}   {connected}", s(&plan["agent"]["provider"]), s(&plan["agent"]["model"])));
    let parts: Vec<String> = plan["parts"]
        .as_object()
        .map(|parts| parts.iter().map(|(name, size)| format!("{name} {}", size["count"])).collect())
        .unwrap_or_default();
    if !parts.is_empty() {
        out.push(format!("  parts      {}", parts.join(" · ")));
    }
    for r in plan["collections"].as_array().into_iter().flatten() {
        let name = s(&r["name"]);
        let state = match s(&r["state"]).as_str() {
            "here" => "here".to_string(),
            "will_create" => "will create".to_string(),
            "unavailable" => format!("unavailable ({})", s(&r["reason"])),
            other => other.to_string(),
        };
        out.push(format!("  collection {name}   {state}"));
    }
    for r in plan["integrations"].as_array().into_iter().flatten() {
        let name = s(&r["name"]);
        let needs: Vec<String> = r["missing"].as_array().into_iter().flatten().map(s).collect();
        let state = if needs.iter().any(|p| preview.missing.contains(&format!("{name}.{p}"))) { "missing" } else { "ready" };
        let what = if needs.is_empty() { String::new() } else { format!("needs {}", needs.join(", ")) };
        out.push(format!("  {name:<10} {}/{}   {what}   {state}", s(&r["family"]), s(&r["kind"])));
    }
    for r in plan["secrets"].as_array().into_iter().flatten() {
        let name = s(&r["name"]);
        let state = if preview.missing.contains(&name) { "missing" } else { "given" };
        out.push(format!("  {name}  secret   {state}"));
    }
    for t in plan["schedules"].as_array().into_iter().flatten().chain(plan["triggers"].as_array().into_iter().flatten()) {
        out.push(format!("  schedules  {}  {}", s(&t["slug"]), if t["active"] == true { "on" } else { "off" }));
    }
    for l in plan["left_out"].as_array().into_iter().flatten() {
        out.push(format!("  left out   {} ({})", s(&l["name"]), s(&l["reason"])));
    }
    if !preview.missing.is_empty() {
        out.push(format!("Missing: {}", preview.missing.join(", ")));
    }
    out.join("\n")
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
    fn values_come_from_the_line_the_environment_or_a_file() {
        assert_eq!(value_of("plain").unwrap(), "plain");
        let file = std::env::temp_dir().join(format!("vizier-import-key-{}", std::process::id()));
        std::fs::write(&file, "from-file\n").unwrap();
        assert_eq!(value_of(&format!("file:{}", file.display())).unwrap(), "from-file");
        std::fs::remove_file(&file).unwrap();
        assert!(value_of("env:VIZIER_TEST_SURELY_UNSET_9").is_err());
    }

    #[test]
    fn import_arguments_become_options() {
        use clap::Parser;
        #[derive(Parser)]
        struct Cli {
            #[command(flatten)]
            args: ImportArgs,
        }
        let cli = Cli::parse_from([
            "vizier", "pele.vz", "--integration", "github.env.GITHUB_TOKEN=t", "--secret", "OPENWEATHER_KEY=k", "--drop", "brave",
            "--skip-part", "history", "--off", "weekly-digest",
        ]);
        let options = import_options(&cli.args).unwrap();
        assert_eq!(options.keys["github"]["env.GITHUB_TOKEN"], "t");
        assert_eq!(options.secrets["OPENWEATHER_KEY"], "k");
        assert_eq!(options.drop, vec!["brave".to_string()]);
        assert_eq!(options.skip_parts, vec![Part::History]);
        assert_eq!(options.off, vec!["weekly-digest".to_string()]);
    }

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
