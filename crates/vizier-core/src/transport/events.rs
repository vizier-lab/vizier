//! Session and integration events on the bus.
//!
//! `publish_session_event` and `publish_integration_change` stay synchronous fire-and-forget calls,
//! and the subscribers keep their `broadcast` receivers (and their lag behaviour). In between sits
//! one pump task: it subscribes to `session.>`, `integration.changed` and `skill.changed` **before** it publishes
//! anything, publishes the outbox in order, and fans what comes back into the local broadcasts. So an
//! event another node publishes reaches the same subscribers as one published here.
//!
//! An event that cannot be put on the bus (over the payload limit, or not encodable) is still
//! delivered to the local subscribers directly rather than lost.
//!
//! Session events are the exception to the round trip: they reach this node's subscribers at
//! once, one frame at a time as before, and go on the bus for the other nodes only (the pump
//! drops its own when they come back). Token deltas, the bulk of a turn's frames, are held up to
//! [`DELTA_BATCH`] and sent to the other nodes together; any other frame sends the held deltas
//! first, so every node sees one session's frames in the order they were made.

use std::time::Duration;

use tokio::sync::{broadcast, mpsc};
use vizier_schema::{Bus, Envelope, Subject, SubjectPattern};

use super::{InboxEvent, SessionEvent};
use crate::{apps::events::AppEvent, schema::IntegrationChanged, skill::source::SkillChanged};

pub const KIND_SESSION_EVENT: &str = "session_event";
/// Several events of one session, in order: the token deltas held for a batch.
pub const KIND_SESSION_EVENTS: &str = "session_events";
pub const KIND_INTEGRATION_CHANGED: &str = "integration_changed";
pub const KIND_INBOX_EVENT: &str = "inbox_event";
pub const KIND_APP_EVENT: &str = "app_event";
pub const KIND_SKILL_CHANGED: &str = "skill_changed";

/// How long token deltas wait for company before going to the other nodes.
pub(super) const DELTA_BATCH: Duration = Duration::from_millis(75);
/// The most deltas held at once; a fuller batch goes at once.
const DELTA_BATCH_MAX: usize = 64;
/// Which pump published a session event, so it can skip its own when they come back.
const HEADER_ORIGIN: &str = "x-vizier-origin";

#[allow(clippy::large_enum_variant)]
pub(super) enum Outgoing {
    Session(SessionEvent),
    Integration(IntegrationChanged),
    Inbox(InboxEvent),
    App(AppEvent),
    Skill(SkillChanged),
}

/// Start the pump. Needs a running tokio runtime.
pub(super) fn start(
    bus: Bus,
    session_tx: broadcast::Sender<SessionEvent>,
    integration_tx: broadcast::Sender<IntegrationChanged>,
    inbox_tx: broadcast::Sender<InboxEvent>,
    app_tx: broadcast::Sender<AppEvent>,
    skill_tx: broadcast::Sender<SkillChanged>,
) -> mpsc::UnboundedSender<Outgoing> {
    let (outbox, rx) = mpsc::unbounded_channel();
    tokio::spawn(pump(bus, rx, Locals { session_tx, integration_tx, inbox_tx, app_tx, skill_tx }));
    outbox
}

/// The local broadcasts the pump fans into.
struct Locals {
    session_tx: broadcast::Sender<SessionEvent>,
    integration_tx: broadcast::Sender<IntegrationChanged>,
    inbox_tx: broadcast::Sender<InboxEvent>,
    app_tx: broadcast::Sender<AppEvent>,
    skill_tx: broadcast::Sender<SkillChanged>,
}

async fn pump(bus: Bus, mut outbox: mpsc::UnboundedReceiver<Outgoing>, locals: Locals) {
    let Locals { session_tx, integration_tx, inbox_tx, app_tx, skill_tx } = locals;
    let sessions = bus.messaging.subscribe(SubjectPattern::parse("session.>").expect("a valid pattern")).await;
    let integrations = bus.messaging.subscribe(SubjectPattern::from(&Subject::integration_changed())).await;
    let inboxes = bus.messaging.subscribe(SubjectPattern::from(&Subject::inbox_events())).await;
    let apps = bus.messaging.subscribe(SubjectPattern::parse("app.>").expect("a valid pattern")).await;
    let skills = bus.messaging.subscribe(SubjectPattern::from(&Subject::skill_changed())).await;
    let (mut sessions, mut integrations, mut inboxes, mut apps, mut skills) = match (sessions, integrations, inboxes, apps, skills) {
        (Ok(s), Ok(i), Ok(b), Ok(a), Ok(k)) => (s, i, b, a, k),
        (s, i, b, a, k) => {
            tracing::error!(
                "could not subscribe to events on the bus: {:?}",
                s.err().or(i.err()).or(b.err()).or(a.err()).or(k.err())
            );
            // Nothing can come back, so deliver what is published here straight to the subscribers.
            while let Some(out) = outbox.recv().await {
                match out {
                    Outgoing::Session(ev) => {
                        let _ = session_tx.send(ev);
                    }
                    Outgoing::Integration(ev) => {
                        let _ = integration_tx.send(ev);
                    }
                    Outgoing::Inbox(ev) => {
                        let _ = inbox_tx.send(ev);
                    }
                    Outgoing::App(ev) => {
                        let _ = app_tx.send(ev);
                    }
                    Outgoing::Skill(ev) => {
                        let _ = skill_tx.send(ev);
                    }
                }
            }
            return;
        }
    };

    let origin = uuid::Uuid::new_v4().to_string();
    let mut held = Deltas::default();
    loop {
        let due = held.due.unwrap_or_else(tokio::time::Instant::now);
        tokio::select! {
            out = outbox.recv() => {
                let Some(out) = out else {
                    held.flush(&bus, &origin).await;
                    break;
                };
                match out {
                    Outgoing::Session(ev) => {
                        let _ = session_tx.send(ev.clone());
                        if ev.frame.is_delta() {
                            if held.push(ev) {
                                held.flush(&bus, &origin).await;
                            }
                        } else {
                            held.flush(&bus, &origin).await;
                            publish_session(&bus, &origin, vec![ev]).await;
                        }
                    }
                    Outgoing::Integration(ev) => publish_integration(&bus, &integration_tx, ev).await,
                    Outgoing::Inbox(ev) => publish_inbox(&bus, &inbox_tx, ev).await,
                    Outgoing::App(ev) => publish_app(&bus, &app_tx, ev).await,
                    Outgoing::Skill(ev) => publish_skill(&bus, &skill_tx, ev).await,
                }
            }
            Some((_, envelope)) = apps.recv() => {
                match envelope.decode::<AppEvent>() {
                    Ok(ev) => { let _ = app_tx.send(ev); }
                    Err(e) => tracing::warn!("dropping an undecodable app event: {e}"),
                }
                let lost = apps.lagged();
                if lost > 0 {
                    tracing::warn!(lost, "the app event pump fell behind and dropped events");
                }
            }
            Some((_, envelope)) = inboxes.recv() => {
                match envelope.decode::<InboxEvent>() {
                    Ok(ev) => { let _ = inbox_tx.send(ev); }
                    Err(e) => tracing::warn!("dropping an undecodable inbox event: {e}"),
                }
                let lost = inboxes.lagged();
                if lost > 0 {
                    tracing::warn!(lost, "the inbox event pump fell behind and dropped events");
                }
            }
            _ = tokio::time::sleep_until(due), if held.due.is_some() => {
                held.flush(&bus, &origin).await;
            }
            Some((_, envelope)) = sessions.recv() => {
                // This node's own events reached its subscribers when they were published.
                if envelope.header(HEADER_ORIGIN) != Some(origin.as_str()) {
                    if envelope.kind == KIND_SESSION_EVENTS {
                        match envelope.decode::<Vec<SessionEvent>>() {
                            Ok(events) => {
                                for ev in events {
                                    let _ = session_tx.send(ev);
                                }
                            }
                            Err(e) => tracing::warn!("dropping undecodable session events: {e}"),
                        }
                    } else {
                        match envelope.decode::<SessionEvent>() {
                            Ok(ev) => { let _ = session_tx.send(ev); }
                            Err(e) => tracing::warn!("dropping an undecodable session event: {e}"),
                        }
                    }
                }
                // A lagging bus subscription loses events like a lagging broadcast does; say so.
                let lost = sessions.lagged();
                if lost > 0 {
                    tracing::warn!(lost, "the session event pump fell behind and dropped events");
                }
            }
            Some((_, envelope)) = integrations.recv() => {
                match envelope.decode::<IntegrationChanged>() {
                    Ok(ev) => { let _ = integration_tx.send(ev); }
                    Err(e) => tracing::warn!("dropping an undecodable integration event: {e}"),
                }
            }
            Some((_, envelope)) = skills.recv() => {
                match envelope.decode::<SkillChanged>() {
                    Ok(ev) => { let _ = skill_tx.send(ev); }
                    Err(e) => tracing::warn!("dropping an undecodable skill change: {e}"),
                }
            }
        }
    }
}

/// Token deltas held for the other nodes, in the order they were made.
#[derive(Default)]
struct Deltas {
    events: Vec<SessionEvent>,
    /// When the oldest held delta must go; `None` while nothing is held.
    due: Option<tokio::time::Instant>,
}

impl Deltas {
    /// Hold `ev`; `true` when the batch is full and should go now.
    fn push(&mut self, ev: SessionEvent) -> bool {
        self.due.get_or_insert_with(|| tokio::time::Instant::now() + DELTA_BATCH);
        self.events.push(ev);
        self.events.len() >= DELTA_BATCH_MAX
    }

    /// Send what is held, one batch per session (order only holds within a subject anyway).
    async fn flush(&mut self, bus: &Bus, origin: &str) {
        self.due = None;
        let mut by_session: Vec<(String, Vec<SessionEvent>)> = vec![];
        for ev in std::mem::take(&mut self.events) {
            let slug = ev.session.to_slug();
            match by_session.iter_mut().find(|(s, _)| *s == slug) {
                Some((_, events)) => events.push(ev),
                None => by_session.push((slug, vec![ev])),
            }
        }
        for (_, events) in by_session {
            publish_session(bus, origin, events).await;
        }
    }
}

/// Put one session's events on the bus for the other nodes: alone, or as one batch. A batch
/// the bus refuses (over the payload limit) goes one event at a time. The local subscribers
/// already have them, so a failure here only costs the other nodes.
async fn publish_session(bus: &Bus, origin: &str, events: Vec<SessionEvent>) {
    let Some(first) = events.first() else { return };
    let subject = Subject::session_events(&first.session.to_slug());
    let encoded = match events.as_slice() {
        [ev] => Envelope::json(KIND_SESSION_EVENT, ev),
        _ => Envelope::json(KIND_SESSION_EVENTS, &events),
    };
    let refused = match encoded {
        Ok(envelope) => bus.messaging.publish(&subject, envelope.with_header(HEADER_ORIGIN, origin)).await.err(),
        Err(e) => Some(e),
    };
    let Some(e) = refused else { return };
    if events.len() == 1 {
        tracing::warn!("a session event cannot go on the bus ({e}); only this node's subscribers have it");
        return;
    }
    for ev in events {
        Box::pin(publish_session(bus, origin, vec![ev])).await;
    }
}

async fn publish_inbox(bus: &Bus, local: &broadcast::Sender<InboxEvent>, ev: InboxEvent) {
    match Envelope::json(KIND_INBOX_EVENT, &ev) {
        Ok(envelope) => {
            if let Err(e) = bus.messaging.publish(&Subject::inbox_events(), envelope).await {
                tracing::warn!("could not publish an inbox event, delivering it locally: {e}");
                let _ = local.send(ev);
            }
        }
        Err(e) => {
            tracing::warn!("an inbox event cannot go on the bus ({e}); delivering it locally");
            let _ = local.send(ev);
        }
    }
}

async fn publish_app(bus: &Bus, local: &broadcast::Sender<AppEvent>, ev: AppEvent) {
    let subject = Subject::app_events(ev.app_id());
    match Envelope::json(KIND_APP_EVENT, &ev) {
        Ok(envelope) => {
            if let Err(e) = bus.messaging.publish(&subject, envelope).await {
                tracing::warn!("could not publish an app event, delivering it locally: {e}");
                let _ = local.send(ev);
            }
        }
        Err(e) => {
            tracing::warn!("an app event cannot go on the bus ({e}); delivering it locally");
            let _ = local.send(ev);
        }
    }
}

async fn publish_integration(bus: &Bus, local: &broadcast::Sender<IntegrationChanged>, ev: IntegrationChanged) {
    match Envelope::json(KIND_INTEGRATION_CHANGED, &ev) {
        Ok(envelope) => {
            if let Err(e) = bus.messaging.publish(&Subject::integration_changed(), envelope).await {
                tracing::warn!("could not publish an integration change, delivering it locally: {e}");
                let _ = local.send(ev);
            }
        }
        Err(e) => {
            tracing::warn!("an integration change cannot go on the bus ({e}); delivering it locally");
            let _ = local.send(ev);
        }
    }
}

async fn publish_skill(bus: &Bus, local: &broadcast::Sender<SkillChanged>, ev: SkillChanged) {
    match Envelope::json(KIND_SKILL_CHANGED, &ev) {
        Ok(envelope) => {
            if let Err(e) = bus.messaging.publish(&Subject::skill_changed(), envelope).await {
                tracing::warn!("could not publish a skill change, delivering it locally: {e}");
                let _ = local.send(ev);
            }
        }
        Err(e) => {
            tracing::warn!("a skill change cannot go on the bus ({e}); delivering it locally");
            let _ = local.send(ev);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::{SessionFrame, VizierTransport};
    use super::*;
    use crate::schema::{
        ReactionEntry, VizierChannelId, VizierResponse, VizierResponseContent, VizierSession,
    };

    fn session(id: &str) -> VizierSession {
        VizierSession(id.into(), VizierChannelId::System, None)
    }

    fn title(id: &str, text: &str) -> SessionEvent {
        SessionEvent { session: session(id), frame: SessionFrame::Title { title: text.into() } }
    }

    async fn next(rx: &mut broadcast::Receiver<SessionEvent>) -> SessionEvent {
        tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .expect("an event in time")
            .expect("an open channel")
    }

    #[tokio::test]
    async fn two_subscribers_each_get_a_frame_once_and_in_order() {
        let transport = VizierTransport::new();
        let mut a = transport.subscribe_session_events();
        let mut b = transport.subscribe_session_events();
        for i in 0..20 {
            transport.publish_session_event(title("s", &i.to_string()));
        }
        for rx in [&mut a, &mut b] {
            for i in 0..20 {
                match next(rx).await.frame {
                    SessionFrame::Title { title } => assert_eq!(title, i.to_string()),
                    other => panic!("{other:?}"),
                }
            }
            assert!(rx.try_recv().is_err(), "an event was delivered twice");
        }
    }

    #[tokio::test]
    async fn frames_survive_the_trip_through_the_bus() {
        let transport = VizierTransport::new();
        let mut rx = transport.subscribe_session_events();
        let response = VizierResponse {
            content: VizierResponseContent::Message { content: "hi".into(), stats: None },
            history_uid: Some("uid-1".into()),
            resumed: true,
            ..Default::default()
        };
        transport.publish_session_event(SessionEvent {
            session: session("s"),
            frame: SessionFrame::Response(response),
        });
        transport.publish_session_event(SessionEvent {
            session: session("s"),
            frame: SessionFrame::Reactions { history_uid: "uid-1".into(), reactions: Vec::<ReactionEntry>::new() },
        });
        let first = next(&mut rx).await;
        assert_eq!(first.session, session("s"));
        let SessionFrame::Response(r) = first.frame else { panic!("expected a response") };
        assert_eq!(r.history_uid.as_deref(), Some("uid-1"));
        assert!(r.resumed);
        assert!(matches!(next(&mut rx).await.frame, SessionFrame::Reactions { .. }));
    }

    #[tokio::test]
    async fn a_lagging_subscriber_loses_events_and_carries_on() {
        let transport = VizierTransport::new();
        let mut slow = transport.subscribe_session_events();
        for i in 0..(super::super::SESSION_EVENTS_CAPACITY + 200) {
            transport.publish_session_event(title("s", &i.to_string()));
        }
        // Let the pump drain its outbox into the broadcast before reading.
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(matches!(slow.recv().await, Err(broadcast::error::RecvError::Lagged(_))));
        // It keeps working afterwards.
        transport.publish_session_event(title("s", "after"));
        loop {
            if let SessionFrame::Title { title } = next(&mut slow).await.frame
                && title == "after"
            {
                break;
            }
        }
    }

    #[tokio::test]
    async fn an_integration_change_reaches_every_subscriber() {
        let transport = VizierTransport::new();
        let mut a = transport.subscribe_integration_changes();
        let mut b = transport.subscribe_integration_changes();
        transport.publish_integration_change(IntegrationChanged {
            integration_id: "int-1".into(),
            family: crate::schema::IntegrationFamily::Mcp,
            agents: vec!["alpha".into()],
        });
        for rx in [&mut a, &mut b] {
            let got = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await.unwrap().unwrap();
            assert_eq!(got.integration_id, "int-1");
            assert_eq!(got.agents, vec!["alpha".to_string()]);
        }
    }

    fn setup_event() -> InboxEvent {
        InboxEvent::Setup {
            state: crate::setup::SetupState {
                agent_id: "scout".into(),
                name: "Scout".into(),
                phase: crate::setup::SetupPhase::Downloading,
                message: "BGE small".into(),
                error: None,
                downloads: vec![],
                // `owner_id` is `serde(skip)` on the state; it must still survive the bus.
                owner_id: None,
            },
            owner_id: Some("u-ana".into()),
        }
    }

    #[tokio::test]
    async fn an_inbox_event_reaches_every_subscriber_through_the_bus_with_its_owner() {
        let transport = VizierTransport::new();
        let mut a = transport.subscribe_inbox_events();
        let mut b = transport.subscribe_inbox_events();
        transport.publish_inbox_event(setup_event());
        transport.publish_inbox_event(InboxEvent::Read { user_id: "u1".into(), id: Some(4), read: true });
        transport.publish_inbox_event(InboxEvent::SetupCleared { agent_id: "scout".into() });
        for rx in [&mut a, &mut b] {
            let first = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await.unwrap().unwrap();
            let InboxEvent::Setup { state, owner_id } = first else { panic!("expected setup first") };
            assert_eq!(state.agent_id, "scout");
            assert_eq!(owner_id.as_deref(), Some("u-ana"));
            let second = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await.unwrap().unwrap();
            assert!(matches!(second, InboxEvent::Read { id: Some(4), read: true, .. }));
            let third = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await.unwrap().unwrap();
            assert!(matches!(third, InboxEvent::SetupCleared { .. }));
            assert!(rx.try_recv().is_err(), "an event was delivered twice");
        }
    }

    #[tokio::test]
    async fn a_created_row_keeps_its_source_session_across_the_bus() {
        use crate::schema::{NotificationCategory, NotificationItem, NotificationTone};
        let transport = VizierTransport::new();
        let mut rx = transport.subscribe_inbox_events();
        let session = session("s");
        let item = NotificationItem {
            id: 9,
            at: crate::time::now(),
            agent_id: "a".into(),
            category: NotificationCategory::ChatReply,
            tone: NotificationTone::Default,
            text: "Replied in your conversation.".into(),
            href: "/a/chat/s".into(),
            read: false,
            title: None,
            excerpt: Some("hello".into()),
            // `serde(skip)`: lost on the wire, which is why the event carries it separately.
            source_session: Some(session.clone()),
        };
        transport.publish_inbox_event(InboxEvent::Created {
            item,
            audience: Some("u1".into()),
            source_session: Some(session.clone()),
            author: None,
        });
        let got = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await.unwrap().unwrap();
        let InboxEvent::Created { item, audience, source_session, .. } = got else { panic!("expected created") };
        assert_eq!(item.id, 9);
        assert_eq!(item.excerpt.as_deref(), Some("hello"));
        assert!(item.source_session.is_none());
        assert_eq!(audience.as_deref(), Some("u1"));
        assert_eq!(source_session, Some(session));
    }

    #[test]
    fn without_a_runtime_inbox_events_still_reach_local_subscribers() {
        let transport = VizierTransport::new();
        let mut rx = transport.subscribe_inbox_events();
        transport.publish_inbox_event(InboxEvent::Stale { user: None, agent_id: Some("a".into()) });
        assert!(matches!(rx.try_recv().unwrap(), InboxEvent::Stale { .. }));
    }

    #[tokio::test]
    async fn a_lagging_inbox_subscriber_loses_events_and_carries_on() {
        let transport = VizierTransport::new();
        let mut slow = transport.subscribe_inbox_events();
        for i in 0..(super::super::INBOX_EVENTS_CAPACITY + 100) {
            transport.publish_inbox_event(InboxEvent::SetupCleared { agent_id: i.to_string() });
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(matches!(slow.recv().await, Err(broadcast::error::RecvError::Lagged(_))));
        transport.publish_inbox_event(InboxEvent::SetupCleared { agent_id: "after".into() });
        loop {
            let got = tokio::time::timeout(Duration::from_secs(5), slow.recv()).await.unwrap().unwrap();
            if matches!(&got, InboxEvent::SetupCleared { agent_id } if agent_id == "after") {
                break;
            }
        }
    }

    #[tokio::test]
    async fn an_app_event_reaches_every_subscriber_through_the_bus() {
        let transport = VizierTransport::new();
        let mut a = transport.subscribe_app_events();
        let mut b = transport.subscribe_app_events();
        let event = crate::apps::events::AppEvent::VersionSaved { app_id: "ap_1".into(), version: 2 };
        transport.publish_app_event(event.clone());
        for rx in [&mut a, &mut b] {
            let got = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await.unwrap().unwrap();
            assert_eq!(got, event);
            assert!(rx.try_recv().is_err(), "an event was delivered twice");
        }
    }

    fn delta(id: &str, text: &str) -> SessionEvent {
        SessionEvent {
            session: session(id),
            frame: SessionFrame::Response(VizierResponse {
                content: VizierResponseContent::Thinking(text.into()),
                ..Default::default()
            }),
        }
    }

    fn text_of(ev: &SessionEvent) -> String {
        match &ev.frame {
            SessionFrame::Response(VizierResponse { content: VizierResponseContent::Thinking(t), .. }) => t.clone(),
            SessionFrame::Title { title } => title.clone(),
            other => panic!("{other:?}"),
        }
    }

    /// Two nodes on one bus, each with its own pump, and a raw view of what crosses the bus.
    async fn two_nodes() -> (VizierTransport, VizierTransport, vizier_schema::Subscription) {
        let shared = vizier_schema::InProcess::new();
        let node = || VizierTransport { bus: shared.bus(), shared_bus: true, ..VizierTransport::new() };
        let (a, b) = (node(), node());
        let wire = shared.bus().messaging.subscribe(SubjectPattern::parse("session.>").unwrap()).await.unwrap();
        // Both pumps subscribe from a task of their own; let them.
        let _ = (a.subscribe_session_events(), b.subscribe_session_events());
        tokio::time::sleep(Duration::from_millis(100)).await;
        (a, b, wire)
    }

    #[tokio::test]
    async fn deltas_reach_this_node_one_by_one_and_other_nodes_in_one_batch() {
        let (a, b, mut wire) = two_nodes().await;
        let mut here = a.subscribe_session_events();
        let mut there = b.subscribe_session_events();
        for i in 0..5 {
            a.publish_session_event(delta("s", &i.to_string()));
        }
        // This node's subscribers have each delta before anything crossed the bus.
        for i in 0..5 {
            assert_eq!(text_of(&next(&mut here).await), i.to_string());
        }
        assert!(wire.try_recv().is_none(), "deltas are held for the batch");
        // A frame that is not a delta sends the held ones first.
        a.publish_session_event(title("s", "done"));
        assert_eq!(text_of(&next(&mut here).await), "done");

        let (_, batch) = tokio::time::timeout(Duration::from_secs(5), wire.recv()).await.unwrap().unwrap();
        assert_eq!(batch.kind, KIND_SESSION_EVENTS);
        assert_eq!(batch.decode::<Vec<SessionEvent>>().unwrap().len(), 5);
        let (_, single) = tokio::time::timeout(Duration::from_secs(5), wire.recv()).await.unwrap().unwrap();
        assert_eq!(single.kind, KIND_SESSION_EVENT);

        // The other node gets every frame, once, in order.
        let mut seen = vec![];
        for _ in 0..6 {
            seen.push(text_of(&next(&mut there).await));
        }
        assert_eq!(seen, ["0", "1", "2", "3", "4", "done"]);
        assert!(there.try_recv().is_err(), "an event was delivered twice");
        // And this node never hears its own events back.
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(here.try_recv().is_err(), "a node got its own event back from the bus");
    }

    #[tokio::test]
    async fn held_deltas_go_after_the_batch_window_on_their_own() {
        let (a, b, mut wire) = two_nodes().await;
        let mut there = b.subscribe_session_events();
        let sent = tokio::time::Instant::now();
        for i in 0..3 {
            a.publish_session_event(delta("s", &i.to_string()));
        }
        let (_, batch) = tokio::time::timeout(Duration::from_secs(5), wire.recv()).await.unwrap().unwrap();
        assert!(sent.elapsed() >= DELTA_BATCH, "sent before the window closed");
        assert_eq!(batch.kind, KIND_SESSION_EVENTS);
        for i in 0..3 {
            assert_eq!(text_of(&next(&mut there).await), i.to_string());
        }
    }

    #[tokio::test]
    async fn deltas_of_two_sessions_keep_each_sessions_order() {
        let (a, b, _wire) = two_nodes().await;
        let mut there = b.subscribe_session_events();
        a.publish_session_event(delta("s1", "a"));
        a.publish_session_event(delta("s2", "x"));
        a.publish_session_event(delta("s1", "b"));
        a.publish_session_event(title("s2", "y"));
        let mut s1 = vec![];
        let mut s2 = vec![];
        for _ in 0..4 {
            let ev = next(&mut there).await;
            if ev.session == session("s1") { s1.push(text_of(&ev)) } else { s2.push(text_of(&ev)) }
        }
        assert_eq!(s1, ["a", "b"]);
        assert_eq!(s2, ["x", "y"]);
    }

    #[test]
    fn without_a_runtime_events_still_reach_local_subscribers() {
        let transport = VizierTransport::new();
        // `subscribe` outside a runtime cannot start the pump; publish falls back to local delivery.
        let mut rx = transport.subscribe_session_events();
        transport.publish_session_event(title("s", "x"));
        assert!(matches!(rx.try_recv().unwrap().frame, SessionFrame::Title { .. }));
    }
}
