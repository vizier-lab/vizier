//! A failed model is paused for all collection models, in memory, until the pause ends or an
//! agent restarts on this node.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use tokio::time::Instant;

use crate::config::provider::ProviderId;

/// How long a model that failed is passed over.
pub const PAUSE: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Default)]
pub struct ModelPauses {
    ends: Arc<Mutex<HashMap<(ProviderId, String), Instant>>>,
}

impl ModelPauses {
    pub fn pause(&self, provider: &ProviderId, model: &str) {
        self.ends
            .lock()
            .insert((provider.clone(), model.to_string()), Instant::now() + PAUSE);
    }

    pub fn is_paused(&self, provider: &ProviderId, model: &str) -> bool {
        let mut ends = self.ends.lock();
        let key = (provider.clone(), model.to_string());
        match ends.get(&key).copied() {
            Some(at) if at > Instant::now() => true,
            Some(_) => {
                ends.remove(&key);
                false
            }
            None => false,
        }
    }

    /// Forget every pause, as an agent restart does on this node.
    pub fn clear(&self) {
        self.ends.lock().clear();
    }

    /// Forget the pauses of one provider's models, as changing its credentials does.
    pub fn clear_provider(&self, provider: &ProviderId) {
        self.ends.lock().retain(|(p, _), _| p != provider);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn a_pause_lasts_five_minutes_and_ends() {
        let pauses = ModelPauses::default();
        let provider = ProviderId::new_static("openai");
        assert!(!pauses.is_paused(&provider, "m"));
        pauses.pause(&provider, "m");
        assert!(pauses.is_paused(&provider, "m"));
        assert!(!pauses.is_paused(&provider, "other"));
        tokio::time::advance(Duration::from_secs(5 * 60 - 1)).await;
        assert!(pauses.is_paused(&provider, "m"));
        tokio::time::advance(Duration::from_secs(1)).await;
        assert!(!pauses.is_paused(&provider, "m"));
    }

    #[tokio::test(start_paused = true)]
    async fn clear_and_clear_provider_forget_the_right_pauses() {
        let pauses = ModelPauses::default();
        let first = ProviderId::new_static("openai");
        let second = ProviderId::new_static("anthropic");
        pauses.pause(&first, "a");
        pauses.pause(&second, "b");
        pauses.clear_provider(&first);
        assert!(!pauses.is_paused(&first, "a"));
        assert!(pauses.is_paused(&second, "b"));
        pauses.clear();
        assert!(!pauses.is_paused(&second, "b"));
    }
}
