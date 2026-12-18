//! The Gmail trigger source: polls each active trigger's mailbox history on its own schedule.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Notify;

use super::{ID, DeliveryMode, include_body, label_ids, poll_interval_secs, query, resolve_delivery};
use crate::{
    addons::google_workspace::{
        self,
        client::{GoogleClient, GoogleError},
        gmail,
        trigger::{jwks::Jwks, push},
    },
    dependencies::VizierDependencies,
    integrations::kinds::google_workspace::ID as ADDON_ID,
    runtime::Gate,
    schema::{
        AttentionReason, Integration, NotificationTone, Trigger,
        trigger::SourceRecord,
    },
    storage::{
        integration::IntegrationStorage,
        trigger::TriggerStorage,
    },
    triggers::{
        self, Intake, TriggerSource,
        accept,
    },
};

pub const TICK_SECS: u64 = 15;
pub const MAX_MESSAGES_PER_PASS: usize = 10;
pub const MAX_API_CALLS_PER_PASS: usize = 100;
pub const RESYNC_MARKER: &str = "history_expired";
/// Renew a watch when less than a day remains, or when it was never registered.
pub const WATCH_RENEW_BEFORE_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct GmailState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    history_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    watch_expires_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    watch_topic: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resync: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_message_at: Option<i64>,
}

impl GmailState {
    fn from_record(record: &SourceRecord) -> Self {
        record
            .state
            .as_ref()
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default()
    }

    fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or_else(|_| json!({}))
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct HistoryList {
    #[serde(default)]
    history: Vec<HistoryRecord>,
    #[serde(default)]
    history_id: Option<String>,
    #[serde(default)]
    next_page_token: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryRecord {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    messages_added: Vec<HistoryAdded>,
}

#[derive(Debug, Clone, Deserialize)]
struct HistoryAdded {
    #[serde(default)]
    message: Option<HistoryMessageRef>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryMessageRef {
    #[serde(default)]
    id: String,
    #[serde(default)]
    label_ids: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct MessageList {
    #[serde(default)]
    messages: Vec<MessageId>,
}

#[derive(Debug, Clone, Deserialize)]
struct MessageId {
    id: String,
}

struct Candidate {
    id: String,
    record_id: Option<String>,
    label_ids: Vec<String>,
}

fn next_run(now: crate::time::Timestamp, interval: u64) -> crate::time::Timestamp {
    now + chrono::Duration::seconds(interval as i64)
}

fn success_record(
    record: &SourceRecord,
    state: GmailState,
    now: crate::time::Timestamp,
    interval: u64,
) -> SourceRecord {
    SourceRecord {
        state: Some(state.to_value()),
        last_run_at: Some(now),
        next_run_at: Some(next_run(now, interval)),
        last_error: None,
        failures: 0,
        failed_at: None,
        ..record.clone()
    }
}

async fn addon_integration(deps: &VizierDependencies, trigger: &Trigger) -> Option<Integration> {
    let addon = deps
        .triggers
        .kinds
        .addon_of(&trigger.kind)
        .unwrap_or(ADDON_ID);
    deps.storage
        .list_agent_integrations(&trigger.agent_id)
        .await
        .ok()?
        .into_iter()
        .find(|integration| integration.kind == addon && integration.enabled)
}

/// The addon's stored connected address for a trigger's agent, used by push verification.
pub async fn connected_account(deps: &VizierDependencies, trigger: &Trigger) -> Option<String> {
    let integration = addon_integration(deps, trigger).await?;
    integration
        .settings
        .get("account")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|account| !account.is_empty())
        .map(str::to_string)
}

/// Clear the stop mark after the integration was connected again. The cursor in `state` is kept.
pub async fn resume_after_reconnect(deps: &VizierDependencies, trigger: &Trigger) -> bool {
    let Ok(record) = deps.storage.source_state(&trigger.id).await else {
        return false;
    };
    if record.failed_at.is_none() {
        return false;
    }
    let Some(integration) = addon_integration(deps, trigger).await else {
        return false;
    };
    if integration.attention.is_some()
        || !integration
            .settings
            .get("refresh_token")
            .and_then(Value::as_str)
            .is_some_and(|token| !token.trim().is_empty())
    {
        return false;
    }
    let resumed = SourceRecord {
        failures: 0,
        failed_at: None,
        last_error: None,
        next_run_at: None,
        ..record
    };
    match deps.storage.save_source_state(&trigger.id, &resumed).await {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!(trigger = %trigger.slug, "could not resume a Gmail trigger: {e}");
            false
        }
    }
}

fn profile_history_id(profile: &Value) -> Result<String, GoogleError> {
    profile
        .get("historyId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or(GoogleError::Transient)
}

async fn record_failure(
    deps: &VizierDependencies,
    trigger: &Trigger,
    record: SourceRecord,
    error: &GoogleError,
) {
    let now = crate::time::now();
    let interval = poll_interval_secs(&trigger.settings);
    let failures = record.failures.saturating_add(1);
    let mut wait = crate::triggers::monitor::backoff(interval, failures);
    if let GoogleError::RateLimited { retry_after_secs } = error {
        wait = wait.max(Duration::from_secs((*retry_after_secs).min(300)));
    }
    let wait = chrono::Duration::from_std(wait)
        .unwrap_or_else(|_| chrono::Duration::seconds(300));
    let needs_person = matches!(error, GoogleError::NeedsAttention);
    let saved = SourceRecord {
        last_run_at: Some(now),
        next_run_at: Some(now + wait),
        last_error: Some(error.to_string()),
        failures,
        failed_at: if needs_person { Some(now) } else { None },
        ..record
    };
    if let Err(e) = deps.storage.save_source_state(&trigger.id, &saved).await {
        tracing::warn!(trigger = %trigger.slug, "could not record a Gmail pass failure: {e}");
    }
    if needs_person {
        notify_stopped(deps, trigger, now).await;
    }
}

/// One notice per hour when a refused grant stops a trigger, naming the agent, the integration
/// and the fixed sentence only.
async fn notify_stopped(deps: &VizierDependencies, trigger: &Trigger, now: crate::time::Timestamp) {
    let Some(integration) = addon_integration(deps, trigger).await else {
        return;
    };
    let reason = integration
        .attention
        .as_deref()
        .and_then(AttentionReason::parse)
        .unwrap_or(AttentionReason::InvalidGrant);
    let Some(audience) = triggers::recipient(deps, trigger).await else {
        return;
    };
    let summary = format!(
        "Trigger \u{201c}{}\u{201d} on {} stopped: {} \u{2014} {}",
        trigger.title,
        trigger.agent_id,
        integration.name,
        reason.message()
    );
    deps.notifications
        .trigger_notice(
            &trigger.agent_id,
            Some(audience),
            format!(
                "trigger_attention:{}:{}:{}",
                trigger.id,
                reason.as_str(),
                now.timestamp() / 3600
            ),
            &trigger.slug,
            &trigger.title,
            summary,
            Some(reason.message().to_string()),
            NotificationTone::Failed,
            now,
        )
        .await;
}

async fn poll_inner(
    deps: &VizierDependencies,
    trigger: &Trigger,
    record: &SourceRecord,
) -> Result<SourceRecord, GoogleError> {
    let now = crate::time::now();
    let interval = poll_interval_secs(&trigger.settings);
    let Some(integration) = addon_integration(deps, trigger).await else {
        return Ok(SourceRecord {
            next_run_at: Some(next_run(now, interval)),
            ..record.clone()
        });
    };
    if integration.attention.is_some() {
        return Ok(SourceRecord {
            next_run_at: Some(next_run(now, interval)),
            ..record.clone()
        });
    }
    let account = integration
        .settings
        .get("account")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let client = GoogleClient::new(deps.clone(), integration);
    let mut state = GmailState::from_record(record);

    let Some(start_history) = state
        .history_id
        .clone()
        .filter(|value| !value.trim().is_empty())
    else {
        let profile = client.get_json("/users/me/profile", &[]).await?;
        client.check_profile_account(&profile).await?;
        state.history_id = Some(profile_history_id(&profile)?);
        return Ok(success_record(record, state, now, interval));
    };

    let history_value = match client
        .get_json(
            "/users/me/history",
            &[
                ("startHistoryId", start_history.as_str()),
                ("historyTypes", "messageAdded"),
                ("maxResults", "100"),
            ],
        )
        .await
    {
        Ok(value) => value,
        Err(GoogleError::NotFound) => {
            let profile = client.get_json("/users/me/profile", &[]).await?;
            client.check_profile_account(&profile).await?;
            state.history_id = Some(profile_history_id(&profile)?);
            state.resync = Some(RESYNC_MARKER.to_string());
            return Ok(success_record(record, state, now, interval));
        }
        Err(error) => return Err(error),
    };

    let history: HistoryList =
        serde_json::from_value(history_value).map_err(|_| GoogleError::Transient)?;
    let query_text = query(&trigger.settings);
    let query_ids: Option<HashSet<String>> = if query_text.trim().is_empty() {
        None
    } else {
        let value = client
            .get_json(
                "/users/me/messages",
                &[("q", query_text.as_str()), ("maxResults", "500")],
            )
            .await?;
        let list: MessageList =
            serde_json::from_value(value).map_err(|_| GoogleError::Transient)?;
        Some(list.messages.into_iter().map(|message| message.id).collect())
    };

    let mut candidates = Vec::new();
    let mut seen = HashSet::new();
    for entry in &history.history {
        for added in &entry.messages_added {
            if let Some(message) = &added.message
                && !message.id.is_empty()
                && seen.insert(message.id.clone())
            {
                candidates.push(Candidate {
                    id: message.id.clone(),
                    record_id: entry.id.clone(),
                    label_ids: message.label_ids.clone(),
                });
            }
        }
    }
    let truncated =
        candidates.len() > MAX_MESSAGES_PER_PASS || history.next_page_token.is_some();
    let wanted_labels = label_ids(&trigger.settings);
    let with_body = include_body(&trigger.settings);
    let mut used_resync = false;
    let mut last_cursor = None;

    for candidate in candidates.into_iter().take(MAX_MESSAGES_PER_PASS) {
        let raw = match gmail::raw_message(&client, &candidate.id).await {
            Ok(raw) => raw,
            Err(GoogleError::NotFound) => {
                accept(
                    deps,
                    trigger,
                    Intake::Ignore {
                        reason: "message gone".into(),
                        delivery_id: Some(format!("gmail:{}", candidate.id)),
                    },
                    None,
                )
                .await
                .map_err(|_| GoogleError::Transient)?;
                if let Some(record_id) = candidate.record_id.clone() {
                    last_cursor = Some(record_id);
                }
                continue;
            }
            Err(error) => return Err(error),
        };
        let labels = if raw.label_ids.is_empty() {
            candidate.label_ids.clone()
        } else {
            raw.label_ids.clone()
        };
        let label_ok = labels
            .iter()
            .any(|label| wanted_labels.iter().any(|wanted| label.eq_ignore_ascii_case(wanted)));
        let query_ok = query_ids
            .as_ref()
            .is_none_or(|ids| ids.contains(&candidate.id));
        let delivery_id = Some(format!("gmail:{}", candidate.id));
        if !label_ok || !query_ok {
            let reason = if !label_ok {
                "filter: label"
            } else {
                "filter: query"
            };
            accept(
                deps,
                trigger,
                Intake::Ignore {
                    reason: reason.into(),
                    delivery_id,
                },
                None,
            )
            .await
            .map_err(|_| GoogleError::Transient)?;
        } else {
            let resync = if used_resync {
                None
            } else {
                state.resync.clone()
            };
            if resync.is_some() {
                used_resync = true;
            }
            let payload = gmail::event_payload(&account, &raw, with_body, resync.as_deref());
            accept(
                deps,
                trigger,
                Intake::Fire {
                    payload,
                    delivery_id,
                },
                None,
            )
            .await
            .map_err(|_| GoogleError::Transient)?;
        }
        if let Some(millis) = raw
            .internal_date
            .as_deref()
            .and_then(|value| value.trim().parse::<i64>().ok())
        {
            state.last_message_at = Some(state.last_message_at.unwrap_or(0).max(millis));
        }
        let cursor = raw
            .history_id
            .clone()
            .filter(|value| !value.trim().is_empty())
            .or_else(|| candidate.record_id.clone());
        if let Some(cursor) = cursor {
            state.history_id = Some(cursor.clone());
            last_cursor = Some(cursor);
        }
    }

    if used_resync {
        state.resync = None;
    }
    if !truncated {
        if let Some(current) = history
            .history_id
            .clone()
            .filter(|value| !value.trim().is_empty())
        {
            state.history_id = Some(current);
        } else if let Some(cursor) = last_cursor {
            state.history_id = Some(cursor);
        }
    }
    Ok(success_record(record, state, now, interval))
}

/// Run one poll pass for `trigger`: read its history cursor, admit up to ten added messages,
/// then write the cursor and health. An inactive trigger does nothing and keeps its cursor.
pub async fn poll_pass(
    deps: &VizierDependencies,
    trigger: &Trigger,
) -> Result<(), GoogleError> {
    if !trigger.accepts_events() {
        return Ok(());
    }
    let record = deps
        .storage
        .source_state(&trigger.id)
        .await
        .map_err(|_| GoogleError::Transient)?;
    match poll_inner(deps, trigger, &record).await {
        Ok(updated) => {
            deps.storage
                .save_source_state(&trigger.id, &updated)
                .await
                .map_err(|_| GoogleError::Transient)?;
            Ok(())
        }
        Err(error) => {
            record_failure(deps, trigger, record, &error).await;
            Err(error)
        }
    }
}

/// Run one pull pass: fetch up to ten Pub/Sub messages, read the mailbox history once, save the
/// cursor, and acknowledge the delivered messages only after the admissions returned.
pub async fn pull_pass(
    deps: &VizierDependencies,
    trigger: &Trigger,
) -> Result<(), GoogleError> {
    if !trigger.accepts_events() {
        return Ok(());
    }
    let record = deps
        .storage
        .source_state(&trigger.id)
        .await
        .map_err(|_| GoogleError::Transient)?;
    match pull_inner(deps, trigger, &record).await {
        Ok(updated) => {
            deps.storage
                .save_source_state(&trigger.id, &updated)
                .await
                .map_err(|_| GoogleError::Transient)?;
            Ok(())
        }
        Err(error) => {
            record_failure(deps, trigger, record, &error).await;
            Err(error)
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PullResponse {
    #[serde(default)]
    received_messages: Vec<ReceivedMessage>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReceivedMessage {
    #[serde(default)]
    ack_id: String,
    #[serde(default)]
    message: Option<PullMessage>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PullMessage {
    #[serde(default)]
    data: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    message_id: Option<String>,
}

async fn pull_inner(
    deps: &VizierDependencies,
    trigger: &Trigger,
    record: &SourceRecord,
) -> Result<SourceRecord, GoogleError> {
    let Some(integration) = addon_integration(deps, trigger).await else {
        return Ok(record.clone());
    };
    if integration.attention.is_some() {
        return Ok(record.clone());
    }
    let subscription = trigger
        .settings
        .get("subscription")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or(GoogleError::Unsupported)?;
    let account = integration
        .settings
        .get("account")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let client = GoogleClient::new(deps.clone(), integration);
    let value = client.pubsub_pull(&subscription).await?;
    let response: PullResponse =
        serde_json::from_value(value).map_err(|_| GoogleError::Transient)?;
    let mut ack_ids = Vec::new();
    let mut matched = 0usize;
    for received in response.received_messages {
        let ack_id = received.ack_id.trim().to_string();
        let decoded = received
            .message
            .and_then(|message| message.data)
            .and_then(|data| push::decode_data(&data))
            .and_then(|bytes| serde_json::from_slice::<push::Notification>(&bytes).ok());
        match decoded {
            Some(notification) => {
                if !ack_id.is_empty() {
                    ack_ids.push(ack_id);
                }
                if notification
                    .email_address
                    .trim()
                    .eq_ignore_ascii_case(account.trim())
                {
                    matched += 1;
                }
            }
            None => {
                if !ack_id.is_empty() {
                    ack_ids.push(ack_id);
                }
            }
        }
    }
    if ack_ids.is_empty() {
        return Ok(record.clone());
    }
    if matched == 0 {
        // Nothing for this mailbox: safe to acknowledge without reading history.
        client.pubsub_acknowledge(&subscription, &ack_ids).await?;
        return Ok(record.clone());
    }
    // The history read admits events; a failure here acks nothing so Pub/Sub redelivers.
    let mut updated = poll_inner(deps, trigger, record).await?;
    // Pull long-polls; the next tick may pull again.
    updated.next_run_at = None;
    deps.storage
        .save_source_state(&trigger.id, &updated)
        .await
        .map_err(|_| GoogleError::Transient)?;
    client.pubsub_acknowledge(&subscription, &ack_ids).await?;
    Ok(updated)
}

fn has_watch(state: &GmailState) -> bool {
    state.watch_topic.is_some() || state.watch_expires_at.is_some()
}

/// Register or renew the Gmail watch for a push trigger, or stop it when the trigger is
/// deactivated or its mode no longer uses push. A failed renewal is a trigger-level error.
pub async fn watch_pass(deps: &VizierDependencies, trigger: &Trigger) -> Result<(), GoogleError> {
    let record = deps
        .storage
        .source_state(&trigger.id)
        .await
        .map_err(|_| GoogleError::Transient)?;
    let Some(integration) = addon_integration(deps, trigger).await else {
        return Ok(());
    };
    let mode = resolve_delivery(
        &trigger.settings,
        Some(&integration.settings),
        deps.config.base_url.as_deref(),
    );
    let mut state = GmailState::from_record(&record);
    let client = GoogleClient::new(deps.clone(), integration);
    if !trigger.accepts_events() || mode != DeliveryMode::Push {
        if has_watch(&state) {
            match gmail::stop(&client).await {
                Ok(()) => {
                    state.watch_topic = None;
                    state.watch_expires_at = None;
                    let updated = SourceRecord {
                        state: Some(state.to_value()),
                        last_error: None,
                        failures: 0,
                        failed_at: None,
                        ..record
                    };
                    deps.storage
                        .save_source_state(&trigger.id, &updated)
                        .await
                        .map_err(|_| GoogleError::Transient)?;
                }
                Err(error) => {
                    record_failure(deps, trigger, record, &error).await;
                    return Err(error);
                }
            }
        }
        return Ok(());
    }
    let Some(topic) = trigger
        .settings
        .get("pubsub_topic")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
    else {
        return Ok(());
    };
    let now_ms = crate::time::now().timestamp_millis();
    let due = state.watch_topic.as_deref() != Some(topic.as_str())
        || state
            .watch_expires_at
            .is_none_or(|expires| expires.saturating_sub(now_ms) < WATCH_RENEW_BEFORE_MS);
    if !due {
        return Ok(());
    }
    match gmail::watch(&client, &topic, &label_ids(&trigger.settings)).await {
        Ok(result) => {
            state.watch_expires_at = Some(result.expires_at_ms);
            state.watch_topic = Some(topic);
            if state.history_id.is_none() {
                state.history_id = result.history_id;
            }
            let now = crate::time::now();
            let updated = SourceRecord {
                state: Some(state.to_value()),
                last_run_at: Some(now),
                next_run_at: None,
                last_error: None,
                failures: 0,
                failed_at: None,
                ..record
            };
            deps.storage
                .save_source_state(&trigger.id, &updated)
                .await
                .map_err(|_| GoogleError::Transient)?;
            Ok(())
        }
        Err(error) => {
            record_failure(deps, trigger, record, &error).await;
            Err(error)
        }
    }
}

/// The one source for the Gmail trigger kind.
pub struct GmailSource {
    wake: Arc<Notify>,
    jwks: Arc<Jwks>,
    account: Arc<Mutex<Option<String>>>,
}

impl GmailSource {
    pub fn new() -> Self {
        Self::with_handles(
            Arc::new(Notify::new()),
            Arc::new(Jwks::new()),
            Arc::new(Mutex::new(None)),
        )
    }

    pub fn with_handles(
        wake: Arc<Notify>,
        jwks: Arc<Jwks>,
        account: Arc<Mutex<Option<String>>>,
    ) -> Self {
        Self { wake, jwks, account }
    }

    pub fn wake(&self) -> Arc<Notify> {
        self.wake.clone()
    }
}

impl Default for GmailSource {
    fn default() -> Self {
        Self::new()
    }
}

enum PassKind {
    Poll,
    Pull,
    Watch,
}

fn spawn_pass(
    deps: VizierDependencies,
    running: Arc<Mutex<HashSet<String>>>,
    trigger: Trigger,
    kind: PassKind,
) {
    if !running
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(trigger.id.clone())
    {
        return;
    }
    tokio::spawn(async move {
        let result = match kind {
            PassKind::Poll => poll_pass(&deps, &trigger).await,
            PassKind::Pull => pull_pass(&deps, &trigger).await,
            PassKind::Watch => watch_pass(&deps, &trigger).await,
        };
        if let Err(error) = result {
            tracing::warn!(trigger = %trigger.slug, "a Gmail pass failed: {error}");
        }
        running
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&trigger.id);
    });
}

#[async_trait::async_trait]
impl TriggerSource for GmailSource {
    fn id(&self) -> &'static str {
        ID
    }

    async fn run(&self, deps: VizierDependencies, gate: Arc<dyn Gate>) {
        let running = Arc::new(Mutex::new(HashSet::<String>::new()));
        let mut triggers: Vec<Trigger> = Vec::new();
        let mut listed_at = Instant::now() - Duration::from_secs(60);
        let mut tick = tokio::time::interval(Duration::from_secs(TICK_SECS));
        let mut keys_loaded = false;
        loop {
            let woken = tokio::select! {
                _ = tick.tick() => false,
                _ = self.wake.notified() => true,
            };
            if !gate.may_run() {
                continue;
            }
            if !keys_loaded || self.jwks.needs_refresh(crate::time::now()) {
                let _ = self
                    .jwks
                    .refresh_after_floor(&deps.http, crate::time::now())
                    .await;
                keys_loaded = true;
            }
            if woken {
                listed_at = Instant::now() - Duration::from_secs(TICK_SECS + 1);
            }
            if listed_at.elapsed() >= Duration::from_secs(TICK_SECS) {
                listed_at = Instant::now();
                triggers = match deps.storage.list_triggers(None).await {
                    Ok(all) => all
                        .into_iter()
                        .filter(|trigger| trigger.kind == self.id())
                        .collect(),
                    Err(e) => {
                        tracing::warn!("could not list Gmail triggers: {e}");
                        continue;
                    }
                };
            }
            let now = crate::time::now();
            let base_url = deps.config.base_url.clone();
            for trigger in triggers.clone() {
                if !trigger.accepts_events() {
                    let record = deps
                        .storage
                        .source_state(&trigger.id)
                        .await
                        .unwrap_or_default();
                    let state = GmailState::from_record(&record);
                    if has_watch(&state) {
                        spawn_pass(deps.clone(), running.clone(), trigger, PassKind::Watch);
                    }
                    continue;
                }
                let Some(integration) = addon_integration(&deps, &trigger).await else {
                    continue;
                };
                if let Some(account) = integration
                    .settings
                    .get("account")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|account| !account.is_empty())
                {
                    *self.account.lock().unwrap_or_else(|p| p.into_inner()) =
                        Some(account.to_string());
                }
                let record = deps
                    .storage
                    .source_state(&trigger.id)
                    .await
                    .unwrap_or_default();
                if record.failed_at.is_some() {
                    // A reconnect clears the integration's attention; the trigger resumes from
                    // the cursor it kept while stopped.
                    if integration.attention.is_none()
                        && integration
                            .settings
                            .get("refresh_token")
                            .and_then(Value::as_str)
                            .is_some_and(|token| !token.trim().is_empty())
                    {
                        let _ = resume_after_reconnect(&deps, &trigger).await;
                    }
                    continue;
                }
                if integration.attention.is_some() {
                    continue;
                }
                let mode = resolve_delivery(
                    &trigger.settings,
                    Some(&integration.settings),
                    base_url.as_deref(),
                );
                tracing::debug!(trigger = %trigger.slug, mode = mode.as_str(), "Google trigger delivery mode");
                let due = record
                    .next_run_at
                    .is_none_or(|next| next <= now);
                match mode {
                    DeliveryMode::Push => {
                        if woken {
                            spawn_pass(deps.clone(), running.clone(), trigger, PassKind::Poll);
                        } else if due {
                            spawn_pass(deps.clone(), running.clone(), trigger, PassKind::Watch);
                        }
                    }
                    DeliveryMode::Pull => {
                        if due {
                            spawn_pass(deps.clone(), running.clone(), trigger, PassKind::Pull);
                        }
                    }
                    DeliveryMode::Poll => {
                        if due {
                            spawn_pass(deps.clone(), running.clone(), trigger, PassKind::Poll);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use axum::{
        Json, Router,
        extract::{Path, Query, State},
        http::StatusCode,
        response::{IntoResponse, Response},
        routing::{get, post},
    };

    use super::*;
    use crate::{
        config::VizierConfig,
        triggers,
        schema::{
            EventStatus, IntegrationFamily, OverlapPolicy, Requester,
        },
        storage::agent::AgentStorage,
    };

    #[derive(Debug, Clone)]
    struct StubMessage {
        seq: u64,
        id: String,
        thread_id: String,
        labels: Vec<String>,
        subject: String,
        snippet: String,
        body: String,
        matches_query: bool,
    }

    struct StubState {
        current: u64,
        messages: Vec<StubMessage>,
        fail_history: bool,
        watch_calls: Vec<Value>,
        stop_calls: usize,
        watch_expire_ms: i64,
        watch_fail: bool,
        token_invalid_grant: bool,
        pull_messages: Vec<Value>,
        ack_calls: Vec<Vec<String>>,
    }

    #[derive(Clone)]
    struct Stub {
        state: Arc<Mutex<StubState>>,
        fail: Arc<AtomicBool>,
    }

    async fn profile(State(stub): State<Stub>) -> Json<Value> {
        let state = stub.state.lock().unwrap();
        Json(json!({
            "emailAddress": "person@example.com",
            "historyId": state.current.to_string(),
            "messagesTotal": state.messages.len()
        }))
    }

    async fn history(
        State(stub): State<Stub>,
        Query(params): Query<HashMap<String, String>>,
    ) -> Response {
        if stub.fail.load(Ordering::SeqCst) {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        let state = stub.state.lock().unwrap();
        let start = params.get("startHistoryId").cloned().unwrap_or_default();
        if start == "stale" {
            return StatusCode::NOT_FOUND.into_response();
        }
        let start_seq = start.parse::<u64>().unwrap_or(0);
        let records: Vec<Value> = state
            .messages
            .iter()
            .filter(|message| message.seq > start_seq)
            .map(|message| {
                json!({
                    "id": message.seq.to_string(),
                    "messagesAdded": [{
                        "message": {
                            "id": message.id,
                            "threadId": message.thread_id,
                            "labelIds": message.labels
                        }
                    }]
                })
            })
            .collect();
        Json(json!({
            "history": records,
            "historyId": state.current.to_string()
        }))
        .into_response()
    }

    async fn messages(
        State(stub): State<Stub>,
        Query(params): Query<HashMap<String, String>>,
    ) -> Json<Value> {
        let state = stub.state.lock().unwrap();
        let has_query = params.get("q").is_some_and(|q| !q.trim().is_empty());
        let list: Vec<Value> = state
            .messages
            .iter()
            .filter(|message| !has_query || message.matches_query)
            .map(|message| json!({ "id": message.id, "threadId": message.thread_id }))
            .collect();
        Json(json!({ "messages": list }))
    }

    async fn raw_message(State(stub): State<Stub>, Path(id): Path<String>) -> Response {
        let state = stub.state.lock().unwrap();
        let Some(message) = state.messages.iter().find(|message| message.id == id) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let encoded = base64::Engine::encode(
            &base64::engine::general_purpose::URL_SAFE_NO_PAD,
            message.body.as_bytes(),
        );
        Json(json!({
            "id": message.id,
            "threadId": message.thread_id,
            "historyId": message.seq.to_string(),
            "labelIds": message.labels,
            "snippet": message.snippet,
            "internalDate": "1797064260000",
            "payload": {
                "mimeType": "text/plain",
                "headers": [
                    {"name": "From", "value": "Supplier <sales@acme.test>"},
                    {"name": "To", "value": "person@example.com"},
                    {"name": "Subject", "value": message.subject},
                    {"name": "Date", "value": "Sat, 12 Dec 2026 08:31:00 +0000"}
                ],
                "body": {"data": encoded}
            }
        }))
        .into_response()
    }

    async fn start_stub() -> (String, Stub) {
        let stub = Stub {
            state: Arc::new(Mutex::new(StubState {
                current: 100,
                messages: Vec::new(),
                fail_history: false,
                watch_calls: Vec::new(),
                stop_calls: 0,
                watch_expire_ms: crate::time::now().timestamp_millis()
                    + 7 * 24 * 60 * 60 * 1000,
                watch_fail: false,
                token_invalid_grant: false,
                pull_messages: Vec::new(),
                ack_calls: Vec::new(),
            })),
            fail: Arc::new(AtomicBool::new(false)),
        };
        let app = Router::new()
            .route("/token", post(stub_token))
            .route("/gmail/v1/users/me/profile", get(profile))
            .route("/gmail/v1/users/me/history", get(history))
            .route("/gmail/v1/users/me/messages", get(messages))
            .route("/gmail/v1/users/me/messages/{id}", get(raw_message))
            .route("/gmail/v1/users/me/watch", post(stub_watch))
            .route("/gmail/v1/users/me/stop", post(stub_stop))
            .route("/v1/{*rest}", post(stub_pubsub))
            .with_state(stub.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (base, stub)
    }

    async fn stub_token(State(stub): State<Stub>) -> Response {
        let invalid = {
            let state = stub.state.lock().unwrap();
            state.token_invalid_grant
        };
        if invalid {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": "invalid_grant"})),
            )
                .into_response();
        }
        Json(json!({
            "access_token": "refreshed-stub-token",
            "expires_in": 3600,
            "scope": "https://www.googleapis.com/auth/gmail.readonly https://www.googleapis.com/auth/gmail.compose",
            "token_type": "Bearer"
        }))
        .into_response()
    }

    async fn stub_watch(State(stub): State<Stub>, Json(body): Json<Value>) -> Response {
        let mut state = stub.state.lock().unwrap();
        state.watch_calls.push(body);
        if state.watch_fail {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        let expires = state.watch_expire_ms.to_string();
        Json(json!({"historyId": state.current.to_string(), "expiration": expires})).into_response()
    }

    async fn stub_stop(State(stub): State<Stub>) -> Response {
        stub.state.lock().unwrap().stop_calls += 1;
        Json(json!({})).into_response()
    }

    async fn stub_pubsub(
        State(stub): State<Stub>,
        Path(rest): Path<String>,
        Json(body): Json<Value>,
    ) -> Response {
        let mut state = stub.state.lock().unwrap();
        if rest.ends_with(":pull") {
            assert_eq!(body["maxMessages"], json!(10), "{body}");
            assert!(body.get("returnImmediately").is_none(), "{body}");
            let messages: Vec<Value> = state.pull_messages.clone();
            return Json(json!({ "receivedMessages": messages })).into_response();
        }
        if rest.ends_with(":acknowledge") {
            let ids: Vec<String> = body["ackIds"]
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| item.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            state.ack_calls.push(ids.clone());
            state.pull_messages.retain(|message| {
                message
                    .get("ackId")
                    .and_then(Value::as_str)
                    .is_none_or(|ack_id| !ids.iter().any(|id| id == ack_id))
            });
            return Json(json!({})).into_response();
        }
        StatusCode::NOT_FOUND.into_response()
    }

    fn stub_append(stub: &Stub, id: &str, labels: &[&str], subject: &str, matches_query: bool) {
        let mut state = stub.state.lock().unwrap();
        state.current += 1;
        let seq = state.current;
        state.messages.push(StubMessage {
            seq,
            id: id.to_string(),
            thread_id: format!("t-{id}"),
            labels: labels.iter().map(|label| label.to_string()).collect(),
            subject: subject.to_string(),
            snippet: format!("snippet for {id}"),
            body: format!("body for {id}"),
            matches_query,
        });
    }

    async fn setup(base: &str) -> (VizierDependencies, tempfile::TempDir, Trigger, Integration) {
        unsafe { std::env::set_var(crate::addons::google_workspace::STUB_ENV, base); }
        let dir = tempfile::tempdir().unwrap();
        let config = VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            base_url: Some("http://127.0.0.1:9999".into()),
            ..Default::default()
        };
        let deps = crate::dependencies::VizierDependencies::new(config)
            .await
            .unwrap();
        deps.storage
            .create_agent("a", &crate::tests_support::agent_config("a"))
            .await
            .unwrap();
        let integration = Integration {
            id: "g1".into(),
            kind: ADDON_ID.into(),
            family: IntegrationFamily::Addon,
            name: "Google Workspace".into(),
            settings: json!({
                "client_id": "cid",
                "client_secret": "sec",
                "refresh_token": "refresh-secret",
                "account": "person@example.com",
                "gmail": true,
                "calendar": false,
                "drive": false,
                "pubsub_pull": true,
                "granted_scopes": [
                    "openid",
                    "https://www.googleapis.com/auth/userinfo.email",
                    "https://www.googleapis.com/auth/gmail.readonly",
                    "https://www.googleapis.com/auth/gmail.compose",
                    "https://www.googleapis.com/auth/pubsub"
                ]
            }),
            enabled: true,
            attention: None,
            creator: None,
            agents: vec![],
            created_at: crate::time::now(),
            updated_at: crate::time::now(),
        };
        deps.storage
            .save_integration(&integration, Some("a"), &[])
            .await
            .unwrap();
        deps.token_cache.put(
            "g1",
            "stub-access-token",
            crate::time::now() + chrono::Duration::seconds(3600),
        );
        let trigger = Trigger {
            id: "trg_gmail".into(),
            agent_id: "a".into(),
            slug: "mail".into(),
            kind: ID.into(),
            title: "Mail".into(),
            instruction: "Summarise it".into(),
            settings: json!({
                "label_ids": ["INBOX"],
                "delivery": "poll",
                "poll_interval_secs": 60
            }),
            requester: Requester::User("owner".into()),
            delivers_to: Some("owner".into()),
            is_active: true,
            awaiting_approval: false,
            needs_attention: None,
            secret_held: false,
            overlap: OverlapPolicy::Wait,
            hourly_limit: Some(20),
            cooldown_secs: 0,
            triage: None,
            summary_hours: None,
            last_summary_at: None,
            created_at: crate::time::now(),
            last_fired_at: None,
        };
        deps.storage.create_trigger(&trigger).await.unwrap();
        (deps, dir, trigger, integration)
    }

    #[tokio::test]
    async fn first_pass_sets_the_cursor_then_a_message_fires_once() {
        let _guard = crate::tests_support::env_lock();
        let (base, stub) = start_stub().await;
        let (deps, _dir, trigger, _) = setup(&base).await;

        poll_pass(&deps, &trigger).await.unwrap();
        let record = deps.storage.source_state(&trigger.id).await.unwrap();
        let state: GmailState = serde_json::from_value(record.state.clone().unwrap()).unwrap();
        assert_eq!(state.history_id.as_deref(), Some("100"));
        assert!(deps.storage.list_trigger_events(&trigger.id, None, 10).await.unwrap().is_empty());

        stub_append(&stub, "m1", &["INBOX"], "Invoice 4471", true);
        poll_pass(&deps, &trigger).await.unwrap();
        let events = deps.storage.list_trigger_events(&trigger.id, None, 10).await.unwrap();
        assert_eq!(events.len(), 1);
        let payload = events[0].payload.as_ref().unwrap();
        assert_eq!(payload["message_id"], "m1");
        assert_eq!(payload["subject"], "Invoice 4471");
        assert!(payload.get("body").is_none());
        unsafe { std::env::remove_var(crate::addons::google_workspace::STUB_ENV); }
    }

    #[tokio::test]
    async fn a_stale_cursor_resyncs_and_marks_the_next_payload_once() {
        let _guard = crate::tests_support::env_lock();
        let (base, stub) = start_stub().await;
        let (deps, _dir, trigger, _) = setup(&base).await;
        let stale = SourceRecord {
            state: Some(json!({ "history_id": "stale" })),
            ..Default::default()
        };
        deps.storage.save_source_state(&trigger.id, &stale).await.unwrap();

        poll_pass(&deps, &trigger).await.unwrap();
        let record = deps.storage.source_state(&trigger.id).await.unwrap();
        let state: GmailState = serde_json::from_value(record.state.clone().unwrap()).unwrap();
        assert_eq!(state.history_id.as_deref(), Some("100"));
        assert_eq!(state.resync.as_deref(), Some(RESYNC_MARKER));
        assert!(deps.storage.list_trigger_events(&trigger.id, None, 10).await.unwrap().is_empty());

        stub_append(&stub, "m2", &["INBOX"], "After reset", true);
        poll_pass(&deps, &trigger).await.unwrap();
        let events = deps.storage.list_trigger_events(&trigger.id, None, 10).await.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].payload.as_ref().unwrap()["resync"], RESYNC_MARKER);
        let record = deps.storage.source_state(&trigger.id).await.unwrap();
        let state: GmailState = serde_json::from_value(record.state.clone().unwrap()).unwrap();
        assert!(state.resync.is_none());

        stub_append(&stub, "m3", &["INBOX"], "After marker", true);
        poll_pass(&deps, &trigger).await.unwrap();
        let events = deps.storage.list_trigger_events(&trigger.id, None, 10).await.unwrap();
        let latest = events.iter().find(|e| e.payload.as_ref().is_some_and(|p| p["message_id"] == "m3")).unwrap();
        assert!(latest.payload.as_ref().unwrap().get("resync").is_none());
        unsafe { std::env::remove_var(crate::addons::google_workspace::STUB_ENV); }
    }

    #[tokio::test]
    async fn a_filtered_message_is_recorded_as_ignored_and_never_reconsidered() {
        let _guard = crate::tests_support::env_lock();
        let (base, stub) = start_stub().await;
        let (deps, _dir, mut trigger, _) = setup(&base).await;
        trigger.settings = json!({
            "label_ids": ["INBOX"],
            "query": "from:acme",
            "delivery": "poll",
            "poll_interval_secs": 60
        });
        deps.storage.save_trigger(&trigger).await.unwrap();
        deps.storage
            .save_source_state(
                &trigger.id,
                &SourceRecord {
                    state: Some(json!({ "history_id": "100" })),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        stub_append(&stub, "m1", &["INBOX"], "Excluded by query", false);
        stub_append(&stub, "m2", &["SPAM"], "Excluded by label", true);
        poll_pass(&deps, &trigger).await.unwrap();
        let events = deps.storage.list_trigger_events(&trigger.id, None, 10).await.unwrap();
        assert_eq!(events.len(), 2);
        assert!(events.iter().all(|event| event.status == EventStatus::Ignored));
        assert!(events.iter().all(|event| event.reason.as_deref().is_some_and(|r| r.starts_with("filter"))));
        assert!(deps.storage.list_trigger_runs(&trigger.id, None, 10).await.unwrap().is_empty());

        // Rewind the cursor: the delivery id keeps the excluded messages from being recorded again.
        deps.storage
            .save_source_state(
                &trigger.id,
                &SourceRecord {
                    state: Some(json!({ "history_id": "100" })),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        poll_pass(&deps, &trigger).await.unwrap();
        let again = deps.storage.list_trigger_events(&trigger.id, None, 20).await.unwrap();
        assert_eq!(again.len(), 2, "duplicates are not admitted again");
        unsafe { std::env::remove_var(crate::addons::google_workspace::STUB_ENV); }
    }

    #[tokio::test]
    async fn an_inactive_trigger_keeps_its_cursor_and_a_removed_addon_stops_it() {
        let _guard = crate::tests_support::env_lock();
        let (base, stub) = start_stub().await;
        let (deps, _dir, mut trigger, _) = setup(&base).await;
        deps.storage
            .save_source_state(
                &trigger.id,
                &SourceRecord {
                    state: Some(json!({ "history_id": "100" })),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        trigger.is_active = false;
        deps.storage.save_trigger(&trigger).await.unwrap();
        stub_append(&stub, "m1", &["INBOX"], "While off", true);
        poll_pass(&deps, &trigger).await.unwrap();
        let record = deps.storage.source_state(&trigger.id).await.unwrap();
        let state: GmailState = serde_json::from_value(record.state.clone().unwrap()).unwrap();
        assert_eq!(state.history_id.as_deref(), Some("100"));
        assert!(deps.storage.list_trigger_events(&trigger.id, None, 10).await.unwrap().is_empty());

        trigger.is_active = true;
        deps.storage.save_trigger(&trigger).await.unwrap();
        poll_pass(&deps, &trigger).await.unwrap();
        assert_eq!(deps.storage.list_trigger_events(&trigger.id, None, 10).await.unwrap().len(), 1);

        triggers::addon_removed(&deps, "a", ADDON_ID).await;
        let deactivated = deps.storage.get_trigger_by_id(&trigger.id).await.unwrap().unwrap();
        assert!(!deactivated.is_active);
        assert!(deactivated.needs_attention.is_some());
        stub_append(&stub, "m2", &["INBOX"], "After removal", true);
        poll_pass(&deps, &deactivated).await.unwrap();
        assert_eq!(deps.storage.list_trigger_events(&trigger.id, None, 10).await.unwrap().len(), 1);
        unsafe { std::env::remove_var(crate::addons::google_workspace::STUB_ENV); }
    }

    #[tokio::test]
    async fn twelve_messages_fire_ten_then_the_rest_and_a_500_counts_as_a_failure() {
        let _guard = crate::tests_support::env_lock();
        let (base, stub) = start_stub().await;
        let (deps, _dir, trigger, _) = setup(&base).await;
        deps.storage
            .save_source_state(
                &trigger.id,
                &SourceRecord {
                    state: Some(json!({ "history_id": "100" })),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        for n in 1..=12 {
            stub_append(&stub, &format!("m{n}"), &["INBOX"], &format!("Msg {n}"), true);
        }
        poll_pass(&deps, &trigger).await.unwrap();
        let first = deps.storage.list_trigger_events(&trigger.id, None, 30).await.unwrap();
        assert_eq!(first.len(), 10);
        let record = deps.storage.source_state(&trigger.id).await.unwrap();
        let state: GmailState = serde_json::from_value(record.state.clone().unwrap()).unwrap();
        assert_eq!(state.history_id.as_deref(), Some("110"));

        poll_pass(&deps, &trigger).await.unwrap();
        let second = deps.storage.list_trigger_events(&trigger.id, None, 30).await.unwrap();
        assert_eq!(second.len(), 12);
        let record = deps.storage.source_state(&trigger.id).await.unwrap();
        let state: GmailState = serde_json::from_value(record.state.clone().unwrap()).unwrap();
        assert_eq!(state.history_id.as_deref(), Some("112"));

        stub.fail.store(true, Ordering::SeqCst);
        assert_eq!(poll_pass(&deps, &trigger).await, Err(GoogleError::Transient));
        let failed = deps.storage.source_state(&trigger.id).await.unwrap();
        assert_eq!(failed.failures, 1);
        assert!(failed.last_error.is_some());
        assert!(failed.last_run_at.is_some() && failed.next_run_at.is_some());

        stub.fail.store(false, Ordering::SeqCst);
        poll_pass(&deps, &trigger).await.unwrap();
        let recovered = deps.storage.source_state(&trigger.id).await.unwrap();
        assert_eq!(recovered.failures, 0);
        assert!(recovered.last_error.is_none());
        unsafe { std::env::remove_var(crate::addons::google_workspace::STUB_ENV); }
    }

    fn push_settings() -> Value {
        json!({
            "label_ids": ["INBOX"],
            "delivery": "push",
            "pubsub_topic": "projects/p/topics/gmail",
            "subscription": "projects/p/subscriptions/gmail",
            "push_service_account": "gmail-api-push@system.gserviceaccount.com",
            "poll_interval_secs": 60
        })
    }

    #[tokio::test]
    async fn watch_is_registered_once_a_day_renewed_under_a_day_and_stopped_on_deactivate() {
        let _guard = crate::tests_support::env_lock();
        let (base, stub) = start_stub().await;
        let (deps, _dir, mut trigger, _) = setup(&base).await;
        trigger.settings = push_settings();
        deps.storage.save_trigger(&trigger).await.unwrap();

        // Far from expiry: no call.
        let now_ms = crate::time::now().timestamp_millis();
        deps.storage
            .save_source_state(
                &trigger.id,
                &SourceRecord {
                    state: Some(json!({
                        "history_id": "100",
                        "watch_topic": "projects/p/topics/gmail",
                        "watch_expires_at": now_ms + 3 * 24 * 60 * 60 * 1000
                    })),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        watch_pass(&deps, &trigger).await.unwrap();
        assert_eq!(stub.state.lock().unwrap().watch_calls.len(), 0);

        // Under 24 h: one call; a second pass in the same day calls nothing again.
        deps.storage
            .save_source_state(
                &trigger.id,
                &SourceRecord {
                    state: Some(json!({
                        "history_id": "100",
                        "watch_topic": "projects/p/topics/gmail",
                        "watch_expires_at": now_ms + 12 * 60 * 60 * 1000
                    })),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        watch_pass(&deps, &trigger).await.unwrap();
        watch_pass(&deps, &trigger).await.unwrap();
        {
            let state = stub.state.lock().unwrap();
            assert_eq!(state.watch_calls.len(), 1, "two passes in a day call watch once");
            assert_eq!(state.watch_calls[0]["topicName"], "projects/p/topics/gmail");
            assert_eq!(state.watch_calls[0]["labelIds"], json!(["INBOX"]));
        }
        let record = deps.storage.source_state(&trigger.id).await.unwrap();
        let stored: GmailState = serde_json::from_value(record.state.unwrap()).unwrap();
        assert_eq!(stored.watch_topic.as_deref(), Some("projects/p/topics/gmail"));
        assert!(stored.watch_expires_at.unwrap() > now_ms);

        // Deactivation stops the watch and clears its state.
        trigger.is_active = false;
        deps.storage.save_trigger(&trigger).await.unwrap();
        watch_pass(&deps, &trigger).await.unwrap();
        assert_eq!(stub.state.lock().unwrap().stop_calls, 1);
        let record = deps.storage.source_state(&trigger.id).await.unwrap();
        let stored: GmailState = serde_json::from_value(record.state.unwrap()).unwrap();
        assert!(stored.watch_topic.is_none() && stored.watch_expires_at.is_none());
        unsafe { std::env::remove_var(crate::addons::google_workspace::STUB_ENV); }
    }

    #[tokio::test]
    async fn a_failed_watch_renewal_is_a_trigger_error_and_never_integration_attention() {
        let _guard = crate::tests_support::env_lock();
        let (base, stub) = start_stub().await;
        let (deps, _dir, mut trigger, _) = setup(&base).await;
        trigger.settings = push_settings();
        deps.storage.save_trigger(&trigger).await.unwrap();
        stub.state.lock().unwrap().watch_fail = true;
        assert_eq!(watch_pass(&deps, &trigger).await, Err(GoogleError::Transient));
        let record = deps.storage.source_state(&trigger.id).await.unwrap();
        assert_eq!(record.failures, 1);
        assert!(record.last_error.is_some());
        assert!(record.next_run_at.is_some());
        let integration = deps.storage.get_integration("g1").await.unwrap().unwrap();
        assert!(integration.attention.is_none(), "renewal failure is not a connection problem");
        unsafe { std::env::remove_var(crate::addons::google_workspace::STUB_ENV); }
    }

    fn pull_message(ack_id: &str, email: &str) -> Value {
        let data = json!({"emailAddress": email, "historyId": "101"}).to_string();
        json!({
            "ackId": ack_id,
            "message": {
                "data": base64::Engine::encode(&base64::engine::general_purpose::STANDARD, data.as_bytes()),
                "messageId": format!("pub-{ack_id}"),
                "publishTime": "2026-12-12T08:31:02.114Z"
            }
        })
    }

    #[tokio::test]
    async fn pull_acks_only_after_the_history_read_and_admissions_returned() {
        let _guard = crate::tests_support::env_lock();
        let (base, stub) = start_stub().await;
        let (deps, _dir, mut trigger, _) = setup(&base).await;
        trigger.settings = json!({
            "label_ids": ["INBOX"],
            "delivery": "pull",
            "pubsub_topic": "projects/p/topics/gmail",
            "subscription": "projects/p/subscriptions/gmail",
            "poll_interval_secs": 60
        });
        deps.storage.save_trigger(&trigger).await.unwrap();
        deps.storage
            .save_source_state(
                &trigger.id,
                &SourceRecord {
                    state: Some(json!({ "history_id": "100" })),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        stub_append(&stub, "m1", &["INBOX"], "Invoice 4471", true);
        {
            let mut state = stub.state.lock().unwrap();
            state.pull_messages.push(pull_message("a1", "person@example.com"));
            state.pull_messages.push(pull_message("a2", "person@example.com"));
        }

        // A forced history 500 acknowledges nothing.
        stub.fail.store(true, Ordering::SeqCst);
        assert_eq!(pull_pass(&deps, &trigger).await, Err(GoogleError::Transient));
        assert!(stub.state.lock().unwrap().ack_calls.is_empty());
        let events = deps.storage.list_trigger_events(&trigger.id, None, 10).await.unwrap();
        assert!(events.is_empty());

        // The retry admits once and acknowledges one id per message.
        stub.fail.store(false, Ordering::SeqCst);
        pull_pass(&deps, &trigger).await.unwrap();
        {
            let state = stub.state.lock().unwrap();
            let ids: Vec<String> = state.ack_calls.iter().flatten().cloned().collect();
            assert_eq!(ids, vec!["a1".to_string(), "a2".to_string()]);
            assert!(state.pull_messages.is_empty());
        }
        let events = deps.storage.list_trigger_events(&trigger.id, None, 10).await.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].payload.as_ref().unwrap()["message_id"], "m1");
        unsafe { std::env::remove_var(crate::addons::google_workspace::STUB_ENV); }
    }

    #[tokio::test]
    async fn a_refused_grant_stops_the_trigger_and_reconnect_resumes_from_the_same_cursor() {
        let _guard = crate::tests_support::env_lock();
        let (base, stub) = start_stub().await;
        let (deps, _dir, trigger, _) = setup(&base).await;
        deps.storage
            .save_source_state(
                &trigger.id,
                &SourceRecord {
                    state: Some(json!({ "history_id": "100" })),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        deps.token_cache.drop("g1");
        stub.state.lock().unwrap().token_invalid_grant = true;
        assert_eq!(poll_pass(&deps, &trigger).await, Err(GoogleError::NeedsAttention));
        let integration = deps.storage.get_integration("g1").await.unwrap().unwrap();
        assert_eq!(integration.attention.as_deref(), Some("invalid_grant"));
        let stopped = deps.storage.source_state(&trigger.id).await.unwrap();
        assert!(stopped.failed_at.is_some(), "no next pass until reconnect");
        assert!(stopped.last_error.is_some());
        let state: GmailState = serde_json::from_value(stopped.state.clone().unwrap()).unwrap();
        assert_eq!(state.history_id.as_deref(), Some("100"));

        // Reconnect clears attention and the source resumes from the same cursor.
        stub.state.lock().unwrap().token_invalid_grant = false;
        crate::integrations::attention::clear(&deps, "g1").await.unwrap();
        assert!(resume_after_reconnect(&deps, &trigger).await);
        let resumed = deps.storage.source_state(&trigger.id).await.unwrap();
        assert!(resumed.failed_at.is_none());
        let state: GmailState = serde_json::from_value(resumed.state.clone().unwrap()).unwrap();
        assert_eq!(state.history_id.as_deref(), Some("100"));

        stub_append(&stub, "m9", &["INBOX"], "After reconnect", true);
        poll_pass(&deps, &trigger).await.unwrap();
        let events = deps.storage.list_trigger_events(&trigger.id, None, 10).await.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].payload.as_ref().unwrap()["message_id"], "m9");
        unsafe { std::env::remove_var(crate::addons::google_workspace::STUB_ENV); }
    }
}
