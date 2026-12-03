//! A queue per chat. The reader's event loop only accepts a message and hands it to its chat's
//! queue; fetching the file it carries and sending it to the agent happen on the chat's own
//! task. So a slow message (a large picture or video) holds back the messages of its own chat,
//! which must wait for it to keep their order, and never the event loop or another chat.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use parking_lot::Mutex;
use tokio::sync::mpsc;

type Work<J> = Arc<dyn Fn(J) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

pub(super) struct ChatQueues<J> {
    work: Work<J>,
    /// One sender per chat seen on this connection; its task ends once the sender is dropped
    /// and what was queued is done.
    senders: Mutex<HashMap<String, mpsc::UnboundedSender<J>>>,
}

impl<J: Send + 'static> ChatQueues<J> {
    /// `work` handles one job; the jobs of a chat are handed to it one at a time, in order.
    pub(super) fn new<F, Fut>(work: F) -> Self
    where
        F: Fn(J) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        Self {
            work: Arc::new(move |job| Box::pin(work(job))),
            senders: Mutex::new(HashMap::new()),
        }
    }

    /// Queue `job` behind the earlier jobs of `chat`, starting the chat's task if it has none.
    pub(super) fn push(&self, chat: &str, job: J) {
        let mut senders = self.senders.lock();
        let job = match senders.get(chat) {
            Some(sender) => match sender.send(job) {
                Ok(()) => return,
                // The task is gone; start another.
                Err(mpsc::error::SendError(job)) => job,
            },
            None => job,
        };
        let (sender, mut jobs) = mpsc::unbounded_channel::<J>();
        let work = self.work.clone();
        tokio::spawn(async move {
            while let Some(job) = jobs.recv().await {
                work(job).await;
            }
        });
        let _ = sender.send(job);
        senders.insert(chat.to_string(), sender);
    }

    /// Let every chat's task end once it has done what is queued.
    pub(super) fn clear(&self) {
        self.senders.lock().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn a_slow_chat_holds_back_only_its_own_messages_and_keeps_their_order() {
        let (done_tx, mut done) = mpsc::unbounded_channel::<&'static str>();
        let queues = ChatQueues::new(move |(name, wait): (&'static str, u64)| {
            let done = done_tx.clone();
            async move {
                tokio::time::sleep(Duration::from_millis(wait)).await;
                let _ = done.send(name);
            }
        });

        queues.push("a", ("a1 slow", 200));
        queues.push("a", ("a2", 0));
        queues.push("b", ("b1", 0));

        let mut order = vec![];
        for _ in 0..3 {
            order.push(done.recv().await.unwrap());
        }
        assert_eq!(order, vec!["b1", "a1 slow", "a2"]);
    }

    #[tokio::test]
    async fn a_cleared_chat_gets_a_new_task() {
        let (done_tx, mut done) = mpsc::unbounded_channel::<u32>();
        let queues = ChatQueues::new(move |n: u32| {
            let done = done_tx.clone();
            async move {
                let _ = done.send(n);
            }
        });
        queues.push("a", 1);
        assert_eq!(done.recv().await, Some(1));
        queues.clear();
        queues.push("a", 2);
        assert_eq!(done.recv().await, Some(2));
    }
}
