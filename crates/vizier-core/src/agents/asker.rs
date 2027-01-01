//! Who is asking in a turn: the one person whose access a tool may act with.
//!
//! The default is nobody, so a kind of turn nobody has thought about is refused rather than
//! trusted. Once a turn has no single asker it never gets one back.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use parking_lot::Mutex;

use crate::agents::agent::system_prompt::person;
use crate::schema::{VizierRequest, VizierRequestContent};

/// Why there is no person to act for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoAsker {
    /// Unattended or handed-on work, an app page's message, or a sender nobody authenticated.
    Nobody,
    /// A chat platform account no Vizier user has linked.
    NotLinked,
    /// The message came with a scoped API key.
    Limited,
    /// More than one person wrote in this turn.
    Several,
}

impl std::fmt::Display for NoAsker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Nobody => {
                "this only works when a person asks for it directly in a conversation, not in unattended or handed-on work"
            }
            Self::NotLinked => {
                "the person asking has not linked this chat account to their Vizier user; they can do that with /connect, then ask again"
            }
            Self::Limited => "the API key used for this message cannot be used for managing agents",
            Self::Several => {
                "more than one person wrote in this turn, so it is not clear whose access to use; ask again in a message of its own"
            }
        })
    }
}

impl std::error::Error for NoAsker {}

#[derive(Debug)]
struct State {
    who: Result<String, NoAsker>,
    /// Question sets answered in this turn, and by whom.
    answers: HashMap<String, String>,
    /// Everyone whose words this turn has read, so each is introduced once.
    met: HashSet<String>,
}

impl Default for State {
    fn default() -> Self {
        Self { who: Err(NoAsker::Nobody), answers: HashMap::new(), met: HashSet::new() }
    }
}

/// A turn's asker. Clones share it, so a tool sees a message that was read after it was offered.
#[derive(Debug, Clone, Default)]
pub struct Asker(Arc<Mutex<State>>);

impl Asker {
    /// The asker of a turn this request opens.
    pub fn from_request(request: &VizierRequest) -> Self {
        let who = sender_of(request);
        let mut answers = HashMap::new();
        if let (Ok(user_id), VizierRequestContent::QuestionAnswer(answer)) = (&who, &request.content) {
            answers.insert(answer.set_id.clone(), user_id.clone());
        }
        let met = person::writer(request).map(str::to_string).into_iter().collect();
        Self(Arc::new(Mutex::new(State { who, answers, met })))
    }

    /// A request the running turn read at a round boundary. Anything but another message of the
    /// same person ends the turn's right to act for them.
    pub fn read_mid_turn(&self, request: &VizierRequest) {
        // Background work reporting back is not somebody else asking.
        if matches!(request.content, VizierRequestContent::DetachedDelivery(_)) {
            return;
        }
        let mut state = self.0.lock();
        let Ok(asking) = &state.who else {
            return;
        };
        match sender_of(request) {
            Ok(sender) if &sender == asking => {}
            Ok(_) | Err(NoAsker::NotLinked | NoAsker::Several) => state.who = Err(NoAsker::Several),
            Err(reason @ (NoAsker::Nobody | NoAsker::Limited)) => state.who = Err(reason),
        }
    }

    /// The person who wrote `request`, when this turn has not read a message of theirs yet.
    pub fn newcomer(&self, request: &VizierRequest) -> Option<String> {
        let writer = person::writer(request)?;
        self.0.lock().met.insert(writer.to_string()).then(|| writer.to_string())
    }

    /// The user id of the one person asking.
    pub fn person(&self) -> Result<String, NoAsker> {
        self.0.lock().who.clone()
    }

    /// Who answered this question set in this turn, if anyone did.
    pub fn answered(&self, set_id: &str) -> Option<String> {
        self.0.lock().answers.get(set_id).cloned()
    }
}

/// The authenticated person whose own words a request is.
fn sender_of(request: &VizierRequest) -> Result<String, NoAsker> {
    if !is_persons_own(&request.content) || request.app_origin.is_some() {
        // An app's page can send by itself, so its messages prove nothing about the person.
        return Err(NoAsker::Nobody);
    }
    match &request.sender {
        Some(sender) if sender.limited => Err(NoAsker::Limited),
        Some(sender) => Ok(sender.user_id.clone()),
        // Only a platform reader says a sender is unproven.
        None if request.verified == Some(false) => Err(NoAsker::NotLinked),
        None => Err(NoAsker::Nobody),
    }
}

/// Whether a person wrote or spoke this themselves. Exhaustive, so a new kind of request has to
/// be decided here instead of slipping through.
fn is_persons_own(content: &VizierRequestContent) -> bool {
    match content {
        VizierRequestContent::Chat(_)
        | VizierRequestContent::AudioChat(..)
        | VizierRequestContent::QuestionAnswer(_) => true,
        VizierRequestContent::Prompt(_)
        | VizierRequestContent::SilentRead(_)
        | VizierRequestContent::Unattended(_)
        | VizierRequestContent::Command(_)
        | VizierRequestContent::AudioPrompt(..)
        | VizierRequestContent::BackgroundReport(_)
        | VizierRequestContent::DetachedDelivery(_)
        // A page the agent drew sends these.
        | VizierRequestContent::ClientEvent(_)
        | VizierRequestContent::Btw(_)
        | VizierRequestContent::SubagentTask(_)
        | VizierRequestContent::SubagentReply(_)
        | VizierRequestContent::Woken(_)
        | VizierRequestContent::AppScheduled(_) => false,
    }
}

#[cfg(test)]
#[path = "asker_tests.rs"]
mod tests;
