use std::{fs, num::NonZeroUsize, path::PathBuf};

use anyhow::{Result, bail};
use clap::{Args, ValueEnum};

use super::roles::NodeRoles;
use super::server::run_server;
use vizier_core::{
    config::{
        RunOverrides,
        storage::{ObjectsConfig, PostgresConfig, S3Config, StorageConfig},
    },
    server_role::{ServerRole, ServerRoleSet},
};

/// `filesystem` is intentionally not a valid value here. An operator
/// still passing `--storage filesystem` gets clap's own "invalid value" error rather than
/// silently falling back or crashing deep in startup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
#[clap(rename_all = "lowercase")]
pub(super) enum StorageKind {
    Sqlite,
    Postgres,
}

impl StorageKind {
    /// The backend to use: the config's own settings when it already names this kind (so a
    /// YAML `pool_size` or `url_env` survives `--storage postgres`), defaults otherwise.
    pub(super) fn resolve(self, current: &StorageConfig) -> StorageConfig {
        match (self, current) {
            (StorageKind::Postgres, StorageConfig::Postgres(_)) => current.clone(),
            (StorageKind::Postgres, _) => StorageConfig::Postgres(PostgresConfig::default()),
            (StorageKind::Sqlite, _) => StorageConfig::Sqlite,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
#[clap(rename_all = "lowercase")]
pub(super) enum ObjectsKind {
    Local,
    S3,
}

impl ObjectsKind {
    pub(super) fn resolve(self, current: &ObjectsConfig) -> ObjectsConfig {
        match (self, current) {
            (ObjectsKind::S3, ObjectsConfig::S3(_)) => current.clone(),
            (ObjectsKind::S3, _) => ObjectsConfig::S3(S3Config::default()),
            (ObjectsKind::Local, _) => ObjectsConfig::Local,
        }
    }
}

/// Parse `VIZIER_<NAME>` as a clap value for runs outside Docker (the entrypoint maps the same
/// variables to flags). A present invalid value is an error, never a silent fallback to the
/// embedded backend.
pub(super) fn env_value<T: ValueEnum>(name: &str) -> Result<Option<T>> {
    let Some(value) = std::env::var_os(name) else {
        return Ok(None);
    };
    let value = value
        .into_string()
        .map_err(|_| anyhow::anyhow!("{name} is not valid UTF-8"))?;
    T::from_str(value.trim(), true)
        .map(Some)
        .map_err(|_| anyhow::anyhow!("{name} has an invalid value"))
}

#[derive(Debug, Args, Clone)]
pub struct RunArgs {
    #[arg(
        short,
        long,
        value_name = "PATH",
        value_hint = clap::ValueHint::DirPath,
        help = "path to .vizier.yaml or .vizier/config.yaml (optional, uses defaults if omitted)"
    )]
    config: Option<std::path::PathBuf>,

    #[arg(
        short = 'd',
        long = "detached",
        help = "run the server detached in the background"
    )]
    detached: bool,

    /// Set on the background process `--detached` starts, which runs the server itself.
    #[arg(long, hide = true)]
    detached_child: bool,

    #[arg(
        long,
        value_name = "PORT",
        help = "HTTP server port (overrides config)"
    )]
    port: Option<u32>,

    #[arg(
        long,
        value_name = "PATH",
        value_hint = clap::ValueHint::DirPath,
        help = "workspace directory (overrides config and VIZIER_DATA_DIR)"
    )]
    workspace: Option<PathBuf>,

    #[arg(
        long,
        value_name = "PATH",
        value_hint = clap::ValueHint::DirPath,
        help = "alias of --workspace, friendlier name; wins over --workspace if both are set"
    )]
    data_dir: Option<PathBuf>,

    #[arg(
        long,
        value_name = "STORAGE",
        help = "database backend: sqlite (default, embedded) or postgres (URL from VIZIER_DATABASE_URL); env VIZIER_STORAGE"
    )]
    storage: Option<StorageKind>,

    #[arg(
        long,
        value_name = "OBJECTS",
        help = "file backend: local (default, the workspace) or s3 (VIZIER_S3_* variables); env VIZIER_OBJECTS"
    )]
    objects: Option<ObjectsKind>,

    #[arg(long, value_name = "N", help = "tokio worker thread count")]
    workers: Option<usize>,

    #[arg(long, value_name = "SECS", help = "websocket idle timeout in seconds")]
    ws_idle_timeout: Option<u64>,

    #[arg(
        long,
        value_name = "SECS",
        help = "maximum graceful shutdown drain time in seconds (default 30); env VIZIER_SHUTDOWN_GRACE"
    )]
    shutdown_grace: Option<u64>,

    #[arg(
        long,
        value_name = "BOOL",
        help = "refresh the model catalogue from models.dev when people use it (default true)"
    )]
    catalogue_refresh: Option<bool>,

    #[arg(
        long,
        value_name = "DURATION",
        help = "how long a catalogue check stays fresh, e.g. 24h"
    )]
    catalogue_ttl: Option<duration_string::DurationString>,

    #[arg(
        long,
        value_name = "URL",
        help = "the public address people reach this server at, e.g. https://vizier.example.com (kept for sign-in redirects and push notifications); env VIZIER_BASE_URL"
    )]
    base_url: Option<String>,

    #[arg(
        long,
        value_name = "MB",
        help = "the largest file people may upload, in MB (default 25; 0 for no limit); env VIZIER_MAX_UPLOAD_MB"
    )]
    max_upload_mb: Option<u64>,

    #[arg(
        long,
        value_name = "ROLE[,ROLE]",
        value_parser = parse_node_roles,
        help = "roles to run: all (default, one node on its own), master (gateway-http, gateway-grpc, channels, control and the bus: every role but the worker), bus (only the bus), or a comma list of gateway-http, gateway-grpc, worker, channels, control, bus; env VIZIER_ROLE"
    )]
    role: Option<NodeRoles>,

    #[arg(
        long,
        help = "start no plugin; agents that need a guard from one don't run meanwhile"
    )]
    no_plugins: bool,
}

/// `--role` as [`NodeRoles`]: `all`, `master`, `bus`, one role, or a comma list.
fn parse_node_roles(raw: &str) -> Result<NodeRoles, String> {
    raw.parse()
}

/// The roles this binary carries, from its `role-*` features. A role left out of the build is
/// refused with the flag to rebuild with, rather than starting a process that silently does less.
fn compiled_roles() -> NodeRoles {
    let mut roles = ServerRoleSet::none();
    #[cfg(feature = "role-gateway-http")]
    roles.insert(ServerRole::GatewayHttp);
    #[cfg(feature = "role-gateway-grpc")]
    roles.insert(ServerRole::GatewayGrpc);
    #[cfg(feature = "role-worker")]
    roles.insert(ServerRole::Worker);
    #[cfg(feature = "role-channels")]
    roles.insert(ServerRole::Channels);
    #[cfg(feature = "role-control")]
    roles.insert(ServerRole::Control);
    NodeRoles { engine: roles, bus: cfg!(feature = "role-bus") }
}

/// Refuses what this process cannot be: a role the binary was not built with, or one whose
/// sub-issue has not landed yet (#166–#170). `all` is today's single node and is accepted as
/// long as the build carries every engine role.
fn check_roles(requested: NodeRoles, compiled: NodeRoles) -> Result<NodeRoles> {
    if let Some(problem) = role_not_built(requested, compiled) {
        bail!("{}", problem.message);
    }
    if requested.engine.is_all() {
        return Ok(requested);
    }
    for role in requested.engine.iter() {
        if let Some(issue) = vizier_fleet::pending(role) {
            bail!("the {role} role is not implemented yet ({issue}); run with --role all");
        }
    }
    Ok(requested)
}

/// A requested role this binary was built without, as the refusal that names the flag to
/// rebuild with.
fn role_not_built(requested: NodeRoles, compiled: NodeRoles) -> Option<vizier_fleet::ConfigProblem> {
    let rebuild = |name: &str, feature: &str| {
        vizier_fleet::ConfigProblem::new(
            vizier_fleet::codes::ROLE_NOT_BUILT,
            format!("this build has no {name} role: rebuild with --no-default-features --features {feature}"),
        )
    };
    if let Some(missing) = requested.engine.iter().find(|role| !compiled.engine.contains(*role)) {
        return Some(rebuild(missing.as_str(), missing.feature()));
    }
    (requested.bus && !compiled.bus).then(|| rebuild("bus", "role-bus"))
}

/// `--role`, else `VIZIER_ROLE`, else every role. A present but invalid `VIZIER_ROLE` is an
/// error, never a silent fallback to the single-node default.
fn resolve_roles(flag: Option<NodeRoles>) -> Result<NodeRoles> {
    let requested = match flag {
        Some(roles) => roles,
        None => match std::env::var("VIZIER_ROLE") {
            Ok(raw) if !raw.trim().is_empty() => {
                raw.trim().parse::<NodeRoles>().map_err(|e| anyhow::anyhow!("VIZIER_ROLE: {e}"))?
            }
            _ => NodeRoles::all(),
        },
    };
    // A configuration refusal like the others: exit 2, so a supervisor does not restart it.
    if let Some(problem) = role_not_built(requested, compiled_roles()) {
        super::server::refuse(&[problem]);
    }
    check_roles(requested, compiled_roles())
}

const DEFAULT_SHUTDOWN_GRACE_SECS: u64 = 30;

fn shutdown_grace(cli: Option<u64>, env: Option<&str>) -> Result<std::time::Duration> {
    let seconds = match cli {
        Some(value) => value,
        None => match env {
            Some(value) => value
                .trim()
                .parse()
                .map_err(|_| anyhow::anyhow!("VIZIER_SHUTDOWN_GRACE must be a positive integer"))?,
            None => DEFAULT_SHUTDOWN_GRACE_SECS,
        },
    };
    if seconds == 0 {
        anyhow::bail!("shutdown grace must be at least 1 second");
    }
    Ok(std::time::Duration::from_secs(seconds))
}

/// `--base-url` wins over `VIZIER_BASE_URL`; an empty value of either is "not given", so the
/// seed config's `vizier.base_url` still applies. A malformed one is a startup error.
fn base_url(cli: Option<&str>, env: Option<&str>) -> Result<Option<String>> {
    let (source, raw) = match (cli, env) {
        (Some(v), _) if !v.trim().is_empty() => ("--base-url", v),
        (_, Some(v)) if !v.trim().is_empty() => ("VIZIER_BASE_URL", v),
        _ => return Ok(None),
    };
    vizier_core::config::base_url::normalize(raw).map_err(|e| anyhow::anyhow!("{source}: {e}"))
}

/// A reflection limit from the environment. An empty one is "not given", so the config file's
/// still applies; anything but a whole number of at least 1 is a startup error.
fn reflection_limit(name: &str, value: Option<&str>) -> Result<Option<NonZeroUsize>> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    value
        .parse()
        .map(Some)
        .map_err(|_| anyhow::anyhow!("{name}: '{value}' is not a whole number of at least 1"))
}

fn reflection_env(name: &str) -> Result<Option<NonZeroUsize>> {
    reflection_limit(name, std::env::var(name).ok().as_deref())
}

/// `--max-upload-mb` wins over `VIZIER_MAX_UPLOAD_MB`. An empty variable is "not given", so the
/// config file's limit still applies; one that is not a number is a startup error.
fn max_upload_mb(cli: Option<u64>, env: Option<&str>) -> Result<Option<u64>> {
    match (cli, env.map(str::trim).filter(|value| !value.is_empty())) {
        (Some(mb), _) => Ok(Some(mb)),
        (None, Some(value)) => value.parse().map(Some).map_err(|_| {
            anyhow::anyhow!("VIZIER_MAX_UPLOAD_MB: '{value}' is not a whole number of megabytes")
        }),
        (None, None) => Ok(None),
    }
}

pub fn run(args: RunArgs) -> Result<()> {
    let shutdown_grace = shutdown_grace(
        args.shutdown_grace,
        std::env::var("VIZIER_SHUTDOWN_GRACE").ok().as_deref(),
    )?;

    super::logo::print_logo();

    let mut config = super::config_resolve::resolve(args.config.clone())?;

    let workspace_override = args.data_dir.clone().or(args.workspace.clone());
    let storage = match args.storage {
        Some(kind) => Some(kind),
        None => env_value("VIZIER_STORAGE")?,
    };
    let objects = match args.objects {
        Some(kind) => Some(kind),
        None => env_value("VIZIER_OBJECTS")?,
    };
    let overrides = RunOverrides {
        workspace: workspace_override,
        port: args.port,
        storage: storage.map(|kind| kind.resolve(&config.storage)),
        objects: objects.map(|kind| kind.resolve(&config.objects)),
        workers: args.workers,
        ws_idle_timeout: args.ws_idle_timeout,
        // The env vars work outside Docker too (the entrypoint maps them to these flags).
        catalogue_refresh: args.catalogue_refresh.or_else(|| {
            std::env::var("VIZIER_CATALOGUE_REFRESH")
                .ok()
                .and_then(|v| v.trim().to_ascii_lowercase().parse().ok())
        }),
        catalogue_ttl: args.catalogue_ttl.or_else(|| {
            std::env::var("VIZIER_CATALOGUE_TTL")
                .ok()
                .and_then(|v| v.trim().parse().ok())
        }),
        trusted_proxies: None,
        base_url: base_url(args.base_url.as_deref(), std::env::var("VIZIER_BASE_URL").ok().as_deref())?,
        reflection_max_per_agent: reflection_env("VIZIER_REFLECTION_MAX_PER_AGENT")?,
        reflection_max_per_node: reflection_env("VIZIER_REFLECTION_MAX_PER_NODE")?,
        max_upload_mb: max_upload_mb(
            args.max_upload_mb,
            std::env::var("VIZIER_MAX_UPLOAD_MB").ok().as_deref(),
        )?,
    };
    config.apply_overrides(&overrides);
    if args.no_plugins {
        config.plugins.enabled = false;
    }

    // Before anything is started: a role this process cannot be is a startup error, not a
    // server that comes up doing less than it was asked to.
    let roles = resolve_roles(args.role)?;
    tracing::info!(roles = %roles, "starting vizier");
    let kinds = super::bus::BusKinds::builtin().names();
    let input = vizier_fleet::ValidateInput {
        // Presence only: the values stay here.
        env: vizier_fleet::EnvView {
            encryption_key: std::env::var("VIZIER_ENCRYPTION_KEY").is_ok_and(|v| !v.trim().is_empty()),
            encryption_key_file: std::env::var("VIZIER_ENCRYPTION_KEY_FILE").is_ok_and(|v| !v.trim().is_empty()),
            bus_token: std::env::var("VIZIER_BUS_TOKEN").is_ok_and(|v| !v.trim().is_empty()),
            bus_token_file: std::env::var("VIZIER_BUS_TOKEN_FILE").is_ok_and(|v| !v.trim().is_empty()),
        },
        known_bus_kinds: &kinds,
        serves_bus: roles.bus,
        // `--role` refuses all with the bus before this point.
        all_with_bus: false,
    };
    if let Err(problems) = vizier_fleet::validate(&config, roles.engine, &input) {
        super::server::refuse(&problems);
    }

    let workspace = PathBuf::from(&config.workspace);
    let config = config.clone();

    if args.detached && !args.detached_child {
        return detach(&workspace);
    }

    if let Err(err) = run_server(config, roles, shutdown_grace) {
        tracing::error!("server exited with error: {}", err);
        return Err(err);
    }

    Ok(())
}

/// Start this same command again in the background, its output going to
/// `<workspace>/.runtime/logs`, and return. No fork, so it is the same on Windows.
fn detach(workspace: &std::path::Path) -> Result<()> {
    use std::process::{Command, Stdio};

    let logs = workspace.join(".runtime").join("logs");
    fs::create_dir_all(&logs)?;
    // A file name: `:` is not allowed in one on Windows.
    let stamp = vizier_core::time::now().format("%Y-%m-%dT%H-%M-%S%.3f").to_string();
    let open = |ext: &str| {
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(logs.join(format!("{stamp}.{ext}")))
    };
    let stdout = open("out")?;
    let stderr = open("err")?;

    let mut command = Command::new(std::env::current_exe()?);
    command
        .args(std::env::args_os().skip(1))
        .arg("--detached-child")
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(stderr);

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // A session of its own, so closing the terminal does not hang it up.
        // SAFETY: setsid is async-signal-safe, which is all a pre_exec hook may call.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::{io::AsRawHandle, process::CommandExt};
        use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
        // Windows hands every inheritable handle to a child, the redirected ones aside. Ours
        // may be the read end's pipe (`vizier run -d | tee`), which would then stay open
        // until the server stops.
        for handle in [
            std::io::stdin().as_raw_handle(),
            std::io::stdout().as_raw_handle(),
            std::io::stderr().as_raw_handle(),
        ] {
            // SAFETY: a handle of this process, open for its lifetime; a null or invalid one
            // only makes the call fail, which leaves the handle as it was.
            unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
        }
        // No console, so closing the terminal does not end it, and no Ctrl+C from it.
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }

    let child = command.spawn()?;
    tracing::info!(
        pid = child.id(),
        logs = %logs.display(),
        "vizier is running in the background; stop it with `vizier shutdown`"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shutdown_grace_precedence_and_validation() {
        assert_eq!(
            shutdown_grace(Some(12), Some("7")).unwrap(),
            std::time::Duration::from_secs(12)
        );
        assert_eq!(
            shutdown_grace(None, Some("7")).unwrap(),
            std::time::Duration::from_secs(7)
        );
        assert_eq!(
            shutdown_grace(None, None).unwrap(),
            std::time::Duration::from_secs(DEFAULT_SHUTDOWN_GRACE_SECS)
        );
        assert!(shutdown_grace(Some(0), None).is_err());
        assert!(shutdown_grace(None, Some("not-a-number")).is_err());
    }

    #[test]
    fn learning_limit_from_the_environment_is_a_whole_number_of_at_least_one() {
        let name = "VIZIER_REFLECTION_MAX_PER_NODE";
        assert_eq!(reflection_limit(name, Some(" 25 ")).unwrap(), NonZeroUsize::new(25));
        assert_eq!(reflection_limit(name, None).unwrap(), None);
        assert_eq!(reflection_limit(name, Some("  ")).unwrap(), None);
        for wrong in ["0", "-2", "1.5", "many"] {
            let error = reflection_limit(name, Some(wrong)).unwrap_err().to_string();
            assert!(error.starts_with(name) && error.contains(wrong), "{error}");
        }
    }

    #[test]
    fn base_url_flag_wins_over_env_and_empty_is_not_given() {
        assert_eq!(base_url(Some("https://a.example/"), Some("https://b.example")).unwrap().as_deref(), Some("https://a.example"));
        assert_eq!(base_url(None, Some("https://b.example")).unwrap().as_deref(), Some("https://b.example"));
        assert_eq!(base_url(Some(""), Some("https://b.example")).unwrap().as_deref(), Some("https://b.example"));
        assert_eq!(base_url(None, Some("  ")).unwrap(), None);
        assert!(base_url(Some("not a url"), None).unwrap_err().to_string().starts_with("--base-url"));
    }

    fn engine(role: ServerRole) -> NodeRoles {
        NodeRoles { engine: ServerRoleSet::only(role), bus: false }
    }

    #[test]
    fn all_is_one_process_doing_everything_and_needs_no_sub_issue() {
        let every = NodeRoles { engine: ServerRoleSet::all(), bus: true };
        let roles = check_roles(NodeRoles::all(), every).unwrap();
        assert!(roles.is_single_node());
    }

    #[test]
    fn every_role_is_accepted_alone() {
        let every = NodeRoles { engine: ServerRoleSet::all(), bus: true };
        for role in ServerRole::ALL {
            let roles = check_roles(engine(role), every).unwrap();
            assert!(roles.engine.contains(role), "{}", role.as_str());
        }
        assert!(check_roles(parse_node_roles("bus").unwrap(), every).unwrap().bus);
        assert!(check_roles(parse_node_roles("master").unwrap(), every).is_ok());
    }

    #[test]
    fn a_role_the_build_lacks_says_how_to_rebuild() {
        let error = check_roles(engine(ServerRole::Channels), engine(ServerRole::Worker))
            .unwrap_err()
            .to_string();
        assert!(error.contains("role-channels"), "{error}");
        let no_bus = NodeRoles { engine: ServerRoleSet::all(), bus: false };
        for raw in ["bus", "master", "worker,bus"] {
            let error = check_roles(parse_node_roles(raw).unwrap(), no_bus).unwrap_err().to_string();
            assert!(error.contains("role-bus"), "{raw}: {error}");
        }
    }

    #[test]
    fn a_build_with_role_all_carries_every_role() {
        if cfg!(feature = "role-all") {
            let compiled = compiled_roles();
            assert!(compiled.engine.is_all() && compiled.bus);
        }
    }

    #[test]
    fn the_role_flag_takes_all_a_role_or_a_list() {
        assert_eq!(parse_node_roles("all").unwrap(), NodeRoles::all());
        assert_eq!(parse_node_roles("worker").unwrap(), engine(ServerRole::Worker));
        assert_eq!(
            parse_node_roles("worker, control").unwrap().engine,
            ServerRoleSet::only(ServerRole::Worker).with(ServerRole::Control)
        );
        assert!(parse_node_roles("gateway").is_err());
        assert!(parse_node_roles("all,bus").is_err());
    }

    #[test]
    fn the_upload_limit_comes_from_the_flag_then_the_environment() {
        assert_eq!(max_upload_mb(Some(0), Some("9")).unwrap(), Some(0));
        assert_eq!(max_upload_mb(None, Some(" 100 ")).unwrap(), Some(100));
        assert_eq!(max_upload_mb(None, Some("")).unwrap(), None);
        assert_eq!(max_upload_mb(None, None).unwrap(), None);
        for wrong in ["-1", "2.5", "25MB"] {
            assert!(max_upload_mb(None, Some(wrong)).unwrap_err().to_string().contains(wrong));
        }
    }
}
