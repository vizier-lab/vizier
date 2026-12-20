use std::collections::BTreeMap;

use super::*;
use crate::{
    access::{AgentAction, allows},
    auth::AuthMethod,
    config::VizierConfig,
    dependencies::VizierDependencies,
    schema::{
        Artifact, ArtifactEvent, ArtifactEventAction, ArtifactKind, OverlapPolicy, Preset,
        Requester, SessionHistoryContent, Share, Task, TaskSchedule, Trigger, VizierChannelId,
        VizierRequest, VizierRequestContent, VizierSession, VizierSessionDetail,
    },
    storage::{
        agent::AgentStorage, artifact::ArtifactStorage, session::SessionStorage, sql::params,
        task::TaskStorage, trigger::TriggerStorage, user::UserStorage,
    },
    tests_support::agent_config,
};

const PEOPLE: [&str; 6] = ["alice", "chat", "collab", "full", "stranger", "root"];

struct Setup {
    deps: VizierDependencies,
    services: Services,
    people: BTreeMap<&'static str, String>,
    _dir: tempfile::TempDir,
}

impl Setup {
    /// `pele`, owned by alice and shared with three people at three levels, and `other`, which
    /// nobody here can open but root.
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let config =
            VizierConfig { workspace: dir.path().to_string_lossy().to_string(), ..Default::default() };
        let deps = VizierDependencies::new(config).await.unwrap();
        let storage = &deps.storage;
        let mut people = BTreeMap::new();
        for name in PEOPLE {
            let role =
                storage.create_role(name, vec![], name == "root").await.unwrap().role_id;
            people.insert(name, storage.create_user(name, "", &role).await.unwrap().user_id);
        }

        let mut pele = agent_config("Pele");
        pele.owner_id = Some(people["alice"].clone());
        pele.shared_to = vec![
            Share::new(&people["chat"], Preset::Chat),
            Share::new(&people["collab"], Preset::Collaborator),
            Share::new(&people["full"], Preset::Full),
        ];
        storage.create_agent("pele", &pele).await.unwrap();
        let mut other = agent_config("Other");
        other.owner_id = Some("somebody".into());
        storage.create_agent("other", &other).await.unwrap();

        let setup = Self { services: Services::new(deps.clone()), deps, people, _dir: dir };
        setup.fill("pele").await;
        setup.fill("other").await;
        setup
    }

    /// One of everything that holds the word "invoice", and a chat of each person's own.
    async fn fill(&self, agent: &str) {
        let storage = &self.deps.storage;
        for person in PEOPLE {
            self.chat(agent, person, &format!("Invoice of {person}")).await;
            self.say(agent, person, &format!("an invoice only {person} typed")).await;
        }
        let discord = VizierSession(agent.into(), VizierChannelId::DiscordChanel(7), None);
        storage
            .save_session_history(
                discord,
                SessionHistoryContent::AssistantMessage("invoice from a channel".into()),
            )
            .await
            .unwrap();
        self.deps
            .sql
            .lock()
            .unwrap()
            .execute(
                "INSERT INTO memory_node (agent_id, bundle, path, slug, title, tags_json, \
                 created_at, updated_at, content) VALUES (?1, 'main', 'billing', 'billing', \
                 'Billing notes', '[\"money\"]', ?2, ?2, 'Every invoice is filed monthly.')",
                params![agent, crate::time::stored(crate::time::now())],
            )
            .unwrap();
        storage
            .save_task(Task {
                slug: "monthly".into(),
                requester: Requester::Agent(agent.into()),
                agent_id: agent.into(),
                title: "Monthly run".into(),
                instruction: "Send the invoice".into(),
                is_active: true,
                schedule: TaskSchedule::CronTask("0 0 9 * * *".into()),
                last_executed_at: None,
                timestamp: crate::time::now(),
            })
            .await
            .unwrap();
    }

    fn session(agent: &str, person: &str) -> VizierSession {
        VizierSession(
            agent.into(),
            VizierChannelId::HTTP(person.into(), "web".into()),
            Some("t".into()),
        )
    }

    async fn chat(&self, agent: &str, person: &str, title: &str) {
        let session = Self::session(agent, person);
        self.deps
            .storage
            .save_session_detail(VizierSessionDetail {
                agent_id: agent.into(),
                channel: session.1,
                topic: session.2,
                title: title.into(),
                is_thinking: false,
            })
            .await
            .unwrap();
    }

    async fn say(&self, agent: &str, person: &str, text: &str) {
        let request = VizierRequest {
            content: VizierRequestContent::Chat(text.into()),
            ..Default::default()
        };
        self.deps
            .storage
            .save_session_history(
                Self::session(agent, person),
                SessionHistoryContent::Request(request),
            )
            .await
            .unwrap();
    }

    async fn who(&self, person: &str) -> Principal {
        self.services.principal_for(&self.people[person], AuthMethod::Jwt).await.unwrap()
    }

    async fn search(&self, person: &str, query: SearchQuery) -> Result<SearchResponse, ServiceError> {
        search(&self.services, &self.who(person).await, query).await
    }
}

fn query(q: &str, agent: Option<&str>) -> SearchQuery {
    SearchQuery { q: q.into(), agent: agent.map(Into::into), ..Default::default() }
}

fn group(response: &SearchResponse, kind: SearchKind) -> Option<&SearchGroup> {
    response.groups.iter().find(|g| g.kind == kind)
}

#[tokio::test]
async fn one_agent_is_grouped_by_kind_with_exact_totals() {
    let setup = Setup::new().await;
    let found = setup.search("alice", query("invoice", Some("pele"))).await.unwrap();
    let totals: Vec<_> = found.groups.iter().map(|g| (g.kind, g.total)).collect();
    assert_eq!(
        totals,
        [
            (SearchKind::Chats, 1),
            (SearchKind::Messages, 2),
            (SearchKind::Memory, 1),
            (SearchKind::Schedules, 1),
        ]
    );

    let chat = &group(&found, SearchKind::Chats).unwrap().results[0];
    assert_eq!(chat.title, "Invoice of alice");
    assert_eq!(chat.matches, [[0, 7]]);
    let message = group(&found, SearchKind::Messages)
        .unwrap()
        .results
        .iter()
        .find(|r| r.title == "Invoice of alice")
        .unwrap();
    assert_eq!(message.excerpt.as_deref(), Some("an invoice only alice typed"));
    assert_eq!(message.target.route, "chat");
    assert_eq!(message.target.params["at"], message.id);
    assert_eq!(message.target.params["topic"], "t");
    let memory = &group(&found, SearchKind::Memory).unwrap().results[0];
    assert_eq!(memory.title, "Billing notes");
    assert_eq!(memory.target.params["path"], "billing");
}

#[tokio::test]
async fn every_word_is_required_and_tags_count() {
    let setup = Setup::new().await;
    let found = setup.search("alice", query("invoice money", Some("pele"))).await.unwrap();
    assert_eq!(found.groups.len(), 1);
    assert_eq!(found.groups[0].kind, SearchKind::Memory);
    let none = setup.search("alice", query("invoice zebra", Some("pele"))).await.unwrap();
    assert!(none.groups.is_empty());
    let short = setup.search("alice", query("i", Some("pele"))).await.unwrap();
    assert!(short.groups.is_empty());
}

#[tokio::test]
async fn one_kind_comes_in_pages() {
    let setup = Setup::new().await;
    for i in 0..60 {
        setup.say("pele", "alice", &format!("receipt number {i}")).await;
    }
    let mut asked = query("receipt", Some("pele"));
    asked.kinds = vec![SearchKind::Messages];
    let mut seen = std::collections::HashSet::new();
    let mut pages = Vec::new();
    loop {
        let found = setup.search("alice", asked.clone()).await.unwrap();
        let group = &found.groups[0];
        assert_eq!(group.total, 60);
        pages.push(group.results.len());
        seen.extend(group.results.iter().map(|r| r.id.clone()));
        match &group.next {
            Some(next) => asked.cursor = Some(next.clone()),
            None => break,
        }
    }
    assert_eq!(pages, [25, 25, 10]);
    assert_eq!(seen.len(), 60);
}

#[tokio::test]
async fn bad_requests_are_refused() {
    let setup = Setup::new().await;
    for bad in [
        SearchQuery { limit: Some(0), ..query("invoice", None) },
        SearchQuery { limit: Some(51), ..query("invoice", None) },
        SearchQuery { cursor: Some("nonsense".into()), ..query("invoice", None) },
    ] {
        assert!(matches!(
            setup.search("alice", bad).await,
            Err(ServiceError::Invalid { .. })
        ));
    }
}

/// Whatever the access level, only what the person could open by hand is found or counted.
#[tokio::test]
async fn consultations_are_not_searched() {
    let setup = Setup::new().await;
    let session = VizierSession(
        "pele".into(),
        VizierChannelId::Consultation("other".into()),
        Some("c1".into()),
    );
    setup
        .deps
        .storage
        .save_session_detail(VizierSessionDetail {
            agent_id: "pele".into(),
            channel: session.1.clone(),
            topic: session.2.clone(),
            title: "walrus consultation".into(),
            is_thinking: false,
        })
        .await
        .unwrap();
    let request = VizierRequest {
        content: VizierRequestContent::Chat("walrus question".into()),
        ..Default::default()
    };
    setup
        .deps
        .storage
        .save_session_history(session, SessionHistoryContent::Request(request))
        .await
        .unwrap();

    for person in PEOPLE {
        let found = setup.search(person, query("walrus", None)).await.unwrap();
        assert!(found.groups.is_empty(), "{person}: {:?}", found.groups);
    }
}

#[tokio::test]
async fn nothing_is_found_that_the_person_cannot_open() {
    let setup = Setup::new().await;
    let pele = setup.deps.storage.get_agent("pele").await.unwrap().unwrap();
    let other = setup.deps.storage.get_agent("other").await.unwrap().unwrap();
    for person in PEOPLE {
        let who = setup.who(person).await;
        let found = setup.search(person, query("invoice", None)).await.unwrap();

        for result in found.groups.iter().flat_map(|g| &g.results) {
            let config = if result.agent.id == "pele" { &pele } else { &other };
            assert!(allows(&who, config, AgentAction::Chat), "{person}: {}", result.agent.id);
            if let Some(excerpt) = &result.excerpt {
                for else_ in PEOPLE.iter().filter(|p| **p != person) {
                    assert!(!excerpt.contains(&format!("only {else_} ")), "{person}: {excerpt}");
                }
            }
        }

        let agents: Vec<_> = [&pele, &other]
            .into_iter()
            .filter(|a| allows(&who, a, AgentAction::Chat))
            .collect();
        let count = |action| agents.iter().filter(|a| allows(&who, a, action)).count();
        let total = |kind| group(&found, kind).map_or(0, |g| g.total);
        assert_eq!(total(SearchKind::Chats), agents.len(), "{person} chats");
        assert_eq!(
            total(SearchKind::Messages),
            agents.len() + count(AgentAction::ReadPlatformChats),
            "{person} messages"
        );
        assert_eq!(total(SearchKind::Memory), count(AgentAction::ReadMemory), "{person} memory");
        assert_eq!(total(SearchKind::Schedules), count(AgentAction::ReadTasks), "{person} tasks");

        let scoped = setup.search(person, query("invoice", Some("other"))).await;
        assert_eq!(
            scoped.is_ok(),
            allows(&who, &other, AgentAction::Chat),
            "{person} scoped to other"
        );
        assert!(matches!(
            setup.search(person, query("invoice", Some("nothing"))).await,
            Err(ServiceError::Forbidden(_))
        ));
    }
}

#[tokio::test]
async fn artifacts_triggers_and_connections_are_found_but_never_their_secrets() {
    let setup = Setup::new().await;
    let storage = &setup.deps.storage;
    let now = crate::time::now();
    let requester = Requester::Agent("pele".into());
    storage
        .create_artifact(
            &Artifact {
                id: "a1".into(),
                agent_id: "pele".into(),
                name: "supplier-invoice.pdf".into(),
                kind: ArtifactKind::Pdf,
                mime_type: "application/pdf".into(),
                size: 2048,
                version: 1,
                content_file: "content.v1".into(),
                origin_channel: None,
                origin_topic: None,
                source_filename: None,
                created_by: requester.clone(),
                created_at: now,
                updated_at: now,
            },
            &ArtifactEvent {
                id: "e1".into(),
                agent_id: "pele".into(),
                artifact_id: "a1".into(),
                artifact_name: "supplier-invoice.pdf".into(),
                action: ArtifactEventAction::Promoted,
                actor: requester.clone(),
                source_channel: None,
                source_topic: None,
                source_filename: None,
                created_at: now,
            },
        )
        .await
        .unwrap();
    storage
        .create_trigger(&Trigger {
            id: "tr1".into(),
            agent_id: "pele".into(),
            slug: "on-payment".into(),
            kind: "webhook".into(),
            title: "Payment received".into(),
            instruction: "Match it to an invoice".into(),
            settings: serde_json::json!({ "secret": "hushhush" }),
            requester,
            delivers_to: None,
            is_active: true,
            awaiting_approval: true,
            needs_attention: None,
            secret_held: false,
            overlap: OverlapPolicy::Wait,
            hourly_limit: None,
            cooldown_secs: 0,
            triage: None,
            summary_hours: None,
            last_summary_at: None,
            created_at: now,
            last_fired_at: None,
        })
        .await
        .unwrap();

    let found = setup.search("alice", query("invoice", Some("pele"))).await.unwrap();
    let artifact = &group(&found, SearchKind::Artifacts).unwrap().results[0];
    assert_eq!(artifact.title, "supplier-invoice.pdf");
    assert_eq!(artifact.target.params["artifact"], "supplier-invoice.pdf");
    let trigger = &group(&found, SearchKind::Triggers).unwrap().results[0];
    assert_eq!(trigger.title, "Payment received");
    assert_eq!(trigger.facts.as_ref().unwrap()["needs_person"], true);

    let secret = setup.search("alice", query("hushhush", Some("pele"))).await.unwrap();
    assert!(secret.groups.is_empty());

    // Chatting with the agent opens neither.
    let shared = setup.search("chat", query("supplier payment", Some("pele"))).await.unwrap();
    let who = setup.who("chat").await;
    let pele = storage.get_agent("pele").await.unwrap().unwrap();
    assert_eq!(
        group(&shared, SearchKind::Triggers).is_some(),
        allows(&who, &pele, AgentAction::ReadTasks)
    );
}
