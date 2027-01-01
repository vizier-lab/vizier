//! People as others see them: the public person, and the card with the agents two people share.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::{
    access::Caller,
    auth::Principal,
    file_manager::UPLOAD_URL,
    schema::AgentProfile,
    service::{ServiceError, Services, users::fail},
    storage::{
        agent::{AgentStorage, AgentViewer},
        session::SessionStorage,
        user::{Look, Role, User, UserProfile, UserStorage},
    },
    transport::InboxEvent,
};

/// How many people one request may ask for.
pub const MAX_PEOPLE: usize = 100;
/// How many agents a card shows by face.
const MAX_FACES: usize = 4;

/// What anyone signed in may know of a person. Everything else of a profile is the person's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct Person {
    pub user_id: String,
    pub username: String,
    /// The display name, or the username without one.
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
    /// The saved drawn face. Absent means the one drawn from the id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
    /// The address of the photo shown instead of the drawn face.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub photo: Option<String>,
}

/// The address of a profile photo.
pub fn photo_url(file_id: &str) -> String {
    format!("{UPLOAD_URL}{file_id}")
}

impl Person {
    pub fn new(user: User, profile: Option<UserProfile>, role_name: Option<String>) -> Self {
        let profile = profile.unwrap_or_default();
        Self {
            name: profile.display_name.unwrap_or_else(|| user.username.clone()),
            user_id: user.user_id,
            username: user.username,
            role_name,
            bio: profile.bio,
            look: profile.look,
            photo: profile.photo.as_deref().map(photo_url),
        }
    }
}

/// An agent both people may use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SharedAgent {
    pub agent_id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<AgentProfile>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SharedAgents {
    /// How many agents both the viewer and the person may use.
    pub total: usize,
    /// At most four of them: those the viewer talked to last, then by name.
    pub recent: Vec<SharedAgent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PersonCard {
    pub person: Person,
    pub agents: SharedAgents,
}

/// Tell every open screen to read this person again.
pub(crate) fn changed(s: &Services, user_id: &str) {
    s.deps().transport.publish_inbox_event(InboxEvent::PersonChanged { user_id: user_id.to_string() });
}

async fn roles(s: &Services) -> Result<HashMap<String, Role>, ServiceError> {
    let roles = s.deps().storage.list_roles().await.map_err(|e| fail("Failed to read people", e))?;
    Ok(roles.into_iter().map(|role| (role.role_id.clone(), role)).collect())
}

/// The people of `ids` that exist. Unknown ids are left out.
pub async fn by_ids(s: &Services, ids: &[String]) -> Result<Vec<Person>, ServiceError> {
    if ids.len() > MAX_PEOPLE {
        return Err(ServiceError::invalid(format!("at most {MAX_PEOPLE} people at a time")));
    }
    let found = s.deps().storage.people(Some(ids)).await.map_err(|e| fail("Failed to read people", e))?;
    if found.is_empty() {
        return Ok(vec![]);
    }
    let roles = roles(s).await?;
    Ok(found
        .into_iter()
        .map(|(user, profile)| {
            let role = roles.get(&user.role_id).map(|r| r.name.clone());
            Person::new(user, profile, role)
        })
        .collect())
}

/// One person and the agents `who` and they may both use. Nothing in it tells of an agent that
/// only the person may use.
pub async fn card(s: &Services, who: &Principal, user_id: &str) -> Result<PersonCard, ServiceError> {
    let storage = &s.deps().storage;
    let failed = |e: anyhow::Error| fail("Failed to read the person", e);
    let (user, profile) = storage
        .people(Some(&[user_id.to_string()]))
        .await
        .map_err(failed)?
        .pop()
        .ok_or_else(|| ServiceError::NotFound("Person not found".into()))?;
    let role = storage.get_role(&user.role_id).await.map_err(failed)?;
    let viewer = AgentViewer { user_id: who.user_id.clone(), all: Caller::from(who).sees_all() };
    let person = AgentViewer {
        user_id: user.user_id.clone(),
        all: role.as_ref().is_some_and(|role| {
            Caller { user_id: &user.user_id, is_system: role.is_system, permissions: &role.permissions }.sees_all()
        }),
    };
    let mut common = storage.agents_in_common(&viewer, &person).await.map_err(failed)?;
    common.sort_by_cached_key(|(id, name)| (name.to_lowercase(), id.clone()));
    let total = common.len();

    let picked: Vec<String> = if total < 2 {
        common.into_iter().map(|(id, _)| id).collect()
    } else {
        let ids: HashSet<&str> = common.iter().map(|(id, _)| id.as_str()).collect();
        let talked = storage.agents_by_last_message(&who.username).await.map_err(failed)?;
        let mut picked: Vec<String> = talked.into_iter().filter(|id| ids.contains(id.as_str())).take(MAX_FACES).collect();
        for (id, _) in &common {
            if picked.len() == MAX_FACES {
                break;
            }
            if !picked.contains(id) {
                picked.push(id.clone());
            }
        }
        picked
    };
    let mut recent = Vec::with_capacity(picked.len());
    for agent_id in picked {
        if let Some(config) = storage.get_agent(&agent_id).await.map_err(failed)? {
            recent.push(SharedAgent {
                agent_id,
                name: config.name,
                avatar_url: config.avatar_url,
                profile: config.profile,
            });
        }
    }
    Ok(PersonCard {
        person: Person::new(user, profile, role.map(|r| r.name)),
        agents: SharedAgents { total, recent },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        access::{can_view_agent, perm},
        auth::AuthMethod,
        config::VizierConfig,
        schema::{Share, ShareGrant},
        storage::user::ProfilePatch,
    };

    async fn services() -> (Services, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let deps = crate::dependencies::VizierDependencies::new(VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        })
        .await
        .unwrap();
        (Services::new(deps), dir)
    }

    async fn person(s: &Services, name: &str, permissions: &[&str], system: bool) -> Principal {
        let storage = &s.deps().storage;
        let permissions = permissions.iter().map(|p| p.to_string()).collect();
        let role = storage.create_role(&format!("role-{name}"), permissions, system).await.unwrap();
        let user = storage.create_user(name, "", &role.role_id).await.unwrap();
        s.principal_for(&user.user_id, AuthMethod::Jwt).await.unwrap()
    }

    async fn agent(s: &Services, id: &str, owner: Option<&Principal>, shared: &[&Principal]) {
        let mut config = crate::tests_support::agent_config(id);
        config.name = id.to_string();
        config.owner_id = owner.map(|p| p.user_id.clone());
        config.shared_to = shared
            .iter()
            .map(|p| Share { user_id: p.user_id.clone(), grants: [ShareGrant::Chat].into() })
            .collect();
        s.deps().storage.create_agent(id, &config).await.unwrap();
    }

    /// A message of `who` to each of `agents`, `n` rows each, `at` ms on.
    fn talk(s: &Services, who: &Principal, agent: &str, n: usize, at: i64) {
        let conn = s.deps().sql.lock().unwrap();
        let tx = conn.transaction().unwrap();
        for i in 0..n {
            tx.execute(
                "INSERT INTO session_history (uid, agent_id, channel, topic, timestamp, content_type, data) \
                 VALUES (?1, ?2, ?3, 't', ?4, 'request', ?5)",
                crate::storage::sql::params![
                    format!("{agent}-{}-{at}-{i}", who.username),
                    agent,
                    format!("http__{}__vizier-webui", who.username),
                    at + i as i64,
                    "x".repeat(400)
                ],
            )
            .unwrap();
        }
        tx.commit().unwrap();
    }

    #[tokio::test]
    async fn the_public_person_holds_nothing_private() {
        let (s, _dir) = services().await;
        let ana = person(&s, "ana", &[], false).await;
        let patch = ProfilePatch {
            display_name: Some(Some("Ana P".into())),
            bio: Some(Some("Plans.".into())),
            notes: Some(Some("SECRET-NOTE".into())),
            alias: Some(vec!["SECRET-ALIAS".into()]),
            welcome: Some(true),
            ..Default::default()
        };
        s.deps().storage.change_user_profile(&ana.user_id, patch).await.unwrap();
        let ids = [ana.user_id.clone(), "nobody".into()];
        let found = by_ids(&s, &ids).await.unwrap();
        assert_eq!(found.len(), 1);
        let json = serde_json::to_value(card(&s, &ana, &ana.user_id).await.unwrap()).unwrap();
        assert_eq!(json["person"], serde_json::to_value(&found[0]).unwrap());
        let keys: Vec<&String> = json["person"].as_object().unwrap().keys().collect();
        assert_eq!(keys, ["bio", "name", "role_name", "user_id", "username"]);
        let text = json.to_string();
        assert!(!text.contains("SECRET") && !text.contains("welcome"), "{text}");

        let many = vec![String::from("x"); MAX_PEOPLE + 1];
        assert_eq!(by_ids(&s, &many).await.unwrap_err().status(), 400);
        assert_eq!(card(&s, &ana, "nobody").await.unwrap_err().status(), 404);
    }

    #[tokio::test]
    async fn shared_agents_are_those_both_may_use() {
        let (s, _dir) = services().await;
        let ana = person(&s, "ana", &[], false).await;
        let bob = person(&s, "bob", &[], false).await;
        let viewer = person(&s, "viewer", &[perm::VIEW_ALL], false).await;
        let manager = person(&s, "manager", &[perm::MANAGE_ALL], false).await;
        let root = person(&s, "root", &[], true).await;
        let everyone = [&ana, &bob, &viewer, &manager, &root];
        agent(&s, "nobodys", None, &[]).await;
        agent(&s, "shared-only", None, &[&ana, &bob]).await;
        agent(&s, "ana-alone", Some(&ana), &[]).await;
        agent(&s, "ana-to-bob", Some(&ana), &[&bob]).await;
        agent(&s, "bob-to-ana", Some(&bob), &[&ana]).await;
        agent(&s, "viewers", Some(&viewer), &[&bob]).await;

        let agents = s.deps().storage.list_agents().await.unwrap();
        for a in everyone {
            for b in everyone {
                let mut expected: Vec<&str> = agents
                    .iter()
                    .filter(|(_, config)| can_view_agent(a, config) && can_view_agent(b, config))
                    .map(|(id, _)| id.as_str())
                    .collect();
                expected.sort();
                let card = card(&s, a, &b.user_id).await.unwrap();
                assert_eq!(card.agents.total, expected.len(), "{} and {}", a.username, b.username);
                assert_eq!(card.agents.recent.len(), expected.len().min(MAX_FACES));
                assert!(card.agents.recent.iter().all(|r| expected.contains(&r.agent_id.as_str())));
            }
        }
    }

    #[tokio::test]
    async fn the_newest_four_come_first_and_private_agents_change_nothing() {
        let (s, _dir) = services().await;
        let ana = person(&s, "ana", &[], false).await;
        let bob = person(&s, "bob", &[], false).await;
        let none = card(&s, &ana, &bob.user_id).await.unwrap();
        assert_eq!(none.agents, SharedAgents::default());

        agent(&s, "bobs-own", Some(&bob), &[]).await;
        assert_eq!(card(&s, &ana, &bob.user_id).await.unwrap(), none);

        for id in ["a", "b", "c", "d", "e", "f"] {
            agent(&s, id, Some(&bob), &[&ana]).await;
        }
        talk(&s, &ana, "e", 1, 100);
        talk(&s, &ana, "f", 1, 200);
        // Another person's messages say nothing about when the viewer talked.
        talk(&s, &bob, "d", 1, 900);
        let seen = card(&s, &ana, &bob.user_id).await.unwrap().agents;
        let ids: Vec<&str> = seen.recent.iter().map(|a| a.agent_id.as_str()).collect();
        assert_eq!((seen.total, ids), (6, vec!["f", "e", "a", "b"]));
    }

    #[tokio::test]
    async fn a_card_is_quick_with_a_thousand_agents() {
        let (s, _dir) = services().await;
        let root = person(&s, "root", &[], true).await;
        let bob = person(&s, "bob", &[], false).await;
        for i in 0..1000 {
            agent(&s, &format!("agent-{i:04}"), Some(&bob), &[&root]).await;
        }
        for i in 0..100 {
            talk(&s, &root, &format!("agent-{i:04}"), 1000, i);
        }
        let started = std::time::Instant::now();
        let card = card(&s, &root, &bob.user_id).await.unwrap();
        let took = started.elapsed();
        assert_eq!((card.agents.total, card.agents.recent.len()), (1000, 4));
        assert!(took.as_millis() < 300, "{took:?}");
    }
}
