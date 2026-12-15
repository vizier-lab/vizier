use serde_json::json;

use super::*;
use crate::apps::manifest::{AppFunction, McpNeed, ModelNeed, Requires};

fn function(name: &str, calls: &[&str], script: &str) -> AppFunction {
    AppFunction {
        name: name.into(),
        description: "does a thing".into(),
        input_schema: json!({"type": "object", "properties": {}}),
        output_schema: None,
        script: script.into(),
        calls: calls.iter().map(|c| c.to_string()).collect(),
    }
}

/// An app that needs a built-in tool, an addon, an MCP server, a secret and vision, with one
/// function for each and one that runs another.
fn app() -> Manifest {
    Manifest {
        functions: vec![
            function("stamp", &["current_time", "app_query"], "current_time()"),
            function("search", &["brave_search_web"], "brave_search_web(query='x')"),
            function(
                "sync",
                &["calendar_list_events", "get_secret"],
                "calendar_list_events()\nget_secret(\"CAL_TOKEN\")",
            ),
            function("look", &["read_image_file"], "read_image_file(path='a')"),
            function("morning", &["sync", "stamp"], "sync()\nstamp()"),
            function("count", &["app_query", "len"], "len(app_query(sql='x'))"),
        ],
        requires: Requires {
            secrets: vec!["CAL_TOKEN".into()],
            mcp: vec![McpNeed {
                server: "calendar".into(),
                tools: vec!["list_events".into()],
            }],
            addons: vec![],
            model: ModelNeed { vision: true },
        },
        ..Manifest::draft()
    }
}

/// An agent that has everything the app needs.
fn full(id: &str) -> AgentFacts {
    let tools = [
        ("current_time", "time"),
        ("get_secret", "secrets"),
        ("read_image_file", "media"),
        ("brave_search_web", "brave_search"),
        ("calendar_list_events", "calendar"),
    ];
    AgentFacts {
        agent_id: id.into(),
        tools: Some(
            tools
                .iter()
                .map(|(name, category)| (name.to_string(), category.to_string()))
                .collect(),
        ),
        addons: ["brave_search".to_string()].into(),
        servers: ["calendar".to_string()].into(),
        secrets: ["CAL_TOKEN".to_string()].into(),
        vision: Some(true),
    }
}

const ALL: &[&str] = &[
    "addon:brave_search",
    "mcp:calendar",
    "model:vision",
    "secret:CAL_TOKEN",
    "tools:media",
    "tools:secrets",
    "tools:time",
];

/// One agent of the matrix: how it differs from the full one, what it then misses and which
/// functions that turns off.
struct Case {
    name: &'static str,
    change: fn(&mut AgentFacts),
    missing: &'static [&'static str],
    off: &'static [&'static str],
}

fn drop_tool(agent: &mut AgentFacts, name: &str) {
    agent.tools.as_mut().unwrap().remove(name);
}

const MATRIX: &[Case] = &[
    Case {
        name: "everything",
        change: |_| {},
        missing: &[],
        off: &[],
    },
    Case {
        name: "no secret",
        change: |a| a.secrets.clear(),
        missing: &["secret:CAL_TOKEN"],
        off: &["morning", "sync"],
    },
    Case {
        name: "another secret only",
        change: |a| a.secrets = ["CAL_TOKEN_2".to_string()].into(),
        missing: &["secret:CAL_TOKEN"],
        off: &["morning", "sync"],
    },
    Case {
        name: "no calendar server",
        change: |a| {
            a.servers.clear();
            drop_tool(a, "calendar_list_events");
        },
        missing: &["mcp:calendar"],
        off: &["morning", "sync"],
    },
    Case {
        name: "a server without the tool",
        change: |a| drop_tool(a, "calendar_list_events"),
        missing: &["mcp:calendar"],
        off: &["morning", "sync"],
    },
    Case {
        name: "no search addon",
        change: |a| {
            a.addons.clear();
            drop_tool(a, "brave_search_web");
        },
        missing: &["addon:brave_search"],
        off: &["search"],
    },
    Case {
        name: "no time tools",
        change: |a| drop_tool(a, "current_time"),
        missing: &["tools:time"],
        off: &["morning", "stamp"],
    },
    Case {
        name: "no image tool",
        change: |a| drop_tool(a, "read_image_file"),
        missing: &["tools:media"],
        off: &["look"],
    },
    Case {
        name: "a model that cannot see",
        change: |a| a.vision = Some(false),
        missing: &["model:vision"],
        off: &["look"],
    },
    Case {
        name: "a model nothing is known about",
        change: |a| a.vision = None,
        missing: &[],
        off: &[],
    },
    Case {
        name: "nothing at all",
        change: |a| {
            *a = AgentFacts {
                agent_id: a.agent_id.clone(),
                tools: Some(Default::default()),
                vision: Some(false),
                ..Default::default()
            }
        },
        missing: ALL,
        off: &["look", "morning", "search", "stamp", "sync"],
    },
    Case {
        name: "not running",
        change: |a| a.tools = None,
        // What is stored can still be read; what only a running agent can say cannot.
        missing: &[
            "addon:brave_search",
            "mcp:calendar",
            "tools:media",
            "tools:secrets",
            "tools:time",
        ],
        off: &["look", "morning", "search", "stamp", "sync"],
    },
    Case {
        name: "secret and search missing",
        change: |a| {
            a.secrets.clear();
            a.addons.clear();
            drop_tool(a, "brave_search_web");
        },
        missing: &["addon:brave_search", "secret:CAL_TOKEN"],
        off: &["morning", "search", "sync"],
    },
];

#[test]
fn every_agent_misses_exactly_what_it_lacks() {
    let manifest = app();
    let reference = full("reference");
    for case in MATRIX {
        let mut agent = full("agent");
        (case.change)(&mut agent);
        let names = Names::of(["brave_search".to_string()], [&reference, &agent]);
        let report = check(&manifest, &agent, &names);

        let missing: Vec<&str> = report.gaps.iter().map(|g| g.requirement.as_str()).collect();
        let mut expected = case.missing.to_vec();
        expected.sort();
        let mut found = missing.clone();
        found.sort();
        assert_eq!(found, expected, "{}", case.name);
        assert_eq!(report.ready, case.missing.is_empty(), "{}", case.name);
        assert_eq!(report.functions_off(), case.off, "{}", case.name);

        // Met and missing between them are every requirement, once.
        let mut every: Vec<&str> = report.met.iter().map(String::as_str).chain(missing).collect();
        every.sort();
        assert_eq!(every, ALL, "{}", case.name);
        assert!(report.unavailable("count").is_none(), "{}", case.name);
    }
}

#[test]
fn a_gap_says_where_to_set_it_up() {
    let mut agent = full("quill");
    agent.secrets.clear();
    agent.servers.clear();
    agent.vision = Some(false);
    drop_tool(&mut agent, "current_time");
    let names = Names::of(["brave_search".to_string()], [&full("reference")]);
    let report = check(&app(), &agent, &names);
    let fix = |requirement: &str| {
        let gap = report
            .gaps
            .iter()
            .find(|g| g.requirement == requirement)
            .unwrap_or_else(|| panic!("no gap for {requirement}"));
        assert_eq!(gap.fix.agent_id, "quill");
        (gap.fix.kind, gap.reason.clone())
    };
    assert_eq!(fix("secret:CAL_TOKEN"), (FixKind::Secrets, "secret CAL_TOKEN not set".into()));
    assert_eq!(fix("mcp:calendar").0, FixKind::Integrations);
    assert_eq!(fix("model:vision").0, FixKind::Model);
    assert_eq!(fix("tools:time"), (FixKind::Model, "does not offer current_time".into()));
}

#[test]
fn a_tool_nobody_has_is_still_named_by_its_source() {
    let manifest = Manifest {
        functions: vec![
            function("a", &["brave_search_news"], ""),
            function("b", &["tracker_open_issues"], ""),
            function("c", &["my_helper"], ""),
        ],
        requires: Requires {
            mcp: vec![McpNeed {
                server: "tracker".into(),
                tools: vec![],
            }],
            ..Default::default()
        },
        ..Manifest::draft()
    };
    let nobody = AgentFacts {
        tools: Some(Default::default()),
        ..Default::default()
    };
    let names = Names::of(["brave_search".to_string()], [&nobody]);
    let keys: Vec<String> = needs(&manifest, &names).keys().map(Requirement::key).collect();
    assert_eq!(keys, ["tool:my_helper", "addon:brave_search", "mcp:tracker"]);
}

#[test]
fn an_app_with_no_functions_needs_only_what_it_declares() {
    let agent = AgentFacts::default();
    let report = check(&Manifest::draft(), &agent, &Names::default());
    assert!(report.ready, "{report:?}");
    assert!(report.met.is_empty());
}

/// An app sees what its agent can use, so neither an addon nor a server turned off for the install.
#[tokio::test]
async fn install_integrations_decide_what_an_app_finds() {
    use crate::{
        access::Caller,
        config::VizierConfig,
        integrations::{
            install::{NewServer, ServerPatch, create_server, set_kind_on, update_server},
            service::{Actor, NewIntegration, create, set_connection},
        },
        storage::agent::AgentStorage,
    };
    const ROOT: Actor<'static> = Actor::Person(Caller { user_id: "root", is_system: true, permissions: &[] });

    let dir = tempfile::tempdir().unwrap();
    let config = VizierConfig { workspace: dir.path().to_string_lossy().to_string(), ..Default::default() };
    let deps = VizierDependencies::new(config).await.unwrap();
    let agent = crate::tests_support::agent_config("a");
    deps.storage.create_agent("a", &agent).await.unwrap();
    let http = NewIntegration { kind: "http".into(), name: "HTTP".into(), settings: json!({}), enabled: true };
    create(&deps, &ROOT, "a", &agent, http).await.unwrap();
    let calendar = NewServer {
        name: "calendar".into(),
        description: String::new(),
        settings: json!({"transport": "http", "uri": "http://127.0.0.1:9/mcp"}),
        enabled: true,
    };
    let server = create_server(&deps, &ROOT, calendar).await.unwrap();
    set_connection(&deps, &ROOT, "a", &agent, &server.id, true).await.unwrap();

    let found = || async {
        let facts = facts(&deps, "a").await;
        (facts.addons.contains("http"), facts.servers.contains("calendar"))
    };
    assert_eq!(found().await, (true, true));
    set_kind_on(&deps, &ROOT, "http", false).await.unwrap();
    assert_eq!(found().await, (false, true));
    let off = ServerPatch { enabled: Some(false), ..Default::default() };
    update_server(&deps, &ROOT, &server.id, off).await.unwrap();
    assert_eq!(found().await, (false, false));
}
