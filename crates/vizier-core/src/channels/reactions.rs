//! The one ingest path for reactions, shared by every channel.
//!
//! A channel only translates its native event into a [`ReactionChange`] and filters out its
//! own bots; resolving the target, checking who may react to it, storing the change and
//! broadcasting the new set all happen here. Nothing here branches on the channel, and no
//! reaction ever starts a turn.

use anyhow::Result;

use crate::{
    schema::{ReactorKind, SessionHistory, SessionHistoryContent, VizierResponseContent},
    storage::{
        VizierStorage,
        reaction::{Platform, ReactionStorage, Reactor},
    },
    transport::{SessionEvent, SessionFrame, VizierTransport},
};

/// Longest emoji key accepted, in bytes. Bounds what is stored and what the digest renders.
const MAX_EMOJI_BYTES: usize = 64;

pub enum ReactionTarget {
    /// A history uid, as the WebUI addresses messages.
    History(String),
    /// A message the agent posted on a platform, resolved through `platform_message_link`.
    Platform {
        agent_id: String,
        platform: Platform,
        chat_id: String,
        message_id: String,
    },
}

pub enum ReactionKind {
    Add(String),
    Remove(String),
    /// A moderator removed every reaction of one emoji.
    ClearEmoji(String),
    /// A moderator removed every reaction.
    ClearAll,
}

pub struct ReactionChange {
    pub target: ReactionTarget,
    /// Ignored for `ClearEmoji` and `ClearAll`.
    pub reactor: Reactor,
    pub kind: ReactionKind,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ApplyOutcome {
    Applied,
    /// Dropped by rule, not by failure: the reason is user-presentable.
    Ignored(&'static str),
}

pub async fn apply(
    storage: &VizierStorage,
    transport: &VizierTransport,
    change: ReactionChange,
) -> Result<ApplyOutcome> {
    let entry = match &change.target {
        ReactionTarget::History(uid) => storage.get_history_entry(uid).await?,
        ReactionTarget::Platform {
            agent_id,
            platform,
            chat_id,
            message_id,
        } => {
            storage
                .find_linked_message(agent_id, *platform, chat_id, message_id)
                .await?
        }
    };
    let Some(entry) = entry else {
        return Ok(ignored("unknown message"));
    };

    if let Err(reason) = may_react(&change.reactor, &entry) {
        return Ok(ignored(reason));
    }

    let emoji = match &change.kind {
        ReactionKind::Add(emoji) | ReactionKind::Remove(emoji) | ReactionKind::ClearEmoji(emoji) => {
            Some(emoji.as_str())
        }
        ReactionKind::ClearAll => None,
    };
    if let Some(emoji) = emoji
        && (emoji.is_empty() || emoji.len() > MAX_EMOJI_BYTES)
    {
        return Ok(ignored("invalid emoji"));
    }

    let uid = entry.uid.as_str();
    match &change.kind {
        ReactionKind::Add(emoji) => storage.add_reaction(uid, &change.reactor, emoji).await?,
        ReactionKind::Remove(emoji) => {
            storage
                .remove_reaction(uid, &change.reactor, emoji)
                .await?
        }
        ReactionKind::ClearEmoji(emoji) => storage.clear_reactions(uid, Some(emoji)).await?,
        ReactionKind::ClearAll => storage.clear_reactions(uid, None).await?,
    }

    let reactions = storage.list_reactions(uid).await?;
    transport.publish_session_event(SessionEvent {
        session: entry.vizier_session,
        frame: SessionFrame::Reactions {
            history_uid: entry.uid,
            reactions,
        },
    });

    Ok(ApplyOutcome::Applied)
}

/// A person reacts to what an agent said, and an agent to what a person wrote it.
fn may_react(reactor: &Reactor, entry: &SessionHistory) -> std::result::Result<(), &'static str> {
    match (reactor.kind, &entry.content) {
        (ReactorKind::Person, SessionHistoryContent::Response(response))
            if matches!(
                response.content,
                VizierResponseContent::Message { .. } | VizierResponseContent::AudioReply(..)
            ) =>
        {
            Ok(())
        }
        (ReactorKind::Person, _) => Err("not an agent reply"),
        (ReactorKind::Agent, SessionHistoryContent::Request(request))
            if entry.vizier_session.0 == reactor.id && request.is_person_message() =>
        {
            Ok(())
        }
        (ReactorKind::Agent, _) => Err("not a message a person sent this agent"),
    }
}

fn ignored(reason: &'static str) -> ApplyOutcome {
    tracing::debug!("reaction ignored: {reason}");
    ApplyOutcome::Ignored(reason)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{
        VizierChannelId, VizierRequest, VizierRequestContent, VizierResponse, VizierSession,
    };

    fn entry(content: SessionHistoryContent) -> SessionHistory {
        SessionHistory {
            uid: "u1".into(),
            vizier_session: VizierSession(
                "aria".into(),
                VizierChannelId::HTTP("alice".into(), "webui".into()),
                Some("t".into()),
            ),
            content,
            timestamp: crate::time::now(),
            reactions: vec![],
            seq: None,
        }
    }

    fn written(content: VizierRequestContent) -> SessionHistory {
        entry(SessionHistoryContent::Request(VizierRequest { content, ..Default::default() }))
    }

    fn reply() -> SessionHistory {
        entry(SessionHistoryContent::Response(VizierResponse {
            timestamp: crate::time::now(),
            content: VizierResponseContent::Message { content: "hi".into(), stats: None },
            ..Default::default()
        }))
    }

    fn by(kind: ReactorKind, id: &str) -> Reactor {
        Reactor { kind, id: id.into(), name: None }
    }

    #[test]
    fn a_person_reacts_to_replies_only() {
        let alice = by(ReactorKind::Person, "alice");
        assert!(may_react(&alice, &reply()).is_ok());
        assert!(may_react(&alice, &written(VizierRequestContent::Chat("x".into()))).is_err());
    }

    #[test]
    fn an_agent_reacts_to_what_a_person_wrote_it_only() {
        let aria = by(ReactorKind::Agent, "aria");
        let chat = written(VizierRequestContent::Chat("x".into()));
        assert!(may_react(&aria, &chat).is_ok());
        assert!(may_react(&aria, &written(VizierRequestContent::Prompt("x".into()))).is_ok());
        assert!(may_react(&aria, &reply()).is_err());
        assert!(may_react(&by(ReactorKind::Agent, "bob"), &chat).is_err());
        let delivery = written(VizierRequestContent::DetachedDelivery("x".into()));
        assert!(may_react(&aria, &delivery).is_err());
    }
}
