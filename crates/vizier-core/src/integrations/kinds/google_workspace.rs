//! The `google_workspace` addon: one connected Google account per agent, service switches and
//! minimal OAuth scopes.

use serde_json::{Map, Value, json};

use crate::{
    addons::google_workspace,
    agents::tools::google_workspace::for_service,
    integrations::{
        kind::{AgentToolContext, Contribution, FieldType, IntegrationKind, KindField, KindListing, OAuthSpec},
        oauth::{OAuthError, OAuthGrant},
    },
    schema::{AttentionReason, Integration, IntegrationFamily},
};

pub const ID: &str = "google_workspace";
pub const DEFAULT_NAME: &str = "Google Workspace";

pub const SCOPE_GMAIL_READONLY: &str = "https://www.googleapis.com/auth/gmail.readonly";
pub const SCOPE_GMAIL_COMPOSE: &str = "https://www.googleapis.com/auth/gmail.compose";
pub const SCOPE_CALENDAR_READONLY: &str = "https://www.googleapis.com/auth/calendar.readonly";
pub const SCOPE_DRIVE_READONLY: &str = "https://www.googleapis.com/auth/drive.readonly";
pub const SCOPE_DOCUMENTS_READONLY: &str = "https://www.googleapis.com/auth/documents.readonly";
pub const SCOPE_SPREADSHEETS_READONLY: &str =
    "https://www.googleapis.com/auth/spreadsheets.readonly";
pub const SCOPE_PUBSUB: &str = "https://www.googleapis.com/auth/pubsub";

pub const GMAIL_SCOPES: [&str; 2] = [SCOPE_GMAIL_READONLY, SCOPE_GMAIL_COMPOSE];
pub const CALENDAR_SCOPES: [&str; 1] = [SCOPE_CALENDAR_READONLY];
pub const DRIVE_SCOPES: [&str; 3] = [
    SCOPE_DRIVE_READONLY,
    SCOPE_DOCUMENTS_READONLY,
    SCOPE_SPREADSHEETS_READONLY,
];
pub const PUBSUB_SCOPES: [&str; 1] = [SCOPE_PUBSUB];
/// Basic identity, so `/userinfo` answers and the card can name the account. Not a service scope.
pub const OPENID_SCOPES: [&str; 2] = ["openid", "https://www.googleapis.com/auth/userinfo.email"];

fn bool_setting(settings: &Value, key: &str, default: bool) -> bool {
    settings.get(key).and_then(Value::as_bool).unwrap_or(default)
}

pub fn gmail_on(settings: &Value) -> bool {
    bool_setting(settings, "gmail", true)
}

pub fn calendar_on(settings: &Value) -> bool {
    bool_setting(settings, "calendar", false)
}

pub fn drive_on(settings: &Value) -> bool {
    bool_setting(settings, "drive", false)
}

pub fn pubsub_pull_on(settings: &Value) -> bool {
    bool_setting(settings, "pubsub_pull", false)
}

pub struct GoogleWorkspaceKind;

impl IntegrationKind for GoogleWorkspaceKind {
    fn id(&self) -> &'static str {
        ID
    }

    fn family(&self) -> IntegrationFamily {
        IntegrationFamily::Addon
    }

    fn listing(&self) -> KindListing {
        KindListing {
            oauth: true,
            name: "Google Workspace",
            description: "Read and draft Gmail messages from a connected Google account",
            icon: "google_workspace",
            fields: vec![
                KindField::new("client_id", "OAuth client id", FieldType::String).required(),
                KindField::new("client_secret", "OAuth client secret", FieldType::Secret)
                    .required(),
                KindField::new("refresh_token", "Refresh token", FieldType::Secret).generated(),
                KindField::new("account", "Connected account", FieldType::String).generated(),
                KindField::new("gmail", "Gmail: read and draft mail", FieldType::Bool)
                    .default(json!(true)),
                KindField::new("calendar", "Calendar: read events", FieldType::Bool)
                    .default(json!(false)),
                KindField::new("drive", "Drive, Docs and Sheets: read files", FieldType::Bool)
                    .default(json!(false)),
                KindField::new(
                    "pubsub_pull",
                    "Pull a Pub/Sub subscription (advanced; the only user of the Pub/Sub scope)",
                    FieldType::Bool,
                )
                .advanced()
                .default(json!(false)),
                KindField::new(
                    "allow_send",
                    "Allow sending mail (does nothing yet; this version has no send tool)",
                    FieldType::Bool,
                )
                .advanced()
                .default(json!(false)),
                KindField::new("granted_scopes", "Granted scopes", FieldType::StringList)
                    .generated(),
            ],
        }
    }

    fn validate(&self, _name: &str, settings: &Value) -> Result<(), String> {
        for key in ["client_id", "client_secret"] {
            let present = settings
                .get(key)
                .and_then(Value::as_str)
                .is_some_and(|value| !value.trim().is_empty());
            if !present && settings.get(key).and_then(Value::as_str).is_none() {
                return Err("the OAuth client id and client secret are required".into());
            }
            if !present {
                return Err("the OAuth client id and client secret are required".into());
            }
        }
        if !gmail_on(settings) && !calendar_on(settings) && !drive_on(settings) {
            return Err("turn on at least one service".into());
        }
        Ok(())
    }

    fn oauth(&self) -> Option<OAuthSpec> {
        Some(OAuthSpec {
            authorize_url: google_workspace::authorize_url(),
            token_url: google_workspace::token_url(),
            client_id_field: "client_id",
            client_secret_field: "client_secret",
            refresh_token_field: "refresh_token",
            account_field: "account",
            granted_scopes_field: "granted_scopes",
            authorize_params: &[("access_type", "offline"), ("prompt", "consent")],
        })
    }

    fn scopes(&self, settings: &Value) -> Vec<&'static str> {
        // `openid email` is what lets the account address be read; the service scopes stay minimal.
        let mut scopes = OPENID_SCOPES.to_vec();
        if gmail_on(settings) {
            scopes.extend(GMAIL_SCOPES);
        }
        if calendar_on(settings) {
            scopes.extend(CALENDAR_SCOPES);
        }
        if drive_on(settings) {
            scopes.extend(DRIVE_SCOPES);
        }
        if pubsub_pull_on(settings) {
            scopes.extend(PUBSUB_SCOPES);
        }
        scopes
    }

    fn connected(&self, settings: &Value) -> bool {
        settings
            .get("refresh_token")
            .and_then(Value::as_str)
            .is_some_and(|token| !token.trim().is_empty())
    }

    fn trigger_kinds(&self) -> Vec<std::sync::Arc<dyn crate::triggers::TriggerKind>> {
        google_workspace::trigger::kinds()
    }

    fn account_url(&self) -> Option<&'static str> {
        Some(google_workspace::account_url())
    }

    fn merge_oauth_grant(&self, settings: &Value, grant: &OAuthGrant) -> Result<Value, OAuthError> {
        let Some(refresh_token) = grant.refresh_token.as_deref().filter(|t| !t.trim().is_empty())
        else {
            return Err(OAuthError::Unusable);
        };
        let mut out = settings.as_object().cloned().unwrap_or_default();
        out.insert("refresh_token".into(), Value::String(refresh_token.to_string()));
        if let Some(account) = grant.account.as_deref().filter(|a| !a.trim().is_empty()) {
            out.insert("account".into(), Value::String(account.to_string()));
        }
        let granted: Vec<String> = match &grant.scope {
            Some(scope) => scope.split_whitespace().map(str::to_string).collect(),
            None => self.scopes(settings).into_iter().map(str::to_string).collect(),
        };
        out.insert("granted_scopes".into(), json!(granted));
        Ok(Value::Object(out))
    }

    fn contribute(&self, integration: &Integration, ctx: &AgentToolContext) -> Contribution {
        let mut effective = integration.clone();
        let mut settings = integration.settings.as_object().cloned().unwrap_or_default();
        let granted: Option<Vec<String>> = settings
            .get("granted_scopes")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            });
        let dead = integration
            .attention
            .as_deref()
            .is_some_and(|reason| reason != AttentionReason::ConsentRequired.as_str());
        let allowed = |scopes: &[&str]| -> bool {
            if dead {
                return false;
            }
            match &granted {
                Some(have) => scopes
                    .iter()
                    .all(|scope| have.iter().any(|item| item == scope)),
                None => true,
            }
        };
        if !allowed(&GMAIL_SCOPES) || !gmail_on(&integration.settings) {
            settings.insert("gmail".into(), Value::Bool(false));
        }
        if !allowed(&CALENDAR_SCOPES) || !calendar_on(&integration.settings) {
            settings.insert("calendar".into(), Value::Bool(false));
        }
        if !allowed(&DRIVE_SCOPES) || !drive_on(&integration.settings) {
            settings.insert("drive".into(), Value::Bool(false));
        }
        effective.settings = Value::Object(settings);
        Contribution {
            native: for_service(&effective, ctx),
            mcp: None,
            addon: Some(self.id()),
        }
    }
}

/// A settings object for tests and the callback, with the fields' defaults filled in.
pub fn with_defaults(mut settings: Map<String, Value>) -> Value {
    settings.entry("gmail").or_insert(Value::Bool(true));
    settings.entry("calendar").or_insert(Value::Bool(false));
    settings.entry("drive").or_insert(Value::Bool(false));
    settings.entry("allow_send").or_insert(Value::Bool(false));
    settings.entry("pubsub_pull").or_insert(Value::Bool(false));
    Value::Object(settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        integrations::kind::IntegrationKind,
        storage::{agent::AgentStorage, integration::IntegrationStorage},
    };

    fn settings(gmail: bool, calendar: bool, drive: bool, pull: bool) -> Value {
        json!({
            "client_id": "cid",
            "client_secret": "sec",
            "gmail": gmail,
            "calendar": calendar,
            "drive": drive,
            "pubsub_pull": pull,
        })
    }

    #[test]
    fn every_switch_combination_has_an_exact_scope_set() {
        for gmail in [false, true] {
            for calendar in [false, true] {
                for drive in [false, true] {
                    for pull in [false, true] {
                        let s = settings(gmail, calendar, drive, pull);
                        let mut expected: Vec<&str> = OPENID_SCOPES.to_vec();
                        if gmail {
                            expected.extend(GMAIL_SCOPES);
                        }
                        if calendar {
                            expected.extend(CALENDAR_SCOPES);
                        }
                        if drive {
                            expected.extend(DRIVE_SCOPES);
                        }
                        if pull {
                            expected.extend(PUBSUB_SCOPES);
                        }
                        assert_eq!(
                            GoogleWorkspaceKind.scopes(&s),
                            expected,
                            "gmail={gmail} calendar={calendar} drive={drive} pull={pull}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn validate_refuses_missing_client_fields_and_no_service() {
        let kind = GoogleWorkspaceKind;
        assert!(kind.validate("g", &json!({"client_id": "a", "client_secret": "b"})).is_ok());
        assert!(kind.validate("g", &json!({"client_id": "", "client_secret": "b"})).is_err());
        assert!(kind.validate("g", &json!({"client_id": "a", "client_secret": " "})).is_err());
        assert!(
            kind.validate(
                "g",
                &json!({"client_id": "a", "client_secret": "b", "gmail": false, "calendar": false, "drive": false})
            )
            .is_err()
        );
        assert!(
            kind.validate(
                "g",
                &json!({"client_id": "a", "client_secret": "b", "gmail": false, "calendar": true})
            )
            .is_ok()
        );
    }

    async fn test_ctx(deps: &crate::dependencies::VizierDependencies) -> crate::integrations::kind::AgentToolContext {
        crate::integrations::kind::AgentToolContext {
            agent_id: "a".into(),
            storage: deps.storage.clone(),
            health: Default::default(),
            file_manager: deps.file_manager.clone(),
            deps: deps.clone(),
        }
    }

    async fn test_deps() -> (crate::dependencies::VizierDependencies, tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap();
        let config = crate::config::VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        };
        let deps = crate::dependencies::VizierDependencies::new(config).await.unwrap();
        let config = crate::tests_support::agent_config("a");
        deps.storage.create_agent("a", &config).await.unwrap();
        let id = "g1".to_string();
        let integration = Integration {
            id: id.clone(),
            kind: ID.into(),
            family: IntegrationFamily::Addon,
            name: DEFAULT_NAME.into(),
            settings: json!({
                "client_id": "cid",
                "client_secret": "sec",
                "refresh_token": "refresh-secret",
                "gmail": true,
                "calendar": false,
                "drive": false,
                "granted_scopes": ["openid", "https://www.googleapis.com/auth/userinfo.email", SCOPE_GMAIL_READONLY, SCOPE_GMAIL_COMPOSE],
            }),
            enabled: true,
            attention: None,
            creator: None,
            agents: vec![],
            created_at: crate::time::now(),
            updated_at: crate::time::now(),
        };
        deps.storage
            .save_integration(
                &integration,
                Some("a"),
                &[crate::schema::EventDraft::new(
                    crate::schema::Requester::User("p".into()),
                    crate::schema::EventAction::Created,
                )],
            )
            .await
            .unwrap();
        (deps, dir, id)
    }

    #[tokio::test]
    async fn scope_escalation_marks_consent_required_and_keeps_the_granted_service() {
        let (deps, _dir, id) = test_deps().await;
        let caller = crate::integrations::access::Caller { user_id: "root", is_system: true, permissions: &[] };
        let actor = crate::integrations::service::Actor::Person(caller);
        let can_view = |_: &crate::schema::AgentConfig| true;
        let before = deps.storage.get_integration(&id).await.unwrap().unwrap();
        let ctx = test_ctx(&deps).await;
        let tools = GoogleWorkspaceKind.contribute(&before, &ctx).native.tools;
        assert_eq!(tools.len(), 5, "{:?}", tools.keys().collect::<Vec<_>>());
        assert!(tools.keys().all(|name| name.starts_with("google_workspace_gmail_")));
        assert_eq!(
            GoogleWorkspaceKind.scopes(&before.settings),
            vec!["openid", "https://www.googleapis.com/auth/userinfo.email", SCOPE_GMAIL_READONLY, SCOPE_GMAIL_COMPOSE]
        );

        let new_settings = json!({
            "client_id": "cid",
            "client_secret": "sec",
            "refresh_token": "refresh-secret",
            "gmail": true,
            "calendar": true,
            "drive": false,
            "granted_scopes": ["openid", "https://www.googleapis.com/auth/userinfo.email", SCOPE_GMAIL_READONLY, SCOPE_GMAIL_COMPOSE],
        });
        crate::integrations::service::update(
            &deps,
            &actor,
            &id,
            crate::integrations::service::IntegrationPatch {
                settings: Some(new_settings),
                ..Default::default()
            },
            &can_view,
        )
        .await
        .unwrap();
        let escalated = deps.storage.get_integration(&id).await.unwrap().unwrap();
        assert_eq!(escalated.attention.as_deref(), Some("consent_required"));
        let tools = GoogleWorkspaceKind.contribute(&escalated, &ctx).native.tools;
        assert_eq!(tools.len(), 5, "Gmail tools stay while calendar lacks consent");
        assert!(tools.keys().all(|name| !name.contains("calendar")));

        // Reconnect: the wider grant replaces the old one and clears the mark.
        let merged = GoogleWorkspaceKind
            .merge_oauth_grant(
                &escalated.settings,
                &OAuthGrant {
                    refresh_token: Some("refresh-secret".into()),
                    access_token: Some("token".into()),
                    expires_in: Some(3600),
                    scope: Some(format!(
                        "{SCOPE_GMAIL_READONLY} {SCOPE_GMAIL_COMPOSE} {SCOPE_CALENDAR_READONLY}"
                    )),
                    account: Some("p@example.com".into()),
                },
            )
            .unwrap();
        let mut reconnected = escalated.clone();
        reconnected.settings = merged;
        deps.storage.save_integration(&reconnected, None, &[]).await.unwrap();
        crate::integrations::attention::clear(&deps, &id).await.unwrap();
        let reconnected = deps.storage.get_integration(&id).await.unwrap().unwrap();
        assert!(reconnected.attention.is_none());
        let old: std::collections::HashSet<_> =
            ["openid", "https://www.googleapis.com/auth/userinfo.email", SCOPE_GMAIL_READONLY, SCOPE_GMAIL_COMPOSE].into_iter().collect();
        let added: Vec<_> = GoogleWorkspaceKind
            .scopes(&reconnected.settings)
            .into_iter()
            .filter(|scope| !old.contains(scope))
            .collect();
        assert_eq!(added, vec![SCOPE_CALENDAR_READONLY]);
    }

    #[tokio::test]
    async fn gmail_off_or_attention_means_zero_tools_and_no_gmail_scope() {
        let (deps, _dir, id) = test_deps().await;
        let ctx = test_ctx(&deps).await;
        let mut off = deps.storage.get_integration(&id).await.unwrap().unwrap();
        off.settings["gmail"] = json!(false);
        off.settings["calendar"] = json!(true);
        off.settings["granted_scopes"] = json!([SCOPE_CALENDAR_READONLY]);
        let tools = crate::integrations::kinds::google_workspace::GoogleWorkspaceKind
            .contribute(&off, &ctx)
            .native
            .tools;
        assert_eq!(tools.len(), 2, "{:?}", tools.keys().collect::<Vec<_>>());
        assert!(
            tools
                .keys()
                .all(|name| name.starts_with("google_workspace_calendar_"))
        );
        assert!(
            !GoogleWorkspaceKind
                .scopes(&off.settings)
                .contains(&SCOPE_GMAIL_READONLY)
        );
        let mut broken = deps.storage.get_integration(&id).await.unwrap().unwrap();
        broken.attention = Some("invalid_grant".into());
        assert!(GoogleWorkspaceKind.contribute(&broken, &ctx).native.tools.is_empty());
    }

    #[test]
    fn the_listing_declares_the_contract_fields_and_oauth() {
        let listing = GoogleWorkspaceKind.listing();
        assert!(listing.oauth);
        let keys: Vec<&str> = listing.fields.iter().map(|f| f.key).collect();
        for key in [
            "client_id",
            "client_secret",
            "account",
            "gmail",
            "calendar",
            "drive",
            "pubsub_pull",
            "allow_send",
            "granted_scopes",
            "refresh_token",
        ] {
            assert!(keys.contains(&key), "missing {key}: {keys:?}");
        }
        assert!(GoogleWorkspaceKind.oauth().is_some());
    }

    #[test]
    fn a_grant_without_a_refresh_token_is_unusable_and_with_one_is_connected() {
        let kind = GoogleWorkspaceKind;
        let base = settings(true, false, false, false);
        let mut grant = OAuthGrant {
            refresh_token: None,
            access_token: Some("a".into()),
            expires_in: Some(3600),
            scope: Some(format!("{SCOPE_GMAIL_READONLY} {SCOPE_GMAIL_COMPOSE}")),
            account: Some("p@example.com".into()),
        };
        assert_eq!(kind.merge_oauth_grant(&base, &grant), Err(OAuthError::Unusable));
        grant.refresh_token = Some("refresh-secret".into());
        let merged = kind.merge_oauth_grant(&base, &grant).unwrap();
        assert_eq!(merged["refresh_token"], "refresh-secret");
        assert_eq!(merged["account"], "p@example.com");
        assert_eq!(merged["granted_scopes"].as_array().unwrap().len(), 2);
        assert!(kind.connected(&merged));
        assert!(!kind.connected(&base));
    }
}
