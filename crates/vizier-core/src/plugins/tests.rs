//! The host with a real program: installed, started, stopped and started again.

use std::{collections::BTreeMap, path::PathBuf, sync::Arc, time::Duration};

use serde_json::{Map, Value, json};

use super::{
    fetch::PluginSource,
    host::Running,
    link::{Inbound, LinkError, Nothing, PluginLink, Refusal, local::LocalLink},
    output::Output,
    test_plugin::{command, package},
};
use crate::{
    config::VizierConfig,
    dependencies::VizierDependencies,
    schema::plugin::{InstallState, PluginHealth, PluginInstall, PluginLimits},
    storage::plugin::{PluginChange, PluginStorage},
};

const TIME: Duration = Duration::from_secs(20);

fn object(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap()
}

/// Ask `check` again until it is true.
async fn until(what: &str, mut check: impl AsyncFnMut() -> bool) {
    let waiting = async {
        while !check().await {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::time::timeout(TIME, waiting).await.unwrap_or_else(|_| panic!("it never happened: {what}"));
}

async fn link(dir: &std::path::Path, output: &Output) -> LocalLink {
    package(dir, "test", "1.0.0", "tools: {}\n", &dir.join("started"));
    LocalLink::start(&command(), dir, &BTreeMap::new(), output.clone(), Arc::new(Nothing)).await.unwrap()
}

#[tokio::test]
async fn a_program_gets_who_a_request_is_for_and_answers_viziers_own() {
    let dir = tempfile::tempdir().unwrap();
    let output = Output::new(100_000);
    let link = link(dir.path(), &output).await;
    let names: Vec<_> = link.tools(TIME).await.unwrap().into_iter().map(|t| t.name).collect();
    assert_eq!(names, ["echo", "sleep", "crash", "flood", "fail", "cancelled"]);

    let meta = json!({ "agent": { "id": "talos" }, "settings": { "key": "k" } });
    let answer = link.call_tool("echo", object(json!({ "text": "hi" })), meta.clone(), TIME).await.unwrap();
    assert_eq!((&answer.value["text"], &answer.value["vizier"]), (&json!("hi"), &meta));
    let answer = link.ask("vizier/echo", json!({ "at": "reply" }), meta.clone(), TIME).await.unwrap();
    assert_eq!((&answer["asked"]["at"], &answer["asked"]["_meta"]["vizier"]), (&json!("reply"), &meta));

    let failed = link.call_tool("fail", Map::new(), json!({}), TIME).await;
    assert_eq!(failed.unwrap_err(), LinkError::Answered { message: "it went wrong".into(), data: None });
    assert!(matches!(link.ask("vizier/nothing", json!({}), json!({}), TIME).await, Err(LinkError::Answered { .. })));
}

#[tokio::test]
async fn a_call_nobody_waits_for_is_cancelled_and_a_late_one_ends() {
    let dir = tempfile::tempdir().unwrap();
    let link = link(dir.path(), &Output::new(1000)).await;
    let long = || link.call_tool("sleep", object(json!({ "seconds": 30 })), json!({}), TIME);
    assert!(tokio::time::timeout(Duration::from_millis(100), long()).await.is_err());
    let late = link.call_tool("sleep", object(json!({ "seconds": 30 })), json!({}), Duration::from_millis(100)).await;
    assert_eq!(late.unwrap_err(), LinkError::TooLate);
    until("the plugin hears of both", async || {
        link.call_tool("cancelled", Map::new(), json!({}), TIME).await.unwrap().value == json!("2")
    })
    .await;
}

#[tokio::test]
async fn a_flood_of_output_is_not_kept_and_a_crash_is_noticed() {
    let dir = tempfile::tempdir().unwrap();
    let output = Output::new(100_000);
    let link = link(dir.path(), &output).await;
    link.call_tool("flood", Map::new(), json!({}), TIME).await.unwrap();
    assert!(output.snapshot().1.len() <= 100_000);
    let (crash, why) = tokio::join!(link.call_tool("crash", Map::new(), json!({}), TIME), link.closed());
    assert!(matches!(crash, Err(LinkError::Closed(_))), "{crash:?}");
    assert_eq!(why, "it ended with code 7");
}

#[tokio::test]
async fn a_program_that_is_no_plugin_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let start = async |words: &[&str]| {
        let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
        LocalLink::start(&words, dir.path(), &BTreeMap::new(), Output::new(1000), Arc::new(Nothing)).await.err().unwrap()
    };
    assert!(start(&["no-such-program-here"]).await.contains("can't be started"));
    if cfg!(unix) {
        assert_eq!(start(&["sh", "-c", "exit 4"]).await, "it ended with code 4");
    }
}

/// What a plugin asks of Vizier while a request to it runs.
#[cfg(unix)]
#[tokio::test]
async fn a_plugin_can_ask_vizier() {
    struct Answers;
    #[async_trait::async_trait]
    impl Inbound for Answers {
        async fn asked(&self, method: &str, params: Value) -> Result<Value, Refusal> {
            match method {
                "vizier/tools.call" => Ok(json!({ "heard": params["call"] })),
                _ => Err(Refusal::new("not_declared", "no")),
            }
        }
    }
    // Asks once for something allowed and once for something that isn't, and prints the answers.
    let script = r#"read -r a; echo '{"jsonrpc":"2.0","id":0,"result":{"protocolVersion":"2025-06-18","capabilities":{},"serverInfo":{"name":"t","version":"1"}}}'
read -r b
echo '{"jsonrpc":"2.0","id":"x1","method":"vizier/tools.call","params":{"call":"c_1"}}'; read -r c; echo "$c" >&2
echo '{"jsonrpc":"2.0","id":"x2","method":"vizier/model.ask","params":{}}'; read -r d; echo "$d" >&2
read -r e"#;
    let dir = tempfile::tempdir().unwrap();
    let output = Output::new(10_000);
    let words = ["sh", "-c", script].map(str::to_string);
    let _link = LocalLink::start(&words, dir.path(), &BTreeMap::new(), output.clone(), Arc::new(Answers)).await.unwrap();
    until("both answers come", async || output.snapshot().1.lines().count() >= 2).await;
    let text = output.snapshot().1;
    assert!(text.contains(r#""heard":"c_1""#) && text.contains(r#""kind":"not_declared""#), "{text}");
}

struct Bench {
    deps: VizierDependencies,
    dir: tempfile::TempDir,
    host: tokio::task::JoinHandle<()>,
}

impl Drop for Bench {
    fn drop(&mut self) {
        self.host.abort();
    }
}

impl Bench {
    async fn start() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let config = VizierConfig { workspace: dir.path().join("w").to_string_lossy().into_owned(), ..Default::default() };
        let deps = VizierDependencies::new(config).await.unwrap();
        let running = deps.clone();
        let host = tokio::spawn(async move { super::host::run(running, "local".into(), true).await.unwrap() });
        Self { deps, dir, host }
    }

    fn mark(&self) -> PathBuf {
        self.dir.path().join("started")
    }

    fn starts(&self) -> usize {
        std::fs::read_to_string(self.mark()).unwrap_or_default().lines().count()
    }

    fn package(&self, version: &str, more: &str) -> PluginSource {
        let path = self.dir.path().join(format!("package-{version}"));
        package(&path, "test", version, more, &self.mark());
        PluginSource::Folder { path: path.to_string_lossy().into_owned() }
    }

    /// Bring `source` as far as it gets without a person.
    async fn fetch(&self, source: PluginSource, update: bool) -> PluginInstall {
        let install = PluginInstall {
            id: uuid::Uuid::new_v4().to_string(),
            plugin_id: update.then(|| "test".into()),
            is_update: update,
            source,
            fingerprint: None,
            commit: None,
            state: InstallState::Fetching,
            problem: None,
            review: None,
            settings: BTreeMap::new(),
            limits: PluginLimits::default(),
            for_install: None,
            started_by: "root".into(),
            approved_by: None,
            node: None,
            updated_at: crate::time::now(),
        };
        self.deps.storage.save_install(&install).await.unwrap();
        self.deps.plugins.wake();
        self.settled(&install.id).await
    }

    async fn settled(&self, id: &str) -> PluginInstall {
        let mut last = None;
        until("the install settles", async || {
            last = self.deps.storage.get_install(id).await.unwrap();
            last.as_ref().is_some_and(|i| !i.state.is_running())
        })
        .await;
        last.unwrap()
    }

    async fn approve(&self, mut install: PluginInstall) -> PluginInstall {
        assert_eq!(install.state, InstallState::Review, "{:?}", install.problem);
        install.state = InstallState::Building;
        install.approved_by = Some("root".into());
        assert!(self.deps.storage.move_install(&install, InstallState::Review).await.unwrap());
        self.deps.plugins.wake();
        self.settled(&install.id).await
    }

    async fn install(&self, source: PluginSource, update: bool) -> PluginInstall {
        let install = self.fetch(source, update).await;
        self.approve(install).await
    }

    /// The version `version` of the plugin, once it is ready.
    async fn ready(&self, version: &str) -> Arc<Running> {
        let mut found = None;
        until("the plugin is ready", async || {
            found = self.deps.plugins.get("test").filter(|p| {
                p.plugin.current.manifest.version.to_string() == version && p.health().is_ready()
            });
            found.is_some()
        })
        .await;
        found.unwrap()
    }

    async fn change(&self, change: PluginChange) {
        let event = crate::schema::InstallEventDraft::new("root", crate::schema::InstallAction::Edited);
        assert!(self.deps.storage.change_plugin("test", &change, &event).await.unwrap());
        self.deps.plugins.wake();
    }
}

async fn echo(running: &Running, agent: &str, settings: Value) -> Value {
    let settings = running.settings_for(&settings);
    let runner = running.runner(agent, &settings).unwrap();
    runner.call_tool("echo", Map::new(), json!({ "settings": settings }), TIME).await.unwrap().value
}

#[tokio::test]
async fn nothing_runs_before_approval_and_the_same_files_run_after() {
    let bench = Bench::start().await;
    let install = bench.fetch(bench.package("1.0.0", "tools: {}\n"), false).await;
    assert_eq!((install.state, install.plugin_id.as_deref()), (InstallState::Review, Some("test")), "{:?}", install.problem);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(bench.starts(), 0, "it ran before anybody approved it");

    // What its author changes now is not what was approved.
    std::fs::write(bench.dir.path().join("package-1.0.0/vizier-plugin.yaml"), "broken").unwrap();
    let install = bench.approve(install).await;
    assert_eq!(install.state, InstallState::Ready, "{:?}", install.problem);
    let running = bench.ready("1.0.0").await;
    assert_eq!(bench.starts(), 2, "once to see that it answers, once to stay");
    echo(&running, "talos", json!({})).await;
}

#[tokio::test]
async fn a_plugin_that_stops_is_started_again_and_one_turned_off_ends() {
    let bench = Bench::start().await;
    bench.install(bench.package("1.0.0", "tools: {}\n"), false).await;
    let running = bench.ready("1.0.0").await;
    let runner = running.runner("talos", &Map::new()).unwrap();
    assert!(runner.call_tool("crash", Map::new(), json!({}), TIME).await.is_err());
    until("it is noticed", async || matches!(running.health(), PluginHealth::Restarting { failures: 1, .. })).await;
    assert_eq!(runner.tools().len(), 6, "its tools stay meanwhile");
    // Waits for it rather than failing.
    echo(&running, "talos", json!({})).await;

    bench.change(PluginChange { enabled: Some(false), ..Default::default() }).await;
    until("it is off", async || bench.deps.plugins.get("test").is_none()).await;
    until("its program ended", async || matches!(runner.link().await, Err(LinkError::Closed(_)))).await;
}

#[tokio::test]
async fn an_update_takes_over_and_one_that_does_not_start_leaves_the_old_one() {
    let bench = Bench::start().await;
    bench.install(bench.package("1.0.0", "tools: {}\n"), false).await;
    let old = bench.ready("1.0.0").await;

    let broken = bench.install(bench.package("1.1.0", "tools: { only: [nothing] }\n"), true).await;
    assert_eq!(broken.problem.unwrap().code, "start_failed");
    echo(&old, "talos", json!({})).await;
    let same = bench.fetch(bench.package("1.0.0", "tools: {}\n"), true).await;
    assert_eq!(same.problem.unwrap().code, "up_to_date");
    let again = bench.fetch(bench.package("1.2.0", "tools: {}\n"), false).await;
    assert_eq!(again.problem.unwrap().code, "id_taken");

    let done = bench.install(bench.package("1.2.0", "tools: {}\n"), true).await;
    assert_eq!(done.state, InstallState::Ready, "{:?}", done.problem);
    bench.ready("1.2.0").await;
    // What an agent began with the old version goes on.
    echo(&old, "talos", json!({})).await;
    let stored = bench.deps.storage.get_plugin("test").await.unwrap().unwrap();
    assert_eq!(stored.previous.unwrap().manifest.version.to_string(), "1.0.0");
}

#[tokio::test]
async fn programs_are_shared_or_one_for_each_agent_or_set_of_settings() {
    let shared = "tools: {}\nsettings: [{ key: unit, label: Unit, type: string, default: metric }]\n";
    let bench = Bench::start().await;
    bench.install(bench.package("1.0.0", shared), false).await;
    let running = bench.ready("1.0.0").await;
    let (a, b) = (echo(&running, "a", json!({})).await, echo(&running, "b", json!({ "unit": "imperial" })).await);
    assert_eq!(a["process"], b["process"]);
    assert_eq!((&a["vizier"]["settings"]["unit"], &b["vizier"]["settings"]["unit"]), (&json!("metric"), &json!("imperial")));

    let by_env = format!("run: {{ command: $COMMAND, settings: env }}\n{shared}");
    bench.install(bench.package("2.0.0", &by_env), true).await;
    let running = bench.ready("2.0.0").await;
    let runner = |unit: &str| running.runner("a", &running.settings_for(&json!({ "unit": unit }))).unwrap();
    let (metric, imperial, same) = (runner("metric"), runner("imperial"), runner("metric"));
    assert!(Arc::ptr_eq(&metric, &same) && !Arc::ptr_eq(&metric, &imperial));
    let env = imperial.call_tool("echo", Map::new(), json!({}), TIME).await.unwrap().value;
    assert_eq!(env["env"]["VIZIER_SETTING_UNIT"], "imperial");
    // Nobody uses it any more.
    drop(imperial);
    drop(runner("metric"));

    let each = "run: { command: $COMMAND, isolation: agent }\ntools: {}\n";
    bench.install(bench.package("3.0.0", each), true).await;
    let running = bench.ready("3.0.0").await;
    let (a, b) = (echo(&running, "a", json!({})).await, echo(&running, "b", json!({})).await);
    assert_ne!(a["process"], b["process"]);
}

#[tokio::test]
async fn a_linked_folder_is_run_in_place_and_again_when_it_changes() {
    let bench = Bench::start().await;
    let PluginSource::Folder { path } = bench.package("1.0.0", "tools: {}\n") else { unreachable!() };
    let dir = PathBuf::from(&path);
    let done = bench.install(PluginSource::Link { path }, false).await;
    assert_eq!(done.state, InstallState::Ready, "{:?}", done.problem);
    let first = bench.ready("1.0.0").await;
    assert_eq!(first.dir(), Some(dir.clone()));
    let starts = bench.starts();

    package(&dir, "test", "1.1.0", "tools: { hidden: [fail] }\n", &bench.mark());
    let second = bench.ready("1.1.0").await;
    assert!(second.manifest().tools.as_ref().unwrap().hidden.contains("fail"));
    until("it runs again", async || bench.starts() > starts).await;

    std::fs::write(dir.join("vizier-plugin.yaml"), "manifest: 1\nid: test\nname: ''\n").unwrap();
    until("the mistake is named", async || {
        matches!(bench.deps.plugins.get("test").map(|p| p.health()), Some(PluginHealth::Failed { .. }))
    })
    .await;
    package(&dir, "test", "1.2.0", "tools: {}\n", &bench.mark());
    let third = bench.ready("1.2.0").await;
    echo(&third, "talos", json!({})).await;
}
