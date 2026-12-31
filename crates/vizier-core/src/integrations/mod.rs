//! Integrations: channel connections, addons and MCP servers,
//! stored once and attached to agents. Kind-specific behaviour lives behind
//! [`kind::IntegrationKind`]; this module holds the registry, the per-agent integration tool
//! layer and the shared helpers.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, RwLock};

use arc_swap::ArcSwap;

use crate::{
    agents::{
        mcp::McpServer,
        tools::{AddonTools, VizierToolSet},
    },
    schema::{Integration, IntegrationFamily, IntegrationStatus},
};

pub mod access;
pub mod effective;
pub mod install;
pub mod kind;
pub mod kinds;
pub mod policy;
pub mod references;
pub mod resolve;
pub mod service;

use kind::{AgentToolContext, Contribution, IntegrationKind};

pub use crate::utils::{MASK, mask_secret};

/// Every integration kind the binary knows, registered in one place.
pub struct IntegrationKinds {
    kinds: Vec<Arc<dyn IntegrationKind>>,
    /// Kinds that come and go while Vizier runs. They never take the id of a fixed one.
    changing: ArcSwap<Vec<Arc<dyn IntegrationKind>>>,
    /// Built-in kinds this build left out, by id, with the engine flag that brings each back, so
    /// a request for one is refused as a missing capability rather than an unknown kind.
    absent: Vec<(&'static str, &'static str)>,
}

impl IntegrationKinds {
    pub fn builtin() -> Self {
        Self {
            changing: ArcSwap::default(),
            kinds: vec![
                #[cfg(feature = "channel-discord")]
                Arc::new(kinds::discord::DiscordKind),
                #[cfg(feature = "channel-telegram")]
                Arc::new(kinds::telegram::TelegramKind),
                #[cfg(feature = "channel-whatsapp")]
                Arc::new(kinds::whatsapp::WhatsAppKind),
                Arc::new(kinds::brave_search::BraveSearchKind),
                #[cfg(feature = "addon-searxng")]
                Arc::new(kinds::searxng::SearxngKind),
                #[cfg(feature = "addon-metavizier")]
                Arc::new(kinds::metavizier::MetavizierKind),
                Arc::new(kinds::http::HttpKind),
                Arc::new(kinds::shell::ShellKind),
                #[cfg(feature = "addon-documents")]
                Arc::new(kinds::office::OfficeKind),
                Arc::new(kinds::mcp::McpKind),
                Arc::new(kinds::web_browser::WebBrowserKind),
                Arc::new(kinds::computer_use::ComputerUseKind),
            ],
            absent: vec![
                #[cfg(not(feature = "channel-discord"))]
                ("discord", "channel-discord"),
                #[cfg(not(feature = "channel-telegram"))]
                ("telegram", "channel-telegram"),
                #[cfg(not(feature = "channel-whatsapp"))]
                ("whatsapp", "channel-whatsapp"),
                #[cfg(not(feature = "addon-searxng"))]
                ("searxng", "addon-searxng"),
                #[cfg(not(feature = "addon-metavizier"))]
                ("metavizier", "addon-metavizier"),
                #[cfg(not(feature = "addon-documents"))]
                ("office", "addon-documents"),
            ],
        }
    }

    /// The engine flag a kind id needs and this build lacks: a left-out built-in kind, or a
    /// registered kind whose `required_flag` is off. `None` when the kind can be used or is
    /// simply unknown.
    pub fn missing_flag(&self, id: &str) -> Option<&'static str> {
        match self.get(id) {
            Some(kind) => kind.required_flag().filter(|flag| !crate::build::has_flag(flag)),
            None => self.absent.iter().find(|(absent, _)| *absent == id).map(|(_, flag)| *flag),
        }
    }

    /// Add a host's own kinds. One whose id is already taken is left out.
    pub fn with(mut self, kinds: Vec<Arc<dyn IntegrationKind>>) -> Self {
        for kind in kinds {
            if self.get(kind.id()).is_none() {
                self.kinds.push(kind);
            }
        }
        self
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn IntegrationKind>> {
        self.fixed(id).or_else(|| self.changing.load().iter().find(|kind| kind.id() == id).cloned())
    }

    /// The kind with this id that is there for as long as Vizier runs.
    pub fn fixed(&self, id: &str) -> Option<Arc<dyn IntegrationKind>> {
        self.kinds.iter().find(|kind| kind.id() == id).cloned()
    }

    /// Replace the kinds that come and go. One whose id a fixed kind has, present in this build or
    /// left out, is not taken.
    pub fn replace_changing(&self, kinds: Vec<Arc<dyn IntegrationKind>>) {
        let free = |id: &str| self.fixed(id).is_none() && !self.absent.iter().any(|(absent, _)| *absent == id);
        self.changing.store(Arc::new(kinds.into_iter().filter(|kind| free(kind.id())).collect()));
    }

    /// Every integration kind.
    pub fn all(&self) -> Vec<Arc<dyn IntegrationKind>> {
        self.kinds.iter().chain(self.changing.load().iter()).cloned().collect()
    }

    pub fn by_family(&self, family: Option<IntegrationFamily>) -> Vec<Arc<dyn IntegrationKind>> {
        let mut kinds = self.all();
        kinds.retain(|kind| family.is_none_or(|f| kind.family() == f));
        kinds
    }

    /// Category names reserved for addons, attached or not.
    pub fn addon_ids(&self) -> Vec<String> {
        self.by_family(Some(IntegrationFamily::Addon))
            .iter()
            .map(|kind| kind.id().to_string())
            .collect()
    }
}

impl crate::encryption::IntegrationSecretPaths for IntegrationKinds {
    /// The secret paths declared by a kind's listing: a `Secret` field is the top-level key, a
    /// `SecretMap` is `<key>.*` (every value; names stay readable). `None` for an unknown kind,
    /// which makes storage protect the whole settings blob.
    fn secret_paths(&self, kind: &str) -> Option<Vec<String>> {
        let kind = self.get(kind)?;
        Some(
            kind.listing()
                .fields
                .into_iter()
                .filter_map(|field| match field.field_type {
                    kind::FieldType::Secret => Some(field.key.to_string()),
                    kind::FieldType::SecretMap => Some(format!("{}.*", field.key)),
                    _ => None,
                })
                .collect(),
        )
    }

    fn may_change(&self, kind: &str) -> bool {
        self.fixed(kind).is_none()
    }
}

/// Addon errors by integration id, written by addon tools (an auth failure) and cleared on
/// their next success.
#[derive(Clone, Default)]
pub struct IntegrationHealth(Arc<RwLock<HashMap<String, String>>>);

impl IntegrationHealth {
    pub fn fail(&self, integration_id: &str, error: String) {
        self.0
            .write()
            .unwrap_or_else(|p| p.into_inner())
            .insert(integration_id.to_string(), error);
    }

    pub fn clear(&self, integration_id: &str) {
        self.0
            .write()
            .unwrap_or_else(|p| p.into_inner())
            .remove(integration_id);
    }

    pub fn get(&self, integration_id: &str) -> Option<String> {
        self.0
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .get(integration_id)
            .cloned()
    }
}

/// What a contribution was built from: rebuilt only when this changes.
type Fingerprint = (String, String, serde_json::Value, u64);

#[derive(Clone)]
struct Entry {
    fingerprint: Fingerprint,
    contribution: Contribution,
}

/// The swappable half of an agent's tools: what its attached integrations contribute.
/// Rebuilt on every integration change, carrying over unchanged contributions —
/// and with them their `McpServer` connections — from the previous one.
#[derive(Clone, Default)]
pub struct IntegrationTools {
    entries: HashMap<String, Entry>,
    pub native: VizierToolSet,
    pub addons: BTreeMap<String, AddonTools>,
    pub mcp: HashMap<String, Arc<McpServer>>,
    /// The agent's self-management tools, present only while a family is granted.
    /// Rebuilt on every refresh; cheap.
    pub self_management: VizierToolSet,
    /// The install revision this was composed at: once a newer one exists, something here may
    /// have been turned off.
    pub revision: i64,
    /// [`effective::InUse::secrets_seen`] of what this was composed from.
    pub secrets_seen: Option<i64>,
    /// [`crate::plugins::host::Plugins::generation`] this was composed at.
    pub plugins: u64,
    /// The secrets filled into the connections in use.
    secret_values: Vec<String>,
    /// What all work with these tools goes through.
    pub gate: crate::plugins::hooks::Gate,
}

impl IntegrationTools {
    /// The redactor work with these tools starts with: it knows what the connections were given.
    pub fn redactor(&self) -> Arc<crate::secrets::SecretRedactor> {
        Arc::new(crate::secrets::SecretRedactor::with_values(self.secret_values.iter().cloned()))
    }

    /// The hooks its integrations brought, in no order.
    pub(crate) fn hooks(&self) -> Vec<crate::plugins::hooks::AgentHook> {
        let mut entries: Vec<_> = self.entries.iter().collect();
        entries.sort_by_key(|(id, _)| id.as_str());
        entries.into_iter().flat_map(|(_, entry)| entry.contribution.hooks.clone()).collect()
    }

    /// Nothing, because storage gave no answer. Older than every revision, so the next start of
    /// work asks again.
    pub fn unread() -> Self {
        Self { revision: -1, ..Self::default() }
    }

    /// Contributions of the enabled, complete integrations among `integrations`.
    pub fn build(
        kinds: &IntegrationKinds,
        integrations: &[Integration],
        ctx: &AgentToolContext,
        previous: Option<&IntegrationTools>,
    ) -> Self {
        let mut tools = Self::default();
        let mut ordered: Vec<&Integration> = integrations.iter().filter(|i| i.enabled).collect();
        ordered.sort_by(|a, b| a.id.cmp(&b.id));

        for integration in ordered {
            tools.secret_values.extend(integration.secret_values.iter().cloned());
            let Some(kind) = kinds.get(&integration.kind) else {
                tracing::warn!(
                    integration = %integration.id,
                    kind = %integration.kind,
                    "unknown integration kind, ignored"
                );
                continue;
            };
            if !kind.missing(&integration.settings).is_empty() {
                continue;
            }
            let fingerprint = (
                integration.kind.clone(),
                integration.name.clone(),
                integration.settings.clone(),
                kind.version(),
            );
            let reused = previous
                .and_then(|p| p.entries.get(&integration.id))
                .filter(|entry| entry.fingerprint == fingerprint)
                .map(|entry| entry.contribution.clone());
            let contribution = match reused {
                Some(contribution) => contribution,
                None => {
                    let contribution = kind.contribute(integration, ctx);
                    // In the background: no turn waits on a connect (#53).
                    if let Some((_, server)) = &contribution.mcp {
                        server.warm_up();
                    }
                    contribution
                }
            };

            match contribution.addon.clone() {
                Some(addon) => {
                    let entry =
                        tools
                            .addons
                            .entry(addon.to_string())
                            .or_insert_with(|| AddonTools {
                                description: kind.listing().description.to_string(),
                                toolset: VizierToolSet::new(),
                            });
                    entry
                        .toolset
                        .tools
                        .extend(contribution.native.tools.clone());
                }
                None => tools.native.tools.extend(contribution.native.tools.clone()),
            }
            if let Some((name, server)) = &contribution.mcp {
                tools.mcp.insert(name.clone(), server.clone());
            }
            tools.entries.insert(
                integration.id.clone(),
                Entry {
                    fingerprint,
                    contribution,
                },
            );
        }
        tools
    }

    /// The MCP server an integration contributes to this agent, if it is in use.
    pub fn mcp_server(&self, integration_id: &str) -> Option<&Arc<McpServer>> {
        self.entries
            .get(integration_id)
            .and_then(|entry| entry.contribution.mcp.as_ref())
            .map(|(_, server)| server)
    }
}

/// One agent's view of an integration attached to it, from the agent's own snapshot and the
/// addon health map. Channel connections are answered by `ChannelConnections` instead, and what
/// the install turned off by `service::agent_statuses`, which needs no running agent for it.
pub fn agent_status(
    kind: &dyn IntegrationKind,
    integration: &Integration,
    snapshot: &IntegrationTools,
    health: &IntegrationHealth,
) -> IntegrationStatus {
    if !integration.enabled {
        return IntegrationStatus::Disabled;
    }
    let missing = kind.missing(&integration.settings);
    if !missing.is_empty() {
        return IntegrationStatus::Incomplete { missing };
    }
    if let Some(server) = snapshot.mcp_server(&integration.id) {
        return server.status();
    }
    if let Some(last_error) = kind.trouble() {
        return IntegrationStatus::Failed { last_error };
    }
    match health.get(&integration.id) {
        Some(last_error) => IntegrationStatus::Failed { last_error },
        None if snapshot.entries.contains_key(&integration.id) => {
            IntegrationStatus::Running { tools: None }
        }
        // Saved after the snapshot was composed; the refresh is on its way.
        None => IntegrationStatus::Connecting,
    }
}

#[cfg(test)]
mod tests {
    
    use serde_json::json;

    use super::*;
    use crate::{
        agents::tools::{BaseTools, compose},
        storage::{VizierStorage, sqlite::SqlStorage},
    };

    /// The folder has to outlive the context.
    async fn ctx() -> (AgentToolContext, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let config = crate::config::VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        };
        let deps = crate::dependencies::VizierDependencies::new(config).await.unwrap();
        let ctx = AgentToolContext {
            agent_id: "dp-a".into(),
            storage: deps.storage.clone(),
            health: IntegrationHealth::default(),
            file_manager: deps.file_manager.clone(),
            deps,
        };
        (ctx, dir)
    }

    #[test]
    fn a_left_out_kind_names_its_flag_and_a_present_one_none() {
        let kinds = IntegrationKinds::builtin();
        for (id, flag) in [
            ("discord", "channel-discord"),
            ("telegram", "channel-telegram"),
            ("whatsapp", "channel-whatsapp"),
            ("searxng", "addon-searxng"),
            ("metavizier", "addon-metavizier"),
            ("office", "addon-documents"),
        ] {
            let on = crate::build::has_flag(flag);
            assert_eq!(kinds.get(id).is_some(), on, "{id} is registered exactly when {flag} is on");
            assert_eq!(kinds.missing_flag(id), (!on).then_some(flag), "{id}");
            if let Some(kind) = kinds.get(id) {
                assert_eq!(kind.required_flag(), Some(flag), "{id} declares its flag");
            }
        }
        assert_eq!(kinds.missing_flag("mcp"), None);
        assert_eq!(kinds.missing_flag("no-such-kind"), None);
    }

    struct Named(&'static str);

    impl IntegrationKind for Named {
        fn id(&self) -> &str {
            self.0
        }
        fn family(&self) -> IntegrationFamily {
            IntegrationFamily::Addon
        }
        fn listing(&self) -> kind::KindListing {
            kind::KindListing { name: self.0.into(), description: "".into(), icon: "".into(), fields: vec![] }
        }
        fn validate(&self, _: &str, _: &serde_json::Value) -> Result<(), String> {
            Ok(())
        }
        fn contribute(&self, _: &Integration, _: &AgentToolContext) -> Contribution {
            Contribution::default()
        }
    }

    #[test]
    fn changing_kinds_come_and_go_but_never_replace_a_fixed_one() {
        let kinds = IntegrationKinds::builtin();
        let before = kinds.all().len();
        kinds.replace_changing(vec![Arc::new(Named("weather")), Arc::new(Named("shell")), Arc::new(Named("office"))]);
        assert_eq!(kinds.all().len(), before + 1);
        assert_eq!(kinds.get("shell").unwrap().listing().name, "Shell");
        assert!(kinds.addon_ids().contains(&"weather".to_string()));
        kinds.replace_changing(vec![]);
        assert!(kinds.get("weather").is_none());
    }

    /// Without the mark every setting is locked along with a shared secret, so each kind says
    /// which of its settings decide where the secret goes.
    #[test]
    fn a_kind_with_a_secret_says_where_it_is_sent() {
        for kind in IntegrationKinds::builtin().by_family(Some(IntegrationFamily::Addon)) {
            let fields = kind.listing().fields;
            let secret = |f: &kind::KindField| matches!(f.field_type, kind::FieldType::Secret | kind::FieldType::SecretMap);
            let others = fields.iter().any(|f| !secret(f));
            if fields.iter().any(secret) && others {
                assert!(fields.iter().any(|f| f.sent_to.is_some()), "{} marks no field with sent_to", kind.id());
            }
        }
    }

    fn integration(
        id: &str,
        kind: &str,
        family: IntegrationFamily,
        name: &str,
        settings: serde_json::Value,
    ) -> Integration {
        Integration {
            id: id.into(),
            kind: kind.into(),
            family,
            name: name.into(),
            settings,
            enabled: true,
            creator: None,
            agents: vec!["dp-a".into()],
            created_at: crate::time::now(),
            updated_at: crate::time::now(),
            global: false,
            secret_values: Default::default(),
        }
    }

    fn fs(args: &[&str]) -> Integration {
        integration(
            "mcp-1",
            "mcp",
            IntegrationFamily::Mcp,
            "fs",
            json!({"transport": "local", "command": "vizier-test-no-such-command", "args": args}),
        )
    }

    fn brave(key: &str) -> Integration {
        integration(
            "brave-1",
            "brave_search",
            IntegrationFamily::Addon,
            "brave",
            json!({"api_key": key}),
        )
    }

    #[tokio::test]
    async fn an_unrelated_change_keeps_the_mcp_connection() {
        let kinds = IntegrationKinds::builtin();
        let (ctx, _dir) = ctx().await;
        let first = IntegrationTools::build(&kinds, &[fs(&["a"]), brave("one")], &ctx, None);
        let second =
            IntegrationTools::build(&kinds, &[fs(&["a"]), brave("two")], &ctx, Some(&first));
        assert!(Arc::ptr_eq(&first.mcp["fs"], &second.mcp["fs"]));
        assert_eq!(second.addons["brave_search"].toolset.tools.len(), 2);
    }

    #[tokio::test]
    async fn a_changed_server_is_replaced() {
        let kinds = IntegrationKinds::builtin();
        let (ctx, _dir) = ctx().await;
        let first = IntegrationTools::build(&kinds, &[fs(&["a"])], &ctx, None);
        let second = IntegrationTools::build(&kinds, &[fs(&["b"])], &ctx, Some(&first));
        assert!(!Arc::ptr_eq(&first.mcp["fs"], &second.mcp["fs"]));

        let gone = IntegrationTools::build(&kinds, &[], &ctx, Some(&second));
        assert!(gone.mcp.is_empty());
    }

    #[tokio::test]
    async fn disabled_and_incomplete_integrations_contribute_nothing() {
        let kinds = IntegrationKinds::builtin();
        let mut off = brave("key");
        off.enabled = false;
        let tools = IntegrationTools::build(&kinds, &[off, brave("")], &ctx().await.0, None);
        assert!(tools.addons.is_empty());
    }

    #[cfg(feature = "addon-documents")]
    #[tokio::test]
    async fn the_office_addon_contributes_its_tools_only_while_enabled() {
        let kinds = IntegrationKinds::builtin();
        let on = integration(
            "office-1",
            "office",
            IntegrationFamily::Addon,
            "Office",
            json!({}),
        );
        let tools = IntegrationTools::build(&kinds, std::slice::from_ref(&on), &ctx().await.0, None);
        let names: Vec<String> = tools.addons["office"]
            .toolset
            .tools
            .keys()
            .cloned()
            .collect();
        assert_eq!(names.len(), 9, "{names:?}");
        assert!(names.iter().all(|n| n.starts_with("office_")), "{names:?}");

        let mut off = on;
        off.enabled = false;
        let tools = IntegrationTools::build(&kinds, &[off], &ctx().await.0, None);
        assert!(!tools.addons.contains_key("office"));
    }

    /// The encryption paths come from the same listing that redaction uses: a `Secret` field is
    /// its key, a `SecretMap` is `<key>.*`, and everything else is not secret.
    #[test]
    fn secret_paths_match_each_kind_listing() {
        use crate::encryption::IntegrationSecretPaths;

        let kinds = IntegrationKinds::builtin();
        #[cfg(feature = "channel-discord")]
        assert_eq!(kinds.secret_paths("discord").unwrap(), ["token"]);
        #[cfg(feature = "channel-telegram")]
        assert_eq!(kinds.secret_paths("telegram").unwrap(), ["token"]);
        assert_eq!(kinds.secret_paths("brave_search").unwrap(), ["api_key"]);
        assert_eq!(kinds.secret_paths("mcp").unwrap(), ["env.*", "headers.*"]);
        assert_eq!(kinds.secret_paths("retired_kind"), None);

        for kind in kinds.by_family(None) {
            let paths = kinds.secret_paths(kind.id()).unwrap();
            for field in kind.listing().fields {
                match field.field_type {
                    kind::FieldType::Secret => assert!(paths.contains(&field.key.to_string())),
                    kind::FieldType::SecretMap => {
                        assert!(paths.contains(&format!("{}.*", field.key)))
                    }
                    _ => assert!(!paths.iter().any(|p| *p == field.key)),
                }
            }
        }
    }

    #[tokio::test]
    async fn identical_inputs_compose_identical_categories() {
        let kinds = IntegrationKinds::builtin();
        let (ctx, _dir) = ctx().await;
        let base = BaseTools::empty_for_tests(kinds.addon_ids());
        let integrations = [fs(&["a"]), brave("key")];
        let a = compose(
            &base,
            Arc::new(IntegrationTools::build(&kinds, &integrations, &ctx, None)),
        );
        let b = compose(
            &base,
            Arc::new(IntegrationTools::build(&kinds, &integrations, &ctx, None)),
        );
        assert_eq!(a.categories, b.categories);
        let names: Vec<&str> = a.categories.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["brave_search", "fs"]);
    }

    /// Research R12: every tool an addon contributes is named `<addon id>_…`.
    #[tokio::test]
    async fn every_addon_tool_is_namespaced_by_its_addon() {
        let kinds = IntegrationKinds::builtin();
        for kind in kinds.by_family(Some(IntegrationFamily::Addon)) {
            // Its tools are client tools the desktop window declares, never the engine's.
            if [kinds::web_browser::ID, kinds::computer_use::ID].contains(&kind.id()) {
                continue;
            }
            let settings: serde_json::Map<String, serde_json::Value> = kind
                .listing()
                .fields
                .iter()
                .filter(|field| field.required)
                .map(|field| (field.key.to_string(), json!("placeholder-value")))
                .collect();
            let addon = integration("x", kind.id(), kind.family(), "x", settings.into());
            let contribution = kind.contribute(&addon, &ctx().await.0);
            assert_eq!(contribution.addon, Some(kind.id().into()));
            assert!(
                !contribution.native.tools.is_empty(),
                "{} contributes nothing",
                kind.id()
            );
            // The HTTP addon deliberately keeps the names agents already call it by; every
            // other addon namespaces its tools.
            let legacy = ["fetch", "http_client"];
            for name in contribution.native.tools.keys() {
                if kind.id() == "http" {
                    assert!(legacy.contains(&name.as_str()), "{name}");
                } else {
                    assert!(name.starts_with(&format!("{}_", kind.id())), "{name}");
                }
            }
        }
    }
}

#[cfg(test)]
mod host_kind_tests {
    use super::*;

    #[test]
    fn a_hosts_kind_is_added_beside_the_built_in_ones() {
        let count = IntegrationKinds::builtin().all().len();
        let taken = IntegrationKinds::builtin().with(vec![Arc::new(kinds::shell::ShellKind)]);
        assert_eq!(taken.all().len(), count);
        let mut without = IntegrationKinds::builtin();
        without.kinds.retain(|kind| kind.id() != kinds::shell::ID);
        assert!(without.get(kinds::shell::ID).is_none());
        let added = without.with(vec![Arc::new(kinds::shell::ShellKind)]);
        assert!(added.addon_ids().contains(&kinds::shell::ID.to_string()));
    }
}
