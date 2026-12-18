//! The `google_workspace_gmail` trigger kind: a new message in a watched label starts a run.

pub mod jwks;
pub mod push;
pub mod source;

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tokio::sync::Notify;

use crate::{
    integrations::{
        kind::{FieldType, KindField, KindListing},
        kinds::google_workspace::{SCOPE_PUBSUB, pubsub_pull_on},
    },
    schema::WhenFull,
    triggers::{
        Intake, PushRefusal, PushRequest, TriggerKind,
        source::TriggerSource,
    },
    schema::Trigger,
};

pub const ID: &str = "google_workspace_gmail";
pub const MARK_READ_REFUSAL: &str =
    "marking read needs a permission this version does not ask for";
pub const DEFAULT_POLL_INTERVAL_SECS: u64 = 300;
pub const MIN_POLL_INTERVAL_SECS: u64 = 60;

fn text(settings: &Value, key: &str) -> Option<String> {
    settings
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub fn label_ids(settings: &Value) -> Vec<String> {
    let list: Vec<String> = settings
        .get("label_ids")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    if list.is_empty() {
        vec!["INBOX".into()]
    } else {
        list
    }
}

pub fn query(settings: &Value) -> String {
    text(settings, "query").unwrap_or_default()
}

pub fn include_body(settings: &Value) -> bool {
    settings.get("include_body").and_then(Value::as_bool).unwrap_or(false)
}

pub fn delivery(settings: &Value) -> &str {
    match settings.get("delivery").and_then(Value::as_str) {
        Some("push") => "push",
        Some("pull") => "pull",
        Some("poll") => "poll",
        _ => "auto",
    }
}

/// How a trigger's notifications actually arrive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryMode {
    Push,
    Pull,
    Poll,
}

impl DeliveryMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Push => "push",
            Self::Pull => "pull",
            Self::Poll => "poll",
        }
    }
}

fn pull_granted(addon_settings: Option<&Value>) -> bool {
    let Some(addon) = addon_settings else {
        return false;
    };
    if !pubsub_pull_on(addon) {
        return false;
    }
    match addon.get("granted_scopes").and_then(Value::as_array) {
        Some(scopes) => scopes.iter().any(|scope| scope.as_str() == Some(SCOPE_PUBSUB)),
        None => true,
    }
}

/// `auto` resolves per the settings and deployment; an explicit mode is validated on save and
/// degrades to polling when its prerequisites are no longer there.
pub fn resolve_delivery(
    settings: &Value,
    addon_settings: Option<&Value>,
    base_url: Option<&str>,
) -> DeliveryMode {
    let configured = delivery(settings);
    let has_topic = text(settings, "pubsub_topic").is_some();
    let has_subscription = text(settings, "subscription").is_some();
    let has_service_account = text(settings, "push_service_account").is_some();
    let has_base = base_url.is_some_and(|base| !base.trim().is_empty());
    let push_ready = has_base && has_topic && has_subscription && has_service_account;
    let pull_ready = has_topic && has_subscription && pull_granted(addon_settings);
    match configured {
        "push" if push_ready => DeliveryMode::Push,
        "pull" if pull_ready => DeliveryMode::Pull,
        "poll" => DeliveryMode::Poll,
        _ => {
            if push_ready {
                DeliveryMode::Push
            } else if pull_ready {
                DeliveryMode::Pull
            } else {
                DeliveryMode::Poll
            }
        }
    }
}

pub fn poll_interval_secs(settings: &Value) -> u64 {
    settings
        .get("poll_interval_secs")
        .and_then(Value::as_u64)
        .unwrap_or(DEFAULT_POLL_INTERVAL_SECS)
        .max(MIN_POLL_INTERVAL_SECS)
}

fn validate_pull_or_push(settings: &Value, mode: &str, addon_settings: Option<&Value>) -> Result<(), String> {
    if text(settings, "pubsub_topic").is_none() {
        return Err(format!("delivery = {mode} needs a Pub/Sub topic"));
    }
    if text(settings, "subscription").is_none() {
        return Err(format!("delivery = {mode} needs a Pub/Sub subscription"));
    }
    if mode == "push" && text(settings, "push_service_account").is_none() {
        return Err("delivery = push needs a push service account".into());
    }
    if mode == "pull" {
        let pull_on = addon_settings.map(pubsub_pull_on).unwrap_or(false);
        if !pull_on {
            return Err("delivery = pull needs the addon's Pub/Sub pull switch".into());
        }
    }
    Ok(())
}

fn validate_settings(settings: &Value, addon_settings: Option<&Value>) -> Result<(), String> {
    let Some(object) = settings.as_object() else {
        return Err("settings must be an object".into());
    };
    if object.get("mark_read").and_then(Value::as_bool) == Some(true) {
        return Err(MARK_READ_REFUSAL.into());
    }
    if let Some(labels) = object.get("label_ids") {
        let valid = labels.as_array().is_some_and(|items| {
            items
                .iter()
                .any(|item| item.as_str().is_some_and(|s| !s.trim().is_empty()))
        });
        if !valid {
            return Err("watch at least one label".into());
        }
    }
    if let Some(delivery_value) = object.get("delivery")
        && !matches!(
            delivery_value.as_str(),
            Some("auto" | "push" | "pull" | "poll")
        )
    {
        return Err("delivery must be auto, push, pull or poll".into());
    }
    if let Some(interval) = object.get("poll_interval_secs") {
        match interval.as_u64() {
            Some(secs) if secs >= MIN_POLL_INTERVAL_SECS => {}
            _ => {
                return Err(format!(
                    "the poll interval must be at least {MIN_POLL_INTERVAL_SECS} seconds"
                ));
            }
        }
    }
    if let Some(audience) = text(settings, "push_audience") {
        let valid = url::Url::parse(&audience)
            .ok()
            .is_some_and(|url| url.has_host() && matches!(url.scheme(), "http" | "https"));
        if !valid {
            return Err("the push audience must be an absolute URL".into());
        }
    }
    let mode = delivery(settings);
    if mode == "push" || mode == "pull" {
        validate_pull_or_push(settings, mode, addon_settings)?;
    }
    Ok(())
}

pub struct GmailKind {
    wake: Arc<Notify>,
    jwks: Arc<jwks::Jwks>,
    account: Arc<Mutex<Option<String>>>,
}

impl GmailKind {
    pub fn new() -> Self {
        Self {
            wake: Arc::new(Notify::new()),
            jwks: Arc::new(jwks::Jwks::new()),
            account: Arc::new(Mutex::new(None)),
        }
    }

    pub fn wake_handle(&self) -> Arc<Notify> {
        self.wake.clone()
    }

    pub fn jwks_handle(&self) -> Arc<jwks::Jwks> {
        self.jwks.clone()
    }

    pub fn remember_account(&self, account: &str) {
        if !account.trim().is_empty() {
            *self.account.lock().unwrap_or_else(|p| p.into_inner()) =
                Some(account.trim().to_string());
        }
    }

    fn cached_account(&self) -> Option<String> {
        self.account.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}

impl Default for GmailKind {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl TriggerKind for GmailKind {
    fn id(&self) -> &'static str {
        ID
    }

    fn listing(&self) -> KindListing {
        KindListing {
            oauth: false,
            name: "New Gmail message",
            description: "A new message in a watched Gmail label starts a run",
            icon: "mail",
            fields: vec![
                KindField::new("label_ids", "Labels to watch", FieldType::StringList)
                    .default(json!(["INBOX"])),
                KindField::new("query", "Gmail query filter", FieldType::String)
                    .default(json!("")),
                KindField::new("include_body", "Include the body (capped at 8 KiB)", FieldType::Bool)
                    .default(json!(false)),
                KindField::new(
                    "mark_read",
                    "Mark messages read (not available in this version)",
                    FieldType::Bool,
                )
                .default(json!(false)),
                KindField::new("delivery", "Delivery", FieldType::Select)
                    .options(vec!["auto", "push", "pull", "poll"])
                    .default(json!("auto")),
                KindField::new("pubsub_topic", "Pub/Sub topic", FieldType::String).advanced(),
                KindField::new("subscription", "Pub/Sub subscription", FieldType::String).advanced(),
                KindField::new("push_audience", "Push audience", FieldType::String).advanced(),
                KindField::new("push_service_account", "Push service account", FieldType::String)
                    .advanced(),
                KindField::new("poll_interval_secs", "Seconds between polls", FieldType::Number)
                    .default(json!(DEFAULT_POLL_INTERVAL_SECS))
                    .advanced(),
            ],
        }
    }

    fn validate(&self, settings: &Value) -> Result<(), String> {
        validate_settings(settings, None)
    }

    fn validate_with_addon(
        &self,
        settings: &Value,
        addon_settings: Option<&Value>,
    ) -> Result<(), String> {
        validate_settings(settings, addon_settings)
    }

    fn when_full(&self) -> WhenFull {
        WhenFull::RefuseNew
    }

    fn is_public(&self) -> bool {
        true
    }

    fn authenticates_without_body(&self, trigger: &Trigger, request: &PushRequest) -> bool {
        push::authenticates_without_body(trigger, request, &self.jwks)
    }

    fn receive(&self, trigger: &Trigger, request: &PushRequest) -> Result<Intake, PushRefusal> {
        let Some(account) = self.cached_account() else {
            return Ok(Intake::Reject);
        };
        push::receive(trigger, request, &account, &self.jwks, &self.wake)
    }

    async fn receive_in(
        &self,
        deps: &crate::dependencies::VizierDependencies,
        trigger: &Trigger,
        request: &PushRequest,
    ) -> Result<Intake, PushRefusal> {
        let Some(account) = source::connected_account(deps, trigger).await else {
            tracing::debug!(trigger = %trigger.slug, reason = "no_account", "Google push refused");
            return Ok(Intake::Reject);
        };
        self.remember_account(&account);
        push::receive_with_deps(deps, trigger, request, &account, &self.jwks, &self.wake).await
    }

    fn source(&self) -> Option<Arc<dyn TriggerSource>> {
        Some(Arc::new(source::GmailSource::with_handles(
            self.wake.clone(),
            self.jwks.clone(),
            self.account.clone(),
        )) as Arc<dyn TriggerSource>)
    }
}

/// The addon's trigger kind; named after the addon so [`crate::triggers::TriggerKinds`] accepts it.
pub fn kinds() -> Vec<Arc<dyn TriggerKind>> {
    vec![Arc::new(GmailKind::new())]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind() -> GmailKind {
        GmailKind::new()
    }

    #[test]
    fn mark_read_is_refused_with_its_sentence() {
        let err = kind()
            .validate(&json!({ "mark_read": true }))
            .expect_err("mark_read cannot be saved on");
        assert_eq!(err, MARK_READ_REFUSAL);
    }

    #[test]
    fn pull_needs_the_addon_pull_switch_and_a_subscription() {
        let settings = json!({
            "delivery": "pull",
            "pubsub_topic": "projects/p/topics/t",
            "subscription": "projects/p/subscriptions/s"
        });
        assert!(kind().validate(&settings).is_err());
        assert!(kind()
            .validate_with_addon(&settings, Some(&json!({ "pubsub_pull": false })))
            .is_err());
        assert!(kind()
            .validate_with_addon(&settings, Some(&json!({ "pubsub_pull": true })))
            .is_ok());
        let missing = json!({ "delivery": "pull" });
        assert!(kind()
            .validate_with_addon(&missing, Some(&json!({ "pubsub_pull": true })))
            .is_err());
    }

    #[test]
    fn a_valid_poll_config_is_accepted() {
        assert!(kind()
            .validate(&json!({
                "label_ids": ["INBOX"],
                "query": "from:acme",
                "include_body": true,
                "delivery": "poll",
                "poll_interval_secs": 60
            }))
            .is_ok());
        assert!(kind()
            .validate(&json!({ "delivery": "poll", "poll_interval_secs": 59 }))
            .is_err());
        assert!(kind()
            .validate(&json!({ "delivery": "poll", "label_ids": [] }))
            .is_err());
        assert!(kind()
            .validate(&json!({ "delivery": "push", "pubsub_topic": "projects/p/topics/t" }))
            .is_err());
        assert!(kind()
            .validate(&json!({
                "delivery": "push",
                "pubsub_topic": "projects/p/topics/t",
                "subscription": "projects/p/subscriptions/s",
                "push_service_account": "gmail-api-push@system.gserviceaccount.com",
                "push_audience": "https://example.test/api/v1/hooks/x"
            }))
            .is_ok());
    }

    #[test]
    fn the_kind_is_public_refuses_when_full_and_has_a_source() {
        assert_eq!(kind().id(), ID);
        assert_eq!(kind().when_full(), WhenFull::RefuseNew);
        assert!(kind().is_public());
        assert_eq!(kind().source().map(|s| s.id()), Some(ID));
    }

    #[test]
    fn delivery_resolution_covers_auto_push_pull_and_poll() {
        let full = json!({
            "pubsub_topic": "projects/p/topics/t",
            "subscription": "projects/p/subscriptions/s",
            "push_service_account": "gmail-api-push@system.gserviceaccount.com"
        });
        let base = Some("https://vizier.example");
        // auto + everything -> push
        assert_eq!(
            resolve_delivery(&json!({ "delivery": "auto", "pubsub_topic": "projects/p/topics/t", "subscription": "projects/p/subscriptions/s", "push_service_account": "gmail-api-push@system.gserviceaccount.com" }), Some(&json!({"pubsub_pull": true})), base),
            DeliveryMode::Push
        );
        // auto + subscription + pull switch, no public address -> pull
        assert_eq!(
            resolve_delivery(&full, Some(&json!({"pubsub_pull": true})), None),
            DeliveryMode::Pull
        );
        // auto + nothing -> poll
        assert_eq!(resolve_delivery(&json!({}), None, base), DeliveryMode::Poll);
        // explicit modes keep working
        assert_eq!(
            resolve_delivery(&json!({ "delivery": "push", "pubsub_topic": "projects/p/topics/t", "subscription": "projects/p/subscriptions/s", "push_service_account": "gmail-api-push@system.gserviceaccount.com" }), None, base),
            DeliveryMode::Push
        );
        assert_eq!(
            resolve_delivery(&json!({"delivery": "pull", "pubsub_topic": "projects/p/topics/t", "subscription": "projects/p/subscriptions/s"}), Some(&json!({"pubsub_pull": true})), base),
            DeliveryMode::Pull
        );
        assert_eq!(
            resolve_delivery(&json!({"delivery": "poll"}), Some(&json!({"pubsub_pull": true})), base),
            DeliveryMode::Poll
        );
        // the addon switch without the granted scope is not a usable pull
        assert_eq!(
            resolve_delivery(
                &full,
                Some(&json!({"pubsub_pull": true, "granted_scopes": ["openid"]})),
                None
            ),
            DeliveryMode::Poll
        );
    }
}

