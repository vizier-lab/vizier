//! Startup validation of a cluster node: one case per refusal, every problem at once, and no
//! credential in any message.

use vizier_core::config::VizierConfig;
use vizier_core::config::fleet::{FleetBusConfig, FleetBusServerConfig, FleetBusServerTlsConfig, FleetConfig, GrpcAuth};
use vizier_core::config::storage::{ObjectsConfig, PostgresConfig, S3Config, StorageConfig};
use vizier_core::server_role::{ServerRole, ServerRoleSet};
use vizier_core::storage::sql::SqlStore;
use vizier_fleet::{ConfigProblem, EnvView, ValidateInput, check_projects, codes, validate};

const KINDS: &[&str] = &["nats", "in-process", "vizier"];
const SENTINEL: &str = "S3CR3T-SENTINEL";

/// A config every role accepts: PostgreSQL, S3, a NATS bus, and a gRPC gateway that asks for
/// credentials.
fn good() -> VizierConfig {
    let mut config = VizierConfig::with_workspace(std::env::temp_dir());
    config.storage = StorageConfig::Postgres(PostgresConfig::default());
    config.objects = ObjectsConfig::S3(S3Config { bucket: "b".into(), region: "r".into(), ..Default::default() });
    config.fleet = Some(FleetConfig {
        bus: Some(FleetBusConfig {
            kind: "nats".into(),
            url: Some("nats://nats-1:4222,nats://nats-2:4222".into()),
            replicas: 3,
            tls: None,
        }),
        ..Default::default()
    });
    config
}

fn input() -> ValidateInput<'static> {
    ValidateInput {
        env: EnvView { encryption_key: true, ..Default::default() },
        known_bus_kinds: KINDS,
        ..Default::default()
    }
}

fn worker() -> ServerRoleSet {
    ServerRoleSet::only(ServerRole::Worker)
}

fn grpc() -> ServerRoleSet {
    ServerRoleSet::only(ServerRole::GatewayGrpc)
}

fn codes_of(result: Result<(), Vec<ConfigProblem>>) -> Vec<&'static str> {
    result.err().unwrap_or_default().iter().map(|p| p.code).collect()
}

fn only(result: Result<(), Vec<ConfigProblem>>, code: &str) -> ConfigProblem {
    let problems = result.expect_err("expected a refusal");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].code, code);
    problems[0].clone()
}

fn bus(config: &mut VizierConfig) -> &mut FleetBusConfig {
    config.fleet.as_mut().unwrap().bus.as_mut().unwrap()
}

#[test]
fn a_good_cluster_config_passes_for_every_role() {
    for role in ServerRole::ALL {
        assert_eq!(validate(&good(), ServerRoleSet::only(role), &input()), Ok(()), "{role}");
    }
}

#[test]
fn all_is_never_refused() {
    let bad = VizierConfig::with_workspace(std::env::temp_dir());
    let input = ValidateInput { env: EnvView::default(), known_bus_kinds: &[], apps_requested: true, ..Default::default() };
    assert_eq!(validate(&bad, ServerRoleSet::all(), &input), Ok(()));
}

#[test]
fn sqlite_is_refused() {
    let mut config = good();
    config.storage = StorageConfig::Sqlite;
    let p = only(validate(&config, worker(), &input()), codes::STORAGE_NOT_SHARED);
    assert_eq!(p.message, "storage: the worker role needs PostgreSQL; this config uses SQLite");
}

#[test]
fn local_blobs_are_refused() {
    let mut config = good();
    config.objects = ObjectsConfig::Local;
    let p = only(validate(&config, worker(), &input()), codes::BLOBS_NOT_SHARED);
    assert_eq!(p.message, "blobs: the worker role needs S3-compatible storage; this config uses local files");
}

#[test]
fn a_missing_bus_is_refused() {
    let mut config = good();
    config.fleet = None;
    only(validate(&config, worker(), &input()), codes::BUS_MISSING);

    let mut config = good();
    bus(&mut config).url = Some(" , ".into());
    let p = only(validate(&config, worker(), &input()), codes::BUS_MISSING);
    assert_eq!(p.message, "fleet.bus: a cluster role needs a bus; set fleet.bus.kind and fleet.bus.url");
}

#[test]
fn an_unknown_bus_kind_is_refused_naming_the_known_ones() {
    let mut config = good();
    bus(&mut config).kind = "kafka".into();
    let p = only(validate(&config, worker(), &input()), codes::BUS_KIND_UNKNOWN);
    assert_eq!(p.message, "fleet.bus.kind: \"kafka\" is not in this build (have: nats, in-process, vizier)");
}

#[test]
fn the_in_process_bus_is_refused() {
    let mut config = good();
    bus(&mut config).kind = "in-process".into();
    bus(&mut config).url = None;
    let p = only(validate(&config, worker(), &input()), codes::BUS_IN_PROCESS);
    assert_eq!(p.message, "fleet.bus.kind: in-process only works with --role all");
}

#[test]
fn the_encryption_key_must_come_from_the_environment() {
    let mut no_key = input();
    no_key.env = EnvView::default();
    only(validate(&good(), worker(), &no_key), codes::ENCRYPTION_KEY_MISSING);

    no_key.env.encryption_key_file = true;
    assert_eq!(validate(&good(), worker(), &no_key), Ok(()));
}

#[test]
fn apps_are_refused() {
    let mut with_apps = input();
    with_apps.apps_requested = true;
    let p = only(validate(&good(), worker(), &with_apps), codes::APPS_UNSUPPORTED);
    assert_eq!(p.message, "apps: agent apps are desktop-only");
}

#[test]
fn grpc_without_auth_needs_act_as_and_a_loopback_address() {
    let mut config = good();
    let grpc_config = &mut config.fleet.as_mut().unwrap().grpc;
    grpc_config.auth = GrpcAuth::None;
    grpc_config.listen = "127.0.0.1:50051".into();
    let p = only(validate(&config, grpc(), &input()), codes::GRPC_ACT_AS_MISSING);
    assert_eq!(p.message, "fleet.grpc.act_as: required when fleet.grpc.auth is none");

    let grpc_config = &mut config.fleet.as_mut().unwrap().grpc;
    grpc_config.act_as = Some("robot".into());
    grpc_config.listen = "0.0.0.0:50051".into();
    only(validate(&config, grpc(), &input()), codes::GRPC_OPEN_BIND);
    assert_eq!(validate(&config, worker(), &input()), Ok(()), "only the gRPC gateway reads it");

    config.fleet.as_mut().unwrap().grpc.allow_unauthenticated_network = true;
    assert_eq!(validate(&config, grpc(), &input()), Ok(()));
}

#[test]
fn every_problem_is_reported_together() {
    let mut config = VizierConfig::with_workspace(std::env::temp_dir());
    config.fleet = Some(FleetConfig::default());
    let grpc_config = &mut config.fleet.as_mut().unwrap().grpc;
    grpc_config.auth = GrpcAuth::None;
    let input = ValidateInput { env: EnvView::default(), known_bus_kinds: KINDS, apps_requested: true, ..Default::default() };
    let roles = grpc().with(ServerRole::Worker);
    assert_eq!(
        codes_of(validate(&config, roles, &input)),
        [
            codes::STORAGE_NOT_SHARED,
            codes::BLOBS_NOT_SHARED,
            codes::BUS_MISSING,
            codes::ENCRYPTION_KEY_MISSING,
            codes::APPS_UNSUPPORTED,
            codes::GRPC_ACT_AS_MISSING,
            codes::GRPC_OPEN_BIND,
        ]
    );
}

#[test]
fn the_codes_built_elsewhere_have_their_messages() {
    let p = ConfigProblem::bus_unreachable("timeout");
    assert_eq!((p.code, p.message.as_str()), (codes::BUS_UNREACHABLE, "fleet.bus.url: could not reach the bus within 10s (timeout)"));
    let p = ConfigProblem::bus_too_old("2.10.4");
    assert_eq!((p.code, p.message.as_str()), (codes::BUS_TOO_OLD, "fleet.bus: NATS server 2.10.4 is older than the required 2.11"));
}

#[test]
fn projects_in_the_database_are_refused() {
    let store = SqlStore::sqlite_in_memory().unwrap();
    assert_eq!(check_projects(&store).unwrap(), None);
    store
        .lock()
        .unwrap()
        .execute_batch(
            "CREATE TABLE project (id TEXT PRIMARY KEY, agent_id TEXT NOT NULL, removed_at INTEGER);
             INSERT INTO project VALUES ('p1', 'a', NULL), ('p2', 'b', NULL), ('p3', 'c', 7);",
        )
        .unwrap();
    let p = check_projects(&store).unwrap().expect("refused");
    assert_eq!(p.code, codes::PROJECTS_UNSUPPORTED);
    assert_eq!(p.message, "projects: projects are not supported in a cluster (2 agents use one)");
}

#[test]
fn no_message_carries_a_credential() {
    let secrets = [
        "VIZIER_NATS_PASSWORD",
        "VIZIER_NATS_TOKEN",
        "VIZIER_NATS_USER",
        "VIZIER_NATS_CREDS",
        "VIZIER_ENCRYPTION_KEY",
        "VIZIER_ENCRYPTION_KEY_FILE",
        "VIZIER_DATABASE_URL",
        "AWS_SECRET_ACCESS_KEY",
        "AWS_ACCESS_KEY_ID",
        "VIZIER_S3_SECRET_ACCESS_KEY",
        "VIZIER_S3_ACCESS_KEY_ID",
    ];
    for name in secrets {
        // SAFETY: every test of this file leaves these variables alone or sets the same value.
        unsafe { std::env::set_var(name, format!("{SENTINEL}-{name}")) };
    }

    // Everything that can go wrong at once, on every role set but `all`.
    let mut config = VizierConfig::with_workspace(std::env::temp_dir());
    config.storage = StorageConfig::Sqlite;
    config.fleet = Some(FleetConfig {
        bus: Some(FleetBusConfig { kind: "kafka".into(), url: None, replicas: 1, tls: None }),
        ..Default::default()
    });
    config.fleet.as_mut().unwrap().grpc.auth = GrpcAuth::None;
    let input = ValidateInput { env: EnvView::default(), known_bus_kinds: KINDS, apps_requested: true, ..Default::default() };

    let mut messages: Vec<String> = Vec::new();
    for role in ServerRole::ALL {
        messages.extend(validate(&config, ServerRoleSet::only(role), &input).unwrap_err().into_iter().map(|p| p.message));
    }
    messages.push(ConfigProblem::bus_unreachable("timeout").message);
    assert!(!messages.is_empty());
    for message in &messages {
        assert!(!message.contains(SENTINEL), "a credential leaked: {message}");
    }
}

// --- the vizier bus ------------------------------------------------------------------------

fn with_token() -> ValidateInput<'static> {
    let mut input = input();
    input.env.bus_token = true;
    input
}

fn serving() -> ValidateInput<'static> {
    ValidateInput { serves_bus: true, ..with_token() }
}

/// The master's roles: every role but the worker.
fn master() -> ServerRoleSet {
    ServerRoleSet::only(ServerRole::GatewayHttp)
        .with(ServerRole::GatewayGrpc)
        .with(ServerRole::Channels)
        .with(ServerRole::Control)
}

/// The bus served on loopback, which needs no TLS.
fn served_locally(config: &mut VizierConfig) {
    config.fleet.as_mut().unwrap().bus_server =
        Some(FleetBusServerConfig { listen: "127.0.0.1:7420".into(), ..Default::default() });
}

fn vizier_bus(config: &mut VizierConfig) {
    *bus(config) = FleetBusConfig { kind: "vizier".into(), url: Some("vizier://master:7420".into()), replicas: 3, tls: None };
}

#[test]
fn all_with_the_bus_is_refused() {
    let input = ValidateInput { all_with_bus: true, ..serving() };
    only(validate(&good(), ServerRoleSet::all(), &input), codes::BUS_ROLE_WITH_ALL);
}

#[test]
fn a_master_needs_no_bus_section_but_a_secret() {
    let mut config = good();
    config.fleet.as_mut().unwrap().bus = None;
    served_locally(&mut config);
    assert_eq!(validate(&config, master(), &serving()), Ok(()));
    let no_token = ValidateInput { serves_bus: true, ..input() };
    only(validate(&config, master(), &no_token), codes::BUS_TOKEN_MISSING);
    let both = ValidateInput { env: EnvView { bus_token_file: true, ..serving().env }, ..serving() };
    only(validate(&config, master(), &both), codes::BUS_TOKEN_AMBIGUOUS);
}

#[test]
fn every_role_and_the_bus_in_one_node_is_a_cluster_node() {
    let mut config = good();
    config.storage = StorageConfig::Sqlite;
    let codes = codes_of(validate(&config, ServerRoleSet::all(), &serving()));
    assert!(codes.contains(&codes::STORAGE_NOT_SHARED), "{codes:?}");
}

#[test]
fn a_node_serving_the_bus_may_only_name_the_vizier_kind() {
    let mut config = good();
    served_locally(&mut config);
    only(validate(&config, master(), &serving()), codes::BUS_KIND_WITH_LOCAL_BUS);
    vizier_bus(&mut config);
    assert_eq!(validate(&config, master(), &serving()), Ok(()));
}

#[test]
fn the_bus_is_not_served_in_the_clear_to_the_network() {
    let mut config = good();
    config.fleet.as_mut().unwrap().bus = None;
    let server = config.fleet.as_mut().unwrap().bus_server.get_or_insert_with(Default::default);
    assert_eq!(server.listen, "0.0.0.0:7420");
    only(validate(&config, master(), &serving()), codes::BUS_SERVER_OPEN_BIND);

    config.fleet.as_mut().unwrap().bus_server.as_mut().unwrap().allow_insecure_network = true;
    assert_eq!(validate(&config, master(), &serving()), Ok(()));

    let server = config.fleet.as_mut().unwrap().bus_server.as_mut().unwrap();
    server.allow_insecure_network = false;
    server.tls = Some(FleetBusServerTlsConfig { cert_file: Some("/etc/bus.pem".into()), key_file: None });
    only(validate(&config, master(), &serving()), codes::BUS_SERVER_TLS_INCOMPLETE);
    config.fleet.as_mut().unwrap().bus_server.as_mut().unwrap().tls.as_mut().unwrap().key_file = Some("/etc/key.pem".into());
    assert_eq!(validate(&config, master(), &serving()), Ok(()));
}

#[test]
fn a_bus_only_node_needs_no_storage_and_no_key() {
    let mut config = VizierConfig::with_workspace(std::env::temp_dir());
    config.fleet = Some(FleetConfig { bus_server: Some(FleetBusServerConfig { listen: "127.0.0.1:7420".into(), ..Default::default() }), ..Default::default() });
    let input = ValidateInput { env: EnvView { bus_token: true, ..Default::default() }, serves_bus: true, ..Default::default() };
    assert_eq!(validate(&config, ServerRoleSet::none(), &input), Ok(()));
}

#[test]
fn a_worker_on_the_vizier_bus_needs_the_secret_and_one_address() {
    let mut config = good();
    vizier_bus(&mut config);
    assert_eq!(validate(&config, worker(), &with_token()), Ok(()));
    only(validate(&config, worker(), &input()), codes::BUS_TOKEN_MISSING);
    bus(&mut config).url = Some("vizier://a:7420,vizier://b:7420".into());
    only(validate(&config, worker(), &with_token()), codes::BUS_URL_LIST);
}
