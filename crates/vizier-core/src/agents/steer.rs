//! Steering a running turn.
//!
//! A person's message sent while their conversation's agent is running a turn waits in the
//! session's queue. The queue is shared between the agent's loop (`agents/process.rs`), which
//! pushes to the back and pops from the front as it always has, and the running chat turn, which
//! takes every `Steer` item at a round boundary (`prompt_with`). Taking and popping both hold the
//! queue's lock, which is the in-memory half of "exactly once"; `TurnStorage::steer_turns` is the
//! durable half.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

use tokio::sync::Notify;

use crate::agents::steps::TurnRef;
use crate::schema::{VizierRequest, VizierRequestContent, VizierSession};
use crate::skill::invocation::{self, Parsed};
use crate::transport::ResponseSender;

/// What a waiting message may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Enter the running turn at its next round boundary; run as its own turn if there is none.
    Steer,
    /// Run as its own turn after the running one, as before spec 062.
    Queue,
}

/// One request waiting for its session's running job.
pub struct Queued {
    pub request: VizierRequest,
    pub response_tx: Option<ResponseSender>,
    pub turn: TurnRef,
    pub mode: Mode,
    /// The person asked for it to be read now: the running turn cuts off what it is doing.
    pub urgent: bool,
}

impl Queued {
    /// A waiting request with its mode decided now, once. `mid_turn` is the engine's to
    /// set, never a sender's.
    pub fn new(
        mut request: VizierRequest,
        response_tx: Option<ResponseSender>,
        turn: TurnRef,
        session: &VizierSession,
    ) -> Self {
        request.mid_turn = false;
        let mode = mode(&request, session);
        Self {
            request,
            response_tx,
            turn,
            mode,
            urgent: false,
        }
    }
}

/// A session's waiting requests, shared by the agent's loop and the session's running turn.
pub type SessionQueue = Arc<Waiting>;

#[derive(Default)]
pub struct Waiting {
    items: Mutex<VecDeque<Queued>>,
    /// Wakes the running turn when an item turns urgent. The item's flag is the truth.
    urgent: Notify,
}

/// The queue's contents, even after a panic elsewhere poisoned the lock: the deque itself is
/// never left half-changed by the few operations done under it.
pub fn lock(queue: &SessionQueue) -> MutexGuard<'_, VecDeque<Queued>> {
    match queue.items.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// The running turn's handle on its session's queue.
#[derive(Clone)]
pub struct SteerInbox(pub SessionQueue);

impl SteerInbox {
    /// Every `Steer` item, in arrival order; the others stay where they are.
    pub fn take(&self) -> Vec<Queued> {
        let mut queue = lock(&self.0);
        if !queue.iter().any(|item| item.mode == Mode::Steer) {
            return vec![];
        }
        let (steer, rest): (VecDeque<Queued>, VecDeque<Queued>) =
            queue.drain(..).partition(|item| item.mode == Mode::Steer);
        *queue = rest;
        steer
            .into_iter()
            // Spent once read: an item put back after a failed save must not cut off every
            // step that follows.
            .map(|item| Queued {
                urgent: false,
                ..item
            })
            .collect()
    }

    /// Returns once a waiting message is urgent.
    pub async fn urgent(&self) {
        loop {
            let woken = self.0.urgent.notified();
            if lock(&self.0)
                .iter()
                .any(|item| item.urgent && item.mode == Mode::Steer)
            {
                return;
            }
            woken.await;
        }
    }
}

impl std::fmt::Debug for SteerInbox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SteerInbox")
    }
}

/// Has the running turn read the waiting message the client named `client_timestamp` now,
/// whether it was already steering or queued. False when it is not waiting any more, was sent
/// now already, or can only run as a turn of its own (a skill invocation).
///
/// A queued one also goes ahead of the messages still queued, so it is next even if the turn
/// ends first; handovers and messages already steering keep their place.
pub fn send_now(waiting: &SessionQueue, client_timestamp: &str, session: &VizierSession) -> bool {
    let moved = make_urgent(&mut lock(waiting), client_timestamp, session);
    if moved {
        waiting.urgent.notify_one();
    }
    moved
}

fn make_urgent(
    queue: &mut VecDeque<Queued>,
    client_timestamp: &str,
    session: &VizierSession,
) -> bool {
    let Some(at) = queue.iter().position(|item| {
        item.request.client_timestamp.as_deref() == Some(client_timestamp)
            && match item.mode {
                Mode::Steer => !item.urgent,
                Mode::Queue => item.request.queue,
            }
    }) else {
        return false;
    };
    let item = &mut queue[at];
    if item.mode == Mode::Steer {
        item.urgent = true;
        return true;
    }
    item.request.queue = false;
    item.mode = mode(&item.request, session);
    if item.mode == Mode::Queue {
        item.request.queue = true;
        return false;
    }
    item.urgent = true;
    let Some(item) = queue.remove(at) else {
        return false;
    };
    let front = queue
        .iter()
        .position(|other| {
            other.mode == Mode::Queue
                && !matches!(other.request.content, VizierRequestContent::Command(_))
        })
        .unwrap_or(queue.len());
    queue.insert(front, item);
    true
}

/// Whether a request sent while its session is busy steers the running turn.
/// Only a person's message, typed or spoken, in a conversation with people on it steers; the person
/// can opt out with `queue`, and commands, skill invocations, recordings without their words,
/// client events, answers, workers' messages and transient requests keep their place in the queue.
pub fn mode(request: &VizierRequest, session: &VizierSession) -> Mode {
    let (VizierRequestContent::Chat(text) | VizierRequestContent::AudioChat(_, Some(text))) = &request.content
    else {
        return Mode::Queue;
    };
    if request.queue
        || request.transient
        || invocation::parse(text) != Parsed::Plain
        || !crate::agents::tools::session_has_person(session)
    {
        return Mode::Queue;
    }
    Mode::Steer
}

/// What `strip_queue_command` found (contracts/queue-command.md Q2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueCommand {
    /// Not a `/queue` command.
    Plain,
    /// `/queue <message>`: the prefix is gone and `queue` is set.
    Queued,
    /// `/queue` with nothing after it: answered with [`QUEUE_USAGE`], nothing else happens.
    UsageOnly,
}

/// The direct answer to a bare `/queue`.
pub const QUEUE_USAGE: &str = "Usage: `/queue <message>` runs the message as a new turn after the current one, instead of adding it to the turn in progress.";

/// Recognises `/queue` at the start of a chat message (any channel, any case, Telegram's
/// `@bot` suffix allowed) and turns it into the `queue` flag, so the history, the frontmatter
/// and every view show the message without the command.
pub fn strip_queue_command(request: &mut VizierRequest) -> QueueCommand {
    let VizierRequestContent::Chat(text) = &request.content else {
        return QueueCommand::Plain;
    };
    let Some(message) = queue_message(text) else {
        return QueueCommand::Plain;
    };
    if message.is_empty() {
        return QueueCommand::UsageOnly;
    }
    let message = message.to_string();
    request.content = VizierRequestContent::Chat(message);
    request.queue = true;
    QueueCommand::Queued
}

/// The message after a leading `/queue` (or `/queue@bot`), trimmed, or `None` for any other text.
fn queue_message(text: &str) -> Option<&str> {
    let body = text.trim_start().strip_prefix('/')?;
    let end = body.find(char::is_whitespace).unwrap_or(body.len());
    let (command, rest) = body.split_at(end);
    let name = command.split('@').next().unwrap_or(command);
    name.eq_ignore_ascii_case("queue").then(|| rest.trim())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::VizierChannelId;

    fn web() -> VizierSession {
        VizierSession(
            "a".into(),
            VizierChannelId::HTTP("dana".into(), "chat".into()),
            Some("t".into()),
        )
    }

    fn chat(text: &str) -> VizierRequest {
        VizierRequest {
            content: VizierRequestContent::Chat(text.into()),
            ..Default::default()
        }
    }

    fn queued(text: &str, mode: Mode) -> Queued {
        Queued {
            request: chat(text),
            response_tx: None,
            turn: TurnRef::default(),
            mode,
            urgent: false,
        }
    }

    fn waiting<const N: usize>(items: [Queued; N]) -> SessionQueue {
        Arc::new(Waiting {
            items: Mutex::new(VecDeque::from(items)),
            ..Default::default()
        })
    }

    fn texts(items: &[Queued]) -> Vec<String> {
        items
            .iter()
            .map(|item| item.request.content.to_string())
            .collect()
    }

    #[test]
    fn a_plain_message_from_a_person_steers() {
        assert_eq!(mode(&chat("keep the old format"), &web()), Mode::Steer);
    }

    #[test]
    fn the_person_can_choose_to_queue() {
        let mut request = chat("later");
        request.queue = true;
        assert_eq!(mode(&request, &web()), Mode::Queue);
    }

    #[test]
    fn a_voice_message_steers_by_its_words() {
        let voice = |words: Option<&str>| VizierRequest {
            content: VizierRequestContent::AudioChat(
                crate::schema::VizierAttachment {
                    filename: "u-1.wav".into(),
                    content: crate::schema::VizierAttachmentContent::Local("/files/u-1".into()),
                },
                words.map(Into::into),
            ),
            ..Default::default()
        };
        assert_eq!(mode(&voice(Some("only the last week")), &web()), Mode::Steer);
        assert_eq!(mode(&voice(None), &web()), Mode::Queue, "nobody knows what it says yet");
        assert_eq!(mode(&voice(Some("/skill release-notes v2")), &web()), Mode::Queue);
        let mut said_in_a_call = voice(Some("only the last week"));
        said_in_a_call.spoken = true;
        assert_eq!(mode(&said_in_a_call, &web()), Mode::Steer);
        said_in_a_call.queue = true;
        assert_eq!(mode(&said_in_a_call, &web()), Mode::Queue);
    }

    #[test]
    fn commands_skills_and_other_kinds_queue() {
        assert_eq!(mode(&chat("/skills"), &web()), Mode::Queue);
        assert_eq!(mode(&chat("/skill release-notes v2"), &web()), Mode::Queue);
        for content in [
            VizierRequestContent::Command("checkpoint".into()),
            VizierRequestContent::SilentRead("hi".into()),
            VizierRequestContent::DetachedDelivery(String::new()),
            VizierRequestContent::Unattended("run".into()),
        ] {
            let request = VizierRequest {
                content,
                ..Default::default()
            };
            assert_eq!(mode(&request, &web()), Mode::Queue);
        }
        let mut transient = chat("x");
        transient.transient = true;
        assert_eq!(mode(&transient, &web()), Mode::Queue);
    }

    #[test]
    fn a_conversation_without_people_never_steers() {
        let worker = VizierSession("a".into(), VizierChannelId::Subagent, Some("w".into()));
        let system = VizierSession("a".into(), VizierChannelId::System, None);
        assert_eq!(mode(&chat("x"), &worker), Mode::Queue);
        assert_eq!(mode(&chat("x"), &system), Mode::Queue);
    }

    #[test]
    fn a_new_item_never_carries_mid_turn_from_its_sender() {
        let mut request = chat("x");
        request.mid_turn = true;
        let item = Queued::new(request, None, TurnRef::default(), &web());
        assert!(!item.request.mid_turn);
        assert_eq!(item.mode, Mode::Steer);
    }

    #[test]
    fn take_removes_only_steer_items_and_keeps_order() {
        let inbox = SteerInbox(waiting([
            queued("q1", Mode::Queue),
            queued("s1", Mode::Steer),
            queued("q2", Mode::Queue),
            queued("s2", Mode::Steer),
        ]));
        assert_eq!(texts(&inbox.take()), ["s1", "s2"]);
        let left: Vec<_> = lock(&inbox.0).drain(..).collect();
        assert_eq!(texts(&left), ["q1", "q2"]);
        assert!(inbox.take().is_empty());
    }

    #[test]
    fn send_now_moves_one_queued_message_into_the_turn() {
        let named = |text: &str, name: &str| {
            let mut item = queued(text, Mode::Queue);
            item.request.queue = true;
            item.request.client_timestamp = Some(name.into());
            item
        };
        let mut handover = queued("", Mode::Queue);
        handover.request.content = VizierRequestContent::Command("checkpoint".into());
        let queue = waiting([
            handover,
            queued("s1", Mode::Steer),
            named("q1", "t1"),
            named("q2", "t2"),
            named("/release-notes v2", "t3"),
        ]);

        assert!(send_now(&queue, "t2", &web()));
        assert!(!send_now(&queue, "t2", &web()), "a second press does nothing");
        assert!(!send_now(&queue, "gone", &web()));
        assert!(!send_now(&queue, "t3", &web()), "a skill starts its own turn");
        assert_eq!(
            texts(lock(&queue).make_contiguous())[1..],
            ["s1", "q2", "q1", "/release-notes v2"],
            "behind the handover, ahead of what is still queued"
        );
        assert!(lock(&queue)[4].request.queue, "a refused one is left as it was");
        assert!(lock(&queue)[2].urgent, "one press is enough for a queued one");
        assert_eq!(texts(&SteerInbox(queue).take()), ["s1", "q2"]);
    }

    #[tokio::test]
    async fn a_plain_waiting_message_can_be_sent_now() {
        let mut plain = queued("s1", Mode::Steer);
        plain.request.client_timestamp = Some("t1".into());
        let mut skill = queued("/skill release-notes v2", Mode::Queue);
        skill.request.client_timestamp = Some("t2".into());
        let inbox = SteerInbox(waiting([plain, skill]));
        let pending = tokio::time::timeout(std::time::Duration::from_millis(20), inbox.urgent());
        assert!(pending.await.is_err(), "nothing is urgent yet");

        assert!(!send_now(&inbox.0, "t2", &web()), "a skill waits");
        assert!(!send_now(&inbox.0, "gone", &web()));
        assert!(send_now(&inbox.0, "t1", &web()));
        assert!(!send_now(&inbox.0, "t1", &web()));
        inbox.urgent().await;

        let taken = inbox.take();
        assert_eq!(texts(&taken), ["s1"]);
        assert!(!taken[0].urgent, "spent once read");
    }

    #[test]
    fn queue_command_table() {
        for (input, outcome, text, queue) in [
            (
                "/queue check the logs too",
                QueueCommand::Queued,
                "check the logs too",
                true,
            ),
            (
                "/QUEUE@vizier_bot check",
                QueueCommand::Queued,
                "check",
                true,
            ),
            (
                "  /queue\n line one\nline two",
                QueueCommand::Queued,
                "line one\nline two",
                true,
            ),
            ("/queue", QueueCommand::UsageOnly, "/queue", false),
            ("/queue   ", QueueCommand::UsageOnly, "/queue   ", false),
            (
                "/queueing is fun",
                QueueCommand::Plain,
                "/queueing is fun",
                false,
            ),
            (
                "/skill queue now",
                QueueCommand::Plain,
                "/skill queue now",
                false,
            ),
            ("queue this", QueueCommand::Plain, "queue this", false),
        ] {
            let mut request = chat(input);
            assert_eq!(strip_queue_command(&mut request), outcome, "{input:?}");
            assert_eq!(request.content.to_string(), text, "{input:?}");
            assert_eq!(request.queue, queue, "{input:?}");
        }
    }
}
