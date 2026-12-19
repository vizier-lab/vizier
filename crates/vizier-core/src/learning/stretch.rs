//! Which part of a chat one reflection reads.

use crate::schema::{SessionHistory, SessionHistoryContent};

/// The part of a chat to learn from, with the conversation needed to understand it.
#[derive(Debug, Clone)]
pub struct Stretch {
    /// The conversation as the agent had it: from the last checkpoint before the new part up to
    /// where this reflection stops.
    pub history: Vec<SessionHistory>,
    /// That checkpoint's summary.
    pub handover: Option<String>,
    /// Where in `history` the new part begins.
    pub new_from: usize,
    /// The `seq` the chat is reflected on up to, once this succeeds.
    pub read_to: i64,
    /// More of the chat follows the checkpoint this one stops at.
    pub more_left: bool,
    /// It ends at a checkpoint, so nothing still to come changes it.
    pub closed: bool,
}

fn seq(entry: &SessionHistory) -> i64 {
    entry.seq.unwrap_or(0)
}

fn is_checkpoint(entry: &SessionHistory) -> bool {
    matches!(entry.content, SessionHistoryContent::Checkpoint(_))
}

/// Whether the agent did something here, beyond being sent a message or a command.
fn took_part(entry: &SessionHistory) -> bool {
    !matches!(
        entry.content,
        SessionHistoryContent::Request(_)
            | SessionHistoryContent::Checkpoint(_)
            | SessionHistoryContent::Command(_)
    )
}

/// The next part of `rows` to reflect on after `after`: it ends at the first checkpoint, or at
/// the newest entry. `rows` are a chat's entries in `seq` order from the last checkpoint at or
/// before `after`.
///
/// Also returns how far the chat counts as read when there is nothing to do. A part the agent
/// took no part in is left until it does, unless a checkpoint has closed it.
pub fn next_stretch(mut rows: Vec<SessionHistory>, after: i64) -> (i64, Option<Stretch>) {
    let mut start = 0;
    let mut after = after;
    let (first_new, end) = loop {
        let Some(first_new) = rows[start..].iter().position(|e| seq(e) > after) else {
            return (after, None);
        };
        let first_new = start + first_new;
        let end = rows[first_new..]
            .iter()
            .position(is_checkpoint)
            .map(|at| first_new + at);
        if rows[first_new..end.unwrap_or(rows.len())]
            .iter()
            .any(took_part)
        {
            break (first_new, end);
        }
        match end {
            Some(checkpoint) => {
                after = seq(&rows[checkpoint]);
                start = checkpoint;
            }
            None => return (after, None),
        }
    };

    let read_to = end.map_or_else(|| rows.last().map_or(after, seq), |at| seq(&rows[at]));
    let more_left = end.is_some_and(|at| at + 1 < rows.len());
    rows.truncate(end.unwrap_or(rows.len()));
    let history = rows.split_off(start);
    let handover = history.first().and_then(|entry| match &entry.content {
        SessionHistoryContent::Checkpoint(handover) => handover.clone(),
        _ => None,
    });
    (
        after,
        Some(Stretch {
            history,
            handover,
            new_from: first_new - start,
            read_to,
            more_left,
            closed: end.is_some(),
        }),
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::schema::{VizierChannelId, VizierRequest, VizierRequestContent, VizierSession};

    pub(crate) fn session() -> VizierSession {
        VizierSession(
            "a1".into(),
            VizierChannelId::HTTP("ana".into(), "webui".into()),
            Some("t".into()),
        )
    }

    pub(crate) fn request(seq: i64, content: VizierRequestContent) -> SessionHistory {
        entry(
            seq,
            SessionHistoryContent::Request(VizierRequest {
                content,
                ..Default::default()
            }),
        )
    }

    pub(crate) fn entry(seq: i64, content: SessionHistoryContent) -> SessionHistory {
        SessionHistory {
            uid: seq.to_string(),
            vizier_session: session(),
            content,
            timestamp: crate::time::from_millis(1_800_000_000_000),
            reactions: vec![],
            seq: Some(seq),
        }
    }

    fn said(seq: i64, text: &str) -> SessionHistory {
        request(seq, VizierRequestContent::Chat(text.into()))
    }

    fn replied(seq: i64) -> SessionHistory {
        entry(seq, SessionHistoryContent::AssistantMessage("ok".into()))
    }

    fn checkpoint(seq: i64, handover: &str) -> SessionHistory {
        entry(
            seq,
            SessionHistoryContent::Checkpoint(Some(handover.into())),
        )
    }

    fn seqs(stretch: &Stretch) -> (Vec<i64>, i64) {
        (
            stretch.history.iter().map(seq).collect(),
            stretch.history.get(stretch.new_from).map_or(0, seq),
        )
    }

    #[test]
    fn learning_reads_all_of_a_chat_the_first_time_and_only_what_is_new_after() {
        let rows = vec![said(1, "a"), replied(2)];
        let (_, first) = next_stretch(rows, 0);
        let first = first.unwrap();
        assert_eq!(seqs(&first), (vec![1, 2], 1));
        assert_eq!((first.read_to, first.more_left, first.closed), (2, false, false));
        assert_eq!(first.handover, None);

        let rows = vec![said(1, "a"), replied(2), said(5, "b"), replied(6)];
        let (_, second) = next_stretch(rows, 2);
        let second = second.unwrap();
        // The earlier part comes with it, to understand it.
        assert_eq!(seqs(&second), (vec![1, 2, 5, 6], 5));
        assert_eq!(second.read_to, 6);
    }

    #[test]
    fn learning_stops_at_a_checkpoint_and_goes_on_from_it() {
        let rows = || {
            vec![
                said(1, "a"),
                replied(2),
                checkpoint(3, "one"),
                said(4, "b"),
                replied(5),
                checkpoint(6, "two"),
                said(7, "c"),
                replied(8),
            ]
        };

        let (_, first) = next_stretch(rows(), 0);
        let first = first.unwrap();
        assert_eq!(seqs(&first), (vec![1, 2], 1));
        assert_eq!((first.read_to, first.more_left, first.closed), (3, true, true));

        // The store returns from the checkpoint read to.
        let (_, second) = next_stretch(rows().split_off(2), 3);
        let second = second.unwrap();
        assert_eq!(seqs(&second), (vec![3, 4, 5], 4));
        assert_eq!(second.handover.as_deref(), Some("one"));
        assert_eq!((second.read_to, second.more_left), (6, true));

        let (_, third) = next_stretch(rows().split_off(5), 6);
        let third = third.unwrap();
        assert_eq!(seqs(&third), (vec![6, 7, 8], 7));
        assert_eq!((third.read_to, third.more_left), (8, false));
    }

    #[test]
    fn learning_a_checkpoint_right_after_what_was_read_moves_past_it() {
        let rows = vec![said(1, "a"), replied(2), checkpoint(3, "one")];
        let (after, stretch) = next_stretch(rows, 2);
        assert!(stretch.is_none());
        assert_eq!(after, 3);
    }

    #[test]
    fn learning_waits_while_the_agent_only_reads() {
        let silent = |seq| request(seq, VizierRequestContent::SilentRead("chatter".into()));
        let (after, stretch) = next_stretch(vec![said(1, "a"), replied(2), silent(3), silent(4)], 2);
        assert!(stretch.is_none());
        assert_eq!(after, 2, "they are read the next time it takes part");

        let (_, later) = next_stretch(
            vec![said(1, "a"), replied(2), silent(3), silent(4), said(5, "bot?"), replied(6)],
            2,
        );
        assert_eq!(seqs(&later.unwrap()).1, 3);
    }

    #[test]
    fn learning_reads_a_part_where_the_agent_chimed_in_on_a_silent_read() {
        let silent = |seq| request(seq, VizierRequestContent::SilentRead("chatter".into()));
        let (_, stretch) = next_stretch(vec![said(1, "a"), replied(2), silent(3), replied(4)], 2);
        assert_eq!(seqs(&stretch.unwrap()), (vec![1, 2, 3, 4], 3));
    }

    #[test]
    fn learning_passes_a_closed_part_the_agent_stayed_out_of() {
        let rows = vec![
            request(1, VizierRequestContent::SilentRead("chatter".into())),
            entry(2, SessionHistoryContent::Command("checkpoint".into())),
            checkpoint(3, "one"),
            said(4, "b"),
            replied(5),
        ];
        let (after, stretch) = next_stretch(rows, 0);
        assert_eq!(after, 3);
        assert_eq!(seqs(&stretch.unwrap()), (vec![3, 4, 5], 4));
    }

    #[test]
    fn learning_has_nothing_to_do_with_nothing_new() {
        assert_eq!(next_stretch(vec![], 0).0, 0);
        let (after, stretch) = next_stretch(vec![said(1, "a"), replied(2)], 2);
        assert!(stretch.is_none());
        assert_eq!(after, 2);
    }
}
