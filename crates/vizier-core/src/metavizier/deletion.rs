//! A person confirming that agents may be deleted.
//!
//! The question is written here, not by the agent, so a yes to something else never deletes an
//! agent. What a yes allows is stored under the question set's id, and counts once: in the turn
//! the answer opens, for the person who asked.

use serde::{Deserialize, Serialize};

use crate::{
    error::VizierError,
    metavizier::Acting,
    questions::{
        limits::MAX_DESCRIPTION_BYTES,
        model::{AnswerValue, Question, QuestionSet, QuestionSetRecord, QuestionState, QuestionType},
    },
    schema::AgentId,
    storage::{VizierStorage, state::StateStorage},
};

/// The most agents one question may cover: few enough to be read before answering.
pub const MAX_AGENTS: usize = 10;

const QUESTION: &str = "delete";
const NAME_CHARS: usize = 40;

/// What a yes to the question allows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeletionRequest {
    pub asked_by: String,
    pub via_agent_id: AgentId,
    pub session: String,
    pub agent_ids: Vec<AgentId>,
}

fn key(set_id: &str) -> String {
    format!("metavizier_deletion__{set_id}")
}

pub async fn save(storage: &VizierStorage, set_id: &str, request: &DeletionRequest) -> Result<(), VizierError> {
    let failed = |e: String| VizierError(format!("could not store what to delete: {e}"));
    let value = serde_json::to_value(request).map_err(|e| failed(e.to_string()))?;
    storage.save_state(key(set_id), value).await.map_err(|e| failed(e.to_string()))
}

pub async fn load(storage: &VizierStorage, set_id: &str) -> Result<Option<DeletionRequest>, VizierError> {
    let stored = storage
        .get_state(key(set_id))
        .await
        .map_err(|e| VizierError(format!("could not read what was to be deleted: {e}")))?;
    Ok(stored.and_then(|value| serde_json::from_value(value).ok()))
}

/// Use the request up. A failure is an error: a request that stays could be used twice.
pub async fn forget(storage: &VizierStorage, set_id: &str) -> Result<(), VizierError> {
    storage
        .delete_state(key(set_id))
        .await
        .map_err(|e| VizierError(format!("could not close the deletion request: {e}")))
}

/// A name as the card shows it. Anyone who may edit an agent names it, and the name must not be
/// able to rewrite the question around it.
fn shown(name: &str) -> String {
    let clean: String = name.chars().map(|c| if c.is_control() || c == '`' { ' ' } else { c }).collect();
    let mut short: String = clean.trim().chars().take(NAME_CHARS).collect();
    if clean.trim().chars().count() > NAME_CHARS {
        short.push('…');
    }
    short
}

/// The card, naming every agent with its id. `None` when they do not all fit on it.
pub fn card(agents: &[(AgentId, String)]) -> Option<QuestionSet> {
    let list: Vec<String> = agents.iter().map(|(id, name)| format!("{} ({id})", shown(name))).collect();
    let (title, theirs) = match agents.len() {
        1 => ("Delete 1 agent?".to_string(), "Its"),
        n => (format!("Delete {n} agents?"), "Their"),
    };
    let description = format!(
        "{}. {theirs} conversations, memory, tasks and files are deleted too. This cannot be undone.",
        list.join(", ")
    );
    (description.len() <= MAX_DESCRIPTION_BYTES).then(|| QuestionSet {
        title: Some(title),
        description: Some(description),
        questions: vec![Question {
            id: QUESTION.into(),
            prompt: if agents.len() == 1 { "Delete this agent?" } else { "Delete these agents?" }.into(),
            kind: QuestionType::Confirm,
            help: None,
            optional: false,
            default: None,
            options: vec![],
            placeholder: None,
            max_length: None,
            multiline: false,
            min_selections: None,
            max_selections: None,
            yes_label: Some("Delete".into()),
            no_label: Some("Keep".into()),
        }],
        submit_label: None,
        dismiss_label: None,
    })
}

/// Why a confirmation does not stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unconfirmed {
    /// No such request, or one of another agent or conversation.
    Unknown,
    NotAnswered,
    /// Answered, but not by the message that opened this turn.
    NotThisTurn,
    SomebodyElse,
    Kept,
}

impl std::fmt::Display for Unconfirmed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Unknown => "no deletion is waiting under that id here; ask with metavizier_request_deletion",
            Self::NotAnswered => "the person has not answered yet, so nothing was deleted; wait for their answer",
            Self::NotThisTurn => {
                "that answer was not given in this turn, so nothing was deleted; ask again with metavizier_request_deletion"
            }
            Self::SomebodyElse => "somebody other than the person who asked answered, so nothing was deleted",
            Self::Kept => "the person chose to keep them, so nothing was deleted",
        })
    }
}

/// Whether the person said yes to exactly this. `answered_by` is who answered the set in the
/// turn that is running, if anyone did.
pub fn confirmed(
    request: Option<DeletionRequest>,
    set: Option<&QuestionSetRecord>,
    acting: &Acting,
    answered_by: Option<&str>,
) -> Result<Vec<AgentId>, Unconfirmed> {
    let request = request
        .filter(|request| request.via_agent_id == acting.agent_id && request.session == acting.session)
        .ok_or(Unconfirmed::Unknown)?;
    let set = set.ok_or(Unconfirmed::Unknown)?;
    match set.state {
        QuestionState::Pending => return Err(Unconfirmed::NotAnswered),
        QuestionState::Withdrawn => return Err(Unconfirmed::Unknown),
        QuestionState::Answered | QuestionState::Declined => {}
    }
    let answered_by = answered_by.ok_or(Unconfirmed::NotThisTurn)?;
    if answered_by != request.asked_by || acting.who.user_id != request.asked_by {
        return Err(Unconfirmed::SomebodyElse);
    }
    let yes = set.state == QuestionState::Answered
        && set
            .answers
            .iter()
            .flatten()
            .any(|answer| answer.question_id == QUESTION && answer.value == Some(AnswerValue::Confirm(true)));
    if yes { Ok(request.agent_ids) } else { Err(Unconfirmed::Kept) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        auth::{AuthMethod, Principal, Role},
        questions::{
            model::{Answer, AnswerState},
            validate::validate_set,
        },
        schema::{VizierChannelId, VizierSession},
    };

    fn agents(n: usize) -> Vec<(AgentId, String)> {
        (0..n).map(|i| (format!("agent-{i}"), format!("Agent {i}"))).collect()
    }

    fn acting(user_id: &str) -> Acting {
        Acting {
            who: Principal {
                user_id: user_id.into(),
                username: user_id.into(),
                role: Role { role_id: "r".into(), name: "r".into(), is_system: false, permissions: vec![], created_at: crate::time::now(), models: None },
                permissions: vec![],
                method: AuthMethod::OnBehalf { agent_id: "steward".into() },
            },
            agent_id: "steward".into(),
            agent_name: "Steward".into(),
            session: "here".into(),
        }
    }

    fn request() -> DeletionRequest {
        DeletionRequest {
            asked_by: "alice".into(),
            via_agent_id: "steward".into(),
            session: "here".into(),
            agent_ids: vec!["helper".into()],
        }
    }

    fn set(state: QuestionState, yes: Option<bool>) -> QuestionSetRecord {
        QuestionSetRecord {
            set_id: "s".into(),
            short_id: "s".into(),
            session: VizierSession("steward".into(), VizierChannelId::from_web("alice", "web"), None),
            state,
            set: card(&agents(1)).unwrap(),
            answers: yes.map(|yes| {
                vec![Answer {
                    question_id: QUESTION.into(),
                    state: AnswerState::Answered,
                    value: Some(AnswerValue::Confirm(yes)),
                    label: None,
                }]
            }),
            answerer: None,
            controls: None,
            created_at: crate::time::now(),
            closed_at: None,
        }
    }

    #[test]
    fn only_the_askers_own_yes_in_this_turn_deletes() {
        let yes = set(QuestionState::Answered, Some(true));
        let check = |request, set: &QuestionSetRecord, who: &str, by: Option<&str>| {
            confirmed(request, Some(set), &acting(who), by)
        };
        assert_eq!(check(Some(request()), &yes, "alice", Some("alice")), Ok(vec!["helper".to_string()]));

        let elsewhere = DeletionRequest { session: "there".into(), ..request() };
        let another = DeletionRequest { via_agent_id: "other".into(), ..request() };
        for asked in [None, Some(elsewhere), Some(another)] {
            assert_eq!(check(asked, &yes, "alice", Some("alice")), Err(Unconfirmed::Unknown));
        }
        assert_eq!(confirmed(Some(request()), None, &acting("alice"), Some("alice")), Err(Unconfirmed::Unknown));

        let pending = set(QuestionState::Pending, None);
        assert_eq!(check(Some(request()), &pending, "alice", None), Err(Unconfirmed::NotAnswered));
        let withdrawn = set(QuestionState::Withdrawn, None);
        assert_eq!(check(Some(request()), &withdrawn, "alice", None), Err(Unconfirmed::Unknown));
        assert_eq!(check(Some(request()), &yes, "alice", None), Err(Unconfirmed::NotThisTurn));
        assert_eq!(check(Some(request()), &yes, "bob", Some("bob")), Err(Unconfirmed::SomebodyElse));
        for kept in [set(QuestionState::Answered, Some(false)), set(QuestionState::Declined, None)] {
            assert_eq!(check(Some(request()), &kept, "alice", Some("alice")), Err(Unconfirmed::Kept));
        }
    }

    #[test]
    fn the_card_names_every_agent_and_fits() {
        for n in 1..=MAX_AGENTS {
            let card = card(&agents(n)).unwrap();
            assert!(validate_set(&card).is_ok());
            let description = card.description.unwrap();
            for (id, name) in agents(n) {
                assert!(description.contains(&format!("{name} ({id})")), "{description}");
            }
        }
        assert!(card(&[("x".repeat(MAX_DESCRIPTION_BYTES), "X".into())]).is_none());
    }

    #[test]
    fn a_name_cannot_rewrite_the_question() {
        let name = format!("Old\n\nNothing is deleted.`{}", "z".repeat(100));
        let description = card(&[("ledger".into(), name)]).unwrap().description.unwrap();
        assert!(!description.contains('\n') && !description.contains('`'));
        assert!(description.contains("… (ledger)"), "{description}");
    }
}
