//! Semantic embedding pre-classifier for collection topic routing.
//!
//! Runs before the LLM reader as a cheap first tier: clear topic matches (and clear non-matches
//! when no follow-up is possible) return immediately; ambiguous messages and short follow-ups
//! return `None` so the caller escalates to the LLM reader.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use parking_lot::Mutex;

use crate::collections::reader::{MESSAGE_MAX_CHARS, Reading};
use crate::embedding::VizierEmbeddingModel;

/// Minimum cosine similarity to accept a topic match without asking the LLM reader.
pub const MATCH_THRESHOLD: f64 = 0.72;

/// Minimum gap between the top two topic scores to avoid escalating an ambiguous match.
pub const MARGIN_THRESHOLD: f64 = 0.08;

/// Maximum cosine similarity below which a first message (no prior route to follow up on)
/// is treated as clearly unrelated to every topic.
pub const NON_MATCH_THRESHOLD: f64 = 0.25;

/// Short messages when a prior route exists are likely follow-ups ("ok, go on", "lanjut")
/// and should be judged by the LLM reader with conversation context.
const FOLLOW_UP_MIN_CHARS: usize = 20;
const FOLLOW_UP_MIN_WORDS: usize = 4;

/// Maximum number of topic vectors kept in memory per agent.
pub const MAX_CACHED_TOPICS: usize = 256;

struct CacheState {
    vectors: HashMap<String, Vec<f64>>,
    order: VecDeque<String>,
    capacity: usize,
}

impl Default for CacheState {
    fn default() -> Self {
        Self {
            vectors: HashMap::new(),
            order: VecDeque::new(),
            capacity: MAX_CACHED_TOPICS,
        }
    }
}

/// Cached topic vectors so steady-state turns only embed the incoming message.
#[derive(Default, Clone)]
pub struct TopicEmbeddingCache {
    state: Arc<Mutex<CacheState>>,
}

impl TopicEmbeddingCache {
    pub fn new() -> Self {
        Self::default()
    }

    #[cfg(test)]
    fn with_capacity(capacity: usize) -> Self {
        Self {
            state: Arc::new(Mutex::new(CacheState {
                vectors: HashMap::new(),
                order: VecDeque::new(),
                capacity,
            })),
        }
    }

    fn get(&self, topic: &str) -> Option<Vec<f64>> {
        self.state.lock().vectors.get(topic).cloned()
    }

    fn insert(&self, topic: String, vector: Vec<f64>) {
        let mut state = self.state.lock();
        if state.capacity == 0 {
            return;
        }
        if let Some(existing) = state.vectors.get_mut(&topic) {
            *existing = vector;
            return;
        }
        while state.vectors.len() >= state.capacity {
            let Some(oldest) = state.order.pop_front() else {
                break;
            };
            state.vectors.remove(&oldest);
        }
        state.order.push_back(topic.clone());
        state.vectors.insert(topic, vector);
    }
}

fn is_likely_follow_up(message: &str) -> bool {
    let trimmed = message.trim();
    trimmed.chars().count() < FOLLOW_UP_MIN_CHARS
        || trimmed.split_whitespace().count() < FOLLOW_UP_MIN_WORDS
}

fn cosine_similarity(a: &[f64], b: &[f64]) -> Option<f64> {
    if a.len() != b.len() || a.is_empty() {
        return None;
    }
    let mut dot = 0.0;
    let mut norm_a = 0.0;
    let mut norm_b = 0.0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        dot += x * y;
        norm_a += x * x;
        norm_b += y * y;
    }
    let denom = norm_a.sqrt() * norm_b.sqrt();
    if denom == 0.0 || !denom.is_finite() {
        return None;
    }
    let sim = dot / denom;
    sim.is_finite().then_some(sim)
}

/// Try to classify `message` against `topics` using embedding similarity.
///
/// Returns `Some(Reading)` only when confidence is high; returns `None` when the caller should
/// escalate to the LLM reader (ambiguous scores, likely follow-up, or embedding error).
pub async fn classify(
    embedder: &(dyn VizierEmbeddingModel + Sync),
    cache: &TopicEmbeddingCache,
    topics: &[String],
    message: &str,
    allow_follow_up: bool,
    has_last: bool,
) -> Option<Reading> {
    if topics.is_empty() || message.trim().is_empty() {
        return None;
    }
    if allow_follow_up && has_last && is_likely_follow_up(message) {
        return None;
    }

    let cut_message: String = message.chars().take(MESSAGE_MAX_CHARS).collect();
    let mut missing_topics: Vec<String> = Vec::new();
    for topic in topics {
        if cache.get(topic).is_none() && !missing_topics.contains(topic) {
            missing_topics.push(topic.clone());
        }
    }

    let mut to_embed = Vec::with_capacity(1 + missing_topics.len());
    to_embed.push(cut_message);
    to_embed.extend(missing_topics.iter().cloned());

    let vectors = match embedder.embed_texts(to_embed).await {
        Ok(v) if v.len() == 1 + missing_topics.len() => v,
        Ok(_) => return None,
        Err(e) => {
            tracing::debug!("semantic topic pre-classifier failed, escalating to reader: {e}");
            return None;
        }
    };

    let mut vectors = vectors.into_iter();
    let message_vec = vectors.next()?;
    for (topic, vec) in missing_topics.into_iter().zip(vectors) {
        cache.insert(topic, vec);
    }

    let mut best_idx = 0usize;
    let mut best_score = f64::NEG_INFINITY;
    let mut second_score = f64::NEG_INFINITY;

    for (i, topic) in topics.iter().enumerate() {
        let topic_vec = cache.get(topic)?;
        let score = cosine_similarity(&message_vec, &topic_vec)?;
        if score > best_score {
            second_score = best_score;
            best_score = score;
            best_idx = i;
        } else if score > second_score {
            second_score = score;
        }
    }

    if best_score >= MATCH_THRESHOLD
        && (topics.len() == 1 || best_score - second_score >= MARGIN_THRESHOLD)
    {
        return Some(Reading::Topic(best_idx + 1));
    }

    if !has_last && best_score < NON_MATCH_THRESHOLD {
        return Some(Reading::None);
    }

    None
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use anyhow::Result;

    use super::*;

    struct MapEmbedder {
        vectors: HashMap<String, Vec<f64>>,
        calls: AtomicUsize,
        embedded_count: AtomicUsize,
    }

    impl MapEmbedder {
        fn new(entries: Vec<(&str, Vec<f64>)>) -> Self {
            Self {
                vectors: entries
                    .into_iter()
                    .map(|(k, v)| (k.to_string(), v))
                    .collect(),
                calls: AtomicUsize::new(0),
                embedded_count: AtomicUsize::new(0),
            }
        }
    }

    #[async_trait::async_trait]
    impl VizierEmbeddingModel for MapEmbedder {
        async fn embed_text(&self, text: &str) -> Result<Vec<f64>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.embedded_count.fetch_add(1, Ordering::SeqCst);
            self.vectors
                .get(text)
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("missing vector for {text}"))
        }

        async fn embed_texts(&self, documents: Vec<String>) -> Result<Vec<Vec<f64>>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.embedded_count.fetch_add(documents.len(), Ordering::SeqCst);
            documents
                .iter()
                .map(|d| {
                    self.vectors
                        .get(d)
                        .cloned()
                        .ok_or_else(|| anyhow::anyhow!("missing vector for {d}"))
                })
                .collect()
        }
    }

    #[tokio::test]
    async fn high_confidence_match_skips_reader() {
        let embedder = MapEmbedder::new(vec![
            ("writing or reviewing code", vec![1.0, 0.0]),
            ("legal or contract questions", vec![0.0, 1.0]),
            ("please review this rust function for bugs", vec![0.95, 0.1]),
        ]);
        let cache = TopicEmbeddingCache::new();
        let topics = vec![
            "writing or reviewing code".into(),
            "legal or contract questions".into(),
        ];

        let reading = classify(
            &embedder,
            &cache,
            &topics,
            "please review this rust function for bugs",
            true,
            false,
        )
        .await;
        assert_eq!(reading, Some(Reading::Topic(1)));
        assert_eq!(embedder.embedded_count.load(Ordering::SeqCst), 3);

        // Second call reuses cached topic vectors and only embeds the message.
        let reading2 = classify(
            &embedder,
            &cache,
            &topics,
            "please review this rust function for bugs",
            true,
            true,
        )
        .await;
        assert_eq!(reading2, Some(Reading::Topic(1)));
        assert_eq!(embedder.embedded_count.load(Ordering::SeqCst), 4);
    }

    #[tokio::test]
    async fn ambiguous_margin_escalates_to_reader() {
        let embedder = MapEmbedder::new(vec![
            ("code", vec![1.0, 0.0]),
            ("legal", vec![0.8, 0.6]),
            ("review this software license compliance code", vec![0.95, 0.31]),
        ]);
        let cache = TopicEmbeddingCache::new();
        let topics = vec!["code".into(), "legal".into()];

        let reading = classify(
            &embedder,
            &cache,
            &topics,
            "review this software license compliance code",
            true,
            false,
        )
        .await;
        assert_eq!(reading, None);
    }

    #[tokio::test]
    async fn short_follow_up_with_prior_route_escalates() {
        let embedder = MapEmbedder::new(vec![
            ("code", vec![1.0, 0.0]),
            ("ok, go on", vec![1.0, 0.0]),
        ]);
        let cache = TopicEmbeddingCache::new();
        let topics = vec!["code".into()];

        let reading = classify(&embedder, &cache, &topics, "ok, go on", true, true).await;
        assert_eq!(reading, None);
        assert_eq!(embedder.calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn clearly_unrelated_first_message_returns_none_reading() {
        let embedder = MapEmbedder::new(vec![
            ("writing or reviewing code", vec![1.0, 0.0]),
            ("what should I cook for dinner tonight?", vec![0.0, 1.0]),
        ]);
        let cache = TopicEmbeddingCache::new();
        let topics = vec!["writing or reviewing code".into()];

        // First message (has_last = false): clearly unrelated -> Reading::None without LLM call.
        let reading = classify(
            &embedder,
            &cache,
            &topics,
            "what should I cook for dinner tonight?",
            true,
            false,
        )
        .await;
        assert_eq!(reading, Some(Reading::None));

        // With a prior route (has_last = true): escalate so LLM can check if it's a follow-up.
        let reading_with_last = classify(
            &embedder,
            &cache,
            &topics,
            "what should I cook for dinner tonight?",
            true,
            true,
        )
        .await;
        assert_eq!(reading_with_last, None);
    }

    #[test]
    fn cache_evicts_oldest_entries_at_capacity() {
        let cache = TopicEmbeddingCache::with_capacity(2);
        cache.insert("a".into(), vec![1.0]);
        cache.insert("b".into(), vec![2.0]);
        assert_eq!(cache.get("a"), Some(vec![1.0]));
        assert_eq!(cache.get("b"), Some(vec![2.0]));

        // Updating an existing key does not evict anything.
        cache.insert("a".into(), vec![1.5]);
        assert_eq!(cache.get("a"), Some(vec![1.5]));
        assert_eq!(cache.get("b"), Some(vec![2.0]));

        // Inserting a third distinct key evicts the oldest ("a").
        cache.insert("c".into(), vec![3.0]);
        assert_eq!(cache.get("a"), None);
        assert_eq!(cache.get("b"), Some(vec![2.0]));
        assert_eq!(cache.get("c"), Some(vec![3.0]));
    }
}
