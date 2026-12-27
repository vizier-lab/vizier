//! The sentences of a call that are said but not yet sent, oldest first.
//!
//! Recognition takes as long as it takes, and a later sentence may be ready first. Only the front
//! of the queue is ever sent, so the agent reads them in the order they were said.

use std::collections::VecDeque;

use crate::schema::{VizierAttachment, VizierRequest};

/// One finished sentence.
pub struct Sentence {
    /// The client's own id for it.
    pub id: String,
    /// The message it will be, checked already, still without its words.
    pub request: VizierRequest,
    pub recording: VizierAttachment,
    /// How long the recording is.
    pub audio_ms: u64,
    /// It takes along what its end frame carried.
    pub carried: bool,
}

/// What recognition made of a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Words {
    Text(String),
    /// Nothing intelligible.
    Nothing,
    Failed(String),
}

struct Entry {
    ticket: u64,
    sentence: Sentence,
    words: Option<Words>,
}

#[derive(Default)]
pub struct Waiting {
    entries: VecDeque<Entry>,
    last_ticket: u64,
}

impl Waiting {
    /// Add a sentence at the back. The ticket names it even when a client reuses an id.
    pub fn push(&mut self, sentence: Sentence) -> u64 {
        self.last_ticket += 1;
        self.entries.push_back(Entry { ticket: self.last_ticket, sentence, words: None });
        self.last_ticket
    }

    /// The oldest sentence the client calls `id` that still has no words.
    pub fn unheard(&self, id: &str) -> Option<(u64, u64)> {
        self.entries
            .iter()
            .find(|e| e.sentence.id == id && e.words.is_none())
            .map(|e| (e.ticket, e.sentence.audio_ms))
    }

    /// Give a sentence its words, once. `false` when it is not waiting for any.
    pub fn settle(&mut self, ticket: u64, words: Words) -> bool {
        match self.entries.iter_mut().find(|e| e.ticket == ticket && e.words.is_none()) {
            Some(entry) => {
                entry.words = Some(words);
                true
            }
            None => false,
        }
    }

    /// The front sentence, if its words are known.
    pub fn take_ready(&mut self) -> Option<(Sentence, Words)> {
        self.entries.front()?.words.as_ref()?;
        let entry = self.entries.pop_front()?;
        entry.words.map(|words| (entry.sentence, words))
    }

    /// Drop every sentence, returning them.
    pub fn clear(&mut self) -> Vec<Sentence> {
        self.entries.drain(..).map(|entry| entry.sentence).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::VizierAttachmentContent;

    fn sentence(id: &str) -> Sentence {
        Sentence {
            id: id.into(),
            request: VizierRequest::default(),
            recording: VizierAttachment {
                filename: format!("{id}.wav"),
                content: VizierAttachmentContent::Local(format!("/files/{id}")),
            },
            audio_ms: 1_000,
            carried: false,
        }
    }

    fn drain(queue: &mut Waiting) -> Vec<(String, Words)> {
        std::iter::from_fn(|| queue.take_ready()).map(|(s, w)| (s.id, w)).collect()
    }

    #[test]
    fn words_that_arrive_out_of_order_leave_in_order() {
        let mut queue = Waiting::default();
        let (one, two) = (queue.push(sentence("u-1")), queue.push(sentence("u-2")));
        assert!(queue.settle(two, Words::Text("second".into())));
        assert!(queue.take_ready().is_none(), "the first is still being recognised");
        assert!(queue.settle(one, Words::Text("first".into())));
        assert_eq!(
            drain(&mut queue),
            [("u-1".into(), Words::Text("first".into())), ("u-2".into(), Words::Text("second".into()))]
        );
    }

    #[test]
    fn a_failure_in_front_lets_the_next_one_through() {
        let mut queue = Waiting::default();
        let (one, two) = (queue.push(sentence("u-1")), queue.push(sentence("u-2")));
        queue.settle(two, Words::Text("second".into()));
        queue.settle(one, Words::Failed("no".into()));
        assert_eq!(drain(&mut queue).len(), 2);
    }

    #[test]
    fn a_reused_id_or_a_second_answer_changes_nothing() {
        let mut queue = Waiting::default();
        let (one, two) = (queue.push(sentence("u-1")), queue.push(sentence("u-1")));
        assert_ne!(one, two);
        assert_eq!(queue.unheard("u-1"), Some((one, 1_000)));
        assert!(queue.settle(one, Words::Nothing));
        assert_eq!(queue.unheard("u-1"), Some((two, 1_000)));
        assert_eq!(queue.unheard("u-9"), None);
        assert!(!queue.settle(one, Words::Text("late".into())));
        assert_eq!(drain(&mut queue), [("u-1".into(), Words::Nothing)]);
        assert_eq!(queue.clear().len(), 1);
        assert!(!queue.settle(two, Words::Nothing), "it is gone");
    }
}
