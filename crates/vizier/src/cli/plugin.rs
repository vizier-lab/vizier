//! `vizier plugin`: the running daemon does the work, with the same rules as the WebUI. Listing
//! and turning off also work on the storage while Vizier isn't running, so that a plugin that
//! keeps it from starting can be got out of the way.

use std::{
    io::{IsTerminal, Write},
    path::PathBuf,
    time::Duration,
};

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::command::{NotRunning, VizierCommandClient};
use vizier_core::{
    config::VizierConfig,
    plugins::{
        fetch::PluginSource,
        output::OutputPart,
        requirements::{ProgramCheck, ProgramState},
        review::{Blocker, PluginTrait, TraitKind},
    },
    schema::{
        CommandRequest, CommandResponse, PluginAnswer, PluginCommand,
        plugin::{InstallState, PluginHealth},
    },
    service::plugins::{ApproveInstall, InstallView, PluginView, ReviewView, StartInstall},
};

#[derive(Debug, Args, Clone)]
pub struct PluginArgs {
    #[arg(
        short,
        long,
        global = true,
        value_name = "PATH",
        value_hint = clap::ValueHint::DirPath,
        help = "path to .vizier.yaml or .vizier/config.yaml (optional, uses defaults if omitted)",
    )]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: PluginSubcommand,
}

#[derive(Debug, Subcommand, Clone)]
enum PluginSubcommand {
    /// List the installed plugins and how they do; works while Vizier isn't running
    List,
    /// Show what a plugin would run and may do, and install it if you agree
    Install(InstallArgs),
    /// Bring a newer version of a plugin from where it was installed
    Update {
        id: String,
        /// Agree to what the review shows, without being asked
        #[arg(long)]
        yes: bool,
    },
    /// Go back to the version before
    Back { id: String },
    /// Turn a plugin on
    On { id: String },
    /// Turn a plugin off; works while Vizier isn't running
    Off {
        id: String,
        /// Do it even if agents or other plugins use it, without being asked
        #[arg(long)]
        yes: bool,
    },
    /// Remove a plugin and its files; what agents set up for it is kept
    Remove {
        id: String,
        /// Do it even if agents or other plugins use it, without being asked
        #[arg(long)]
        yes: bool,
    },
    /// Show what a plugin printed lately
    Logs { id: String },
}

#[derive(Debug, Args, Clone)]
struct InstallArgs {
    /// The address of a Git repository or of a .zip or .tar.gz, or a folder or archive on this machine
    source: String,
    /// The branch, tag or commit of the repository
    #[arg(long = "ref", value_name = "REF")]
    reference: Option<String>,
    /// The folder of the repository or archive the plugin is in
    #[arg(long, value_name = "DIR")]
    subfolder: Option<String>,
    /// The name of the global secret to sign in to the address with
    #[arg(long, value_name = "NAME")]
    secret: Option<String>,
    /// Use the folder in place, and start the plugin again whenever a file changes: for its author
    #[arg(long, conflicts_with_all = ["reference", "subfolder", "secret"])]
    link: bool,
    /// Agree to what the review shows, without being asked
    #[arg(long)]
    yes: bool,
}

/// Where a plugin comes from, as [`PluginCommand`] takes it.
#[derive(Debug, PartialEq)]
enum Origin {
    Source(PluginSource),
    Archive(PathBuf),
}

fn source(args: &InstallArgs) -> Result<Origin> {
    let given = args.source.clone();
    let path = PathBuf::from(&given);
    if path.exists() {
        if args.reference.is_some() || args.subfolder.is_some() || args.secret.is_some() {
            bail!("--ref, --subfolder and --secret are for an address; {given} is on this machine");
        }
        let path = std::path::absolute(path)?;
        return Ok(match path.is_dir() {
            true if args.link => Origin::Source(PluginSource::Link { path: path.to_string_lossy().into_owned() }),
            false if args.link => bail!("--link is for a folder"),
            true => Origin::Source(PluginSource::Folder { path: path.to_string_lossy().into_owned() }),
            false => Origin::Archive(path),
        });
    }
    if args.link {
        bail!("--link is for a folder on this machine, and there is no {given} here");
    }
    if !given.contains(':') {
        bail!("there is no {given} here, and it isn't an address");
    }
    let (subfolder, secret) = (args.subfolder.clone(), args.secret.clone());
    let file = given.split(['?', '#']).next().unwrap_or_default().to_lowercase();
    if [".zip", ".tar.gz", ".tgz"].iter().any(|end| file.ends_with(end)) {
        if args.reference.is_some() {
            bail!("--ref is for a Git repository; {given} is an archive");
        }
        return Ok(Origin::Source(PluginSource::Archive { url: given, subfolder, secret }));
    }
    Ok(Origin::Source(PluginSource::Git { url: given, reference: args.reference.clone(), subfolder, secret }))
}

/// Why something wasn't done.
#[derive(Debug)]
struct Refused {
    message: String,
    code: Option<String>,
    data: Option<Value>,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Refused {}

fn read<T: DeserializeOwned>(answer: PluginAnswer) -> Result<T> {
    match answer {
        PluginAnswer::Done(value) => serde_json::from_value(value).context("this server is of another version"),
        PluginAnswer::Refused { message, code, data } => Err(Refused { message, code, data }.into()),
    }
}

struct Client {
    config: VizierConfig,
}

impl Client {
    async fn ask<T: DeserializeOwned>(&self, command: PluginCommand) -> Result<T> {
        let client = VizierCommandClient::new(self.config.clone())?;
        match client.send_command(CommandRequest::Plugin(command)).await? {
            CommandResponse::Ok(json) => read(serde_json::from_str(&json)?),
            CommandResponse::Error(e) if e.starts_with("unsupported command") || e.starts_with("not a command") => {
                bail!("this server has no plugins; upgrade it")
            }
            CommandResponse::Error(e) => bail!(e),
        }
    }

    /// [`Self::ask`], on the storage when no Vizier runs. Also says whether one does.
    async fn ask_anyway<T: DeserializeOwned>(&self, command: PluginCommand) -> Result<(T, bool)> {
        match self.ask(command.clone()).await {
            Err(e) if e.is::<NotRunning>() => {
                let deps = vizier_core::dependencies::VizierDependencies::new(self.config.clone()).await?;
                let services = vizier_core::service::Services::new(deps);
                Ok((read(vizier_core::service::plugins::command(&services, command).await)?, false))
            }
            other => Ok((other?, true)),
        }
    }

    /// Wait until `install` needs a person or is over, showing what its build prints.
    async fn settled(&self, mut install: InstallView) -> Result<InstallView> {
        let mut after = 0;
        loop {
            let running = install.state.is_running();
            if matches!(install.state, InstallState::Building | InstallState::Checking) || !running {
                let part: OutputPart = self.ask(PluginCommand::BuildOutput { id: install.id.clone(), after }).await?;
                print!("{}", safe(&part.text));
                std::io::stdout().flush()?;
                after = part.next;
            }
            if !running {
                return Ok(install);
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
            install = self.ask(PluginCommand::Install { id: install.id }).await?;
        }
    }

    async fn install(&self, started: InstallView, yes: bool) -> Result<()> {
        println!("Looking at it; nothing of it runs yet.");
        let install = self.settled(started).await?;
        if let Some(problem) = &install.problem {
            if problem.code == "up_to_date" {
                println!("It is up to date.");
                return Ok(());
            }
            match &problem.field {
                Some(field) => bail!("{field}: {}", problem.message),
                None => bail!("{}", problem.message),
            }
        }
        let (Some(review), Some(fingerprint)) = (&install.review, &install.fingerprint) else {
            bail!("somebody stopped it");
        };
        println!("{}", safe(&describe(review)));
        let cancel = PluginCommand::Cancel { id: install.id.clone() };
        if !review.blocked_by.is_empty() {
            self.ask::<InstallView>(cancel).await?;
            bail!("it can't be installed: {}", review.blocked_by.iter().map(|b| blocker(*b)).collect::<Vec<_>>().join(", "));
        }
        let question = if install.is_update { "Update it?" } else { "Install it?" };
        match agreed(question, yes) {
            Ok(true) => {}
            other => {
                self.ask::<InstallView>(cancel).await?;
                other?;
                println!("Nothing was installed.");
                return Ok(());
            }
        }
        let body = ApproveInstall { fingerprint: fingerprint.clone(), settings: Default::default(), limits: None };
        let install = self.settled(self.ask(PluginCommand::Approve { id: install.id.clone(), body }).await?).await?;
        match (install.state, &install.problem) {
            (InstallState::Ready, _) => {}
            (_, Some(problem)) => bail!("{}", problem.message),
            _ => bail!("somebody stopped it"),
        }
        println!("{} {} is installed.", review.name, review.version);
        let unset: Vec<&str> =
            review.fields.iter().filter(|f| f.required && f.default.is_none()).map(|f| f.label.as_ref()).collect();
        if !install.is_update && !unset.is_empty() {
            println!("Set {} in Settings › Plugins before it is used.", unset.join(", "));
        }
        if !install.is_update && review.adds.iter().any(|t| t.kind == TraitKind::Tool) {
            println!("Give it to agents in Settings › Addons.");
        }
        Ok(())
    }

    /// Do what `command` makes, asking first when others are affected.
    async fn confirmed<T: DeserializeOwned>(&self, yes: bool, command: impl Fn(Option<String>) -> PluginCommand, offline: bool) -> Result<bool> {
        let ask = async |command| match offline {
            true => self.ask_anyway::<T>(command).await.map(|_| ()),
            false => self.ask::<T>(command).await.map(|_| ()),
        };
        let mut confirm = None;
        // What it would do may change while the person reads, which asks them again.
        loop {
            let refused = match ask(command(confirm.take())).await {
                Ok(()) => return Ok(true),
                Err(e) => e.downcast::<Refused>()?,
            };
            let data = refused.data.as_ref().filter(|_| refused.code.as_deref() == Some("needs_confirming"));
            let Some(token) = data.and_then(|data| data["confirm"].as_str()) else { return Err(refused.into()) };
            println!("{}", safe(&consequences(data.unwrap_or(&Value::Null))));
            if !agreed("Do it?", yes)? {
                return Ok(false);
            }
            confirm = Some(token.to_string());
        }
    }
}

/// Ask on the terminal, unless `yes` was said beforehand.
fn agreed(question: &str, yes: bool) -> Result<bool> {
    if yes {
        return Ok(true);
    }
    if !std::io::stdin().is_terminal() {
        bail!("nobody is here to agree; pass --yes");
    }
    Ok(inquire::Confirm::new(question).with_default(false).prompt()?)
}

/// Text of a plugin's author, without what would let it draw over the rest of the terminal.
fn safe(text: &str) -> String {
    text.chars().filter(|c| matches!(c, '\n' | '\t') || !c.is_control()).collect()
}

fn blocker(blocker: Blocker) -> &'static str {
    match blocker {
        Blocker::Vizier => "it needs another version of Vizier",
        Blocker::System => "it doesn't run on this system",
        Blocker::Programs => "a program it needs is missing",
        Blocker::Plugins => "a plugin it needs is missing",
        Blocker::BuildsNotAllowed => "this server's configuration doesn't allow building plugins",
    }
}

fn adds(plugin_trait: &PluginTrait) -> Option<String> {
    let name = &plugin_trait.name;
    Some(match plugin_trait.kind {
        TraitKind::Model => format!("asks a model: {name}"),
        TraitKind::CallsTool => format!("calls the agent's tool {name}"),
        TraitKind::Files => "reads files people attach".into(),
        TraitKind::Notes => "tells the agent something".into(),
        TraitKind::Network => format!("says it talks to {name}"),
        TraitKind::Guard => format!("can stop what agents do: {name}"),
        TraitKind::Hook => format!("can change what agents do: {name}"),
        TraitKind::Ability => format!("in the WebUI: {name}"),
        TraitKind::Channel => format!("adds the channel {name}"),
        TraitKind::Webui => format!("adds to the WebUI: {name}"),
        TraitKind::Tool if name.is_empty() => "adds tools".into(),
        TraitKind::Tool => format!("adds the tool {name}"),
        TraitKind::Setting => format!("has the setting {name}"),
        // Listed with whether they are there.
        TraitKind::Program | TraitKind::Plugin => return None,
    })
}

fn program(check: &ProgramCheck) -> String {
    let wanted = check.wanted.as_deref().map(|wanted| format!(" {wanted}")).unwrap_or_default();
    let state = match check.state {
        ProgramState::Found => "found".to_string(),
        ProgramState::Unchecked => "found, its version is checked after you agree".into(),
        ProgramState::Missing => "missing".into(),
        ProgramState::WrongVersion => format!("found {}", check.version.as_deref().unwrap_or("another version")),
    };
    let optional = if check.optional { ", optional" } else { "" };
    let install = check.install.as_ref().filter(|_| check.state == ProgramState::Missing);
    format!("{}{wanted}: {state}{optional}{}", check.name, install.map(|how| format!(" (install with: {how})")).unwrap_or_default())
}

/// The review, as text.
fn describe(review: &ReviewView) -> String {
    let mut out = format!("\n{} {} ({})\n{}\n", review.name, review.version, review.id, review.summary);
    let mut section = |title: &str, lines: Vec<String>| {
        if !lines.is_empty() {
            out.push_str(&format!("\n{title}\n"));
            lines.iter().for_each(|line| out.push_str(&format!("  {line}\n")));
        }
    };
    let by = [("Author", &review.author), ("License", &review.license), ("Home", &review.homepage)];
    section("About", by.iter().filter_map(|(name, value)| Some(format!("{name}: {}", value.as_ref()?))).collect());
    if let Some(changes) = &review.changes {
        let mut lines: Vec<String> = changes.more.iter().filter_map(adds).map(|line| format!("+ {line}")).collect();
        lines.extend(changes.less.iter().filter_map(adds).map(|line| format!("- {line}")));
        if changes.commands {
            lines.push("the commands that build or run it are others".into());
        }
        if lines.is_empty() {
            lines.push("nothing in what it may do".into());
        }
        section(&format!("Different from {}", changes.from), lines);
    }
    section("What it does", review.adds.iter().filter_map(adds).collect());
    section("Programs it needs", review.programs.iter().map(program).collect());
    section(
        "Plugins it needs",
        review
            .needs
            .iter()
            .map(|need| {
                let state = match (&need.installed, need.met) {
                    (_, true) => "installed".to_string(),
                    (Some(version), false) => format!("{version} is installed, which is off or doesn't fit"),
                    (None, false) => "missing".into(),
                };
                format!("{} {}: {state}{}", need.id, need.wanted, if need.optional { ", optional" } else { "" })
            })
            .collect(),
    );
    section("Run once to build it", review.commands.iter().map(|words| words.join(" ")).collect());
    section("Run while it is on", review.runs.iter().cloned().collect());
    for script in &review.scripts {
        let mut lines: Vec<String> = script
            .text
            .lines()
            .enumerate()
            .map(|(at, line)| {
                let downloads = if script.downloads.contains(&(at + 1)) { "↓" } else { " " };
                format!("{:>4} {downloads} {line}", at + 1)
            })
            .collect();
        if script.cut {
            lines.push("… the rest is left out here".into());
        }
        section(&format!("{} (↓ seems to download)", script.path), lines);
    }
    if !review.commands.is_empty() || review.runs.is_some() {
        out.push_str("\nIt runs as the same user as Vizier and can do whatever that user can.\n");
    }
    out
}

fn consequences(data: &Value) -> String {
    let mut lines = vec![];
    if let Some(agents) = data["agents"].as_u64().filter(|n| *n > 0) {
        lines.push(format!("{agents} {} it", if agents == 1 { "agent uses" } else { "agents use" }));
    }
    if data["lifts_policy"] == true {
        lines.push("agents get it from an administrator; that ends".into());
    }
    let names = |key: &str| -> Vec<&str> { data[key].as_array().into_iter().flatten().filter_map(Value::as_str).collect() };
    for (key, what) in [("turns_off", "is turned off too"), ("goes_on_without", "goes on without it")] {
        lines.extend(names(key).iter().map(|name| format!("{name} {what}")));
    }
    lines.iter().map(|line| format!("  {line}")).collect::<Vec<_>>().join("\n")
}

fn health(health: &PluginHealth) -> String {
    match health {
        PluginHealth::Off => "off".into(),
        PluginHealth::Preparing => "being prepared".into(),
        PluginHealth::Starting => "starting".into(),
        PluginHealth::Ready => "ready".into(),
        PluginHealth::Restarting { detail, .. } => format!("restarting: {detail}"),
        PluginHealth::Failed { detail } => format!("failed: {detail}"),
        PluginHealth::Unmet { programs } => format!("needs {}", programs.join(", ")),
        PluginHealth::Waiting { plugin } => format!("waits for {plugin}"),
    }
}

pub fn plugin(args: PluginArgs) -> Result<()> {
    let client = Client { config: super::config_resolve::resolve(args.config)? };
    tokio::runtime::Runtime::new()?.block_on(run(client, args.command))
}

async fn run(client: Client, command: PluginSubcommand) -> Result<()> {
    match command {
        PluginSubcommand::List => {
            let (plugins, running): (Vec<PluginView>, bool) = client.ask_anyway(PluginCommand::List).await?;
            if plugins.is_empty() {
                println!("No plugins installed.");
                return Ok(());
            }
            println!("{:<24} {:<10} {:<8} STATE", "ID", "VERSION", "AGENTS");
            for plugin in &plugins {
                let state = match running || !plugin.enabled {
                    true => health(&plugin.health),
                    false => "on, but Vizier isn't running".into(),
                };
                let state = match &plugin.source {
                    PluginSource::Link { path } => format!("{state}, linked to {path}"),
                    _ => state,
                };
                println!("{:<24} {:<10} {:<8} {}", plugin.id, plugin.version, plugin.agents.len(), safe(&state));
            }
        }
        PluginSubcommand::Install(args) => {
            let command = match source(&args)? {
                Origin::Source(source) => PluginCommand::Start(StartInstall { source: Some(source), update: None }),
                Origin::Archive(path) => PluginCommand::StartArchive { path, update: None },
            };
            client.install(client.ask(command).await?, args.yes).await?;
        }
        PluginSubcommand::Update { id, yes } => {
            let start = PluginCommand::Start(StartInstall { source: None, update: Some(id) });
            client.install(client.ask(start).await?, yes).await?;
        }
        PluginSubcommand::Back { id } => {
            let plugin: PluginView = client.ask(PluginCommand::Back { id }).await?;
            println!("{} is at {} again.", plugin.name, plugin.version);
        }
        PluginSubcommand::On { id } => {
            let plugin: PluginView = client.ask(PluginCommand::Set { id, enabled: true, confirm: None }).await?;
            println!("{} is on.", plugin.name);
        }
        PluginSubcommand::Off { id, yes } => {
            let set = |confirm| PluginCommand::Set { id: id.clone(), enabled: false, confirm };
            if client.confirmed::<PluginView>(yes, set, true).await? {
                println!("{id} is off.");
            }
        }
        PluginSubcommand::Remove { id, yes } => {
            let remove = |confirm| PluginCommand::Remove { id: id.clone(), confirm };
            if client.confirmed::<Value>(yes, remove, false).await? {
                println!("{id} is removed.");
            }
        }
        PluginSubcommand::Logs { id } => {
            let part: OutputPart = client.ask(PluginCommand::Logs { id, after: 0 }).await?;
            print!("{}", safe(&part.text));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from(line: &[&str]) -> Result<Origin> {
        use clap::Parser;
        #[derive(Parser)]
        struct Cli {
            #[command(flatten)]
            args: InstallArgs,
        }
        source(&Cli::parse_from(std::iter::once(&"vizier").chain(line)).args)
    }

    #[test]
    fn a_source_is_told_by_how_it_looks() {
        let git = |url: &str, reference: Option<&str>| {
            Origin::Source(PluginSource::Git { url: url.into(), reference: reference.map(Into::into), subfolder: None, secret: None })
        };
        assert_eq!(from(&["https://example.com/a", "--ref", "v1"]).unwrap(), git("https://example.com/a", Some("v1")));
        assert_eq!(from(&["git@example.com:a/b.git"]).unwrap(), git("git@example.com:a/b.git", None));
        assert!(matches!(from(&["https://example.com/a.tar.gz?x=1"]), Ok(Origin::Source(PluginSource::Archive { .. }))));
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().to_str().unwrap();
        assert!(matches!(from(&[folder]), Ok(Origin::Source(PluginSource::Folder { .. }))));
        assert!(matches!(from(&[folder, "--link"]), Ok(Origin::Source(PluginSource::Link { .. }))));
        assert!(from(&["https://example.com/a", "--link"]).is_err());
        assert!(from(&[folder, "--ref", "v1"]).is_err());
        let archive = dir.path().join("a.zip");
        std::fs::write(&archive, "").unwrap();
        assert_eq!(from(&[archive.to_str().unwrap()]).unwrap(), Origin::Archive(archive));
        assert!(from(&["nothing-here"]).is_err());
    }

    #[test]
    fn a_plugin_cannot_draw_over_the_terminal() {
        assert_eq!(safe("a\x1b[2Jb\rc\n"), "a[2Jbc\n");
    }
}
