//! What an administrator decided, laid over what an agent has. Nothing here changes an agent's
//! own setup: a policy that is lifted leaves everything as it was, and a new agent is covered
//! without copying anything to it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use anyhow::Result;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::{
    integrations::{
        IntegrationKinds,
        kind::{FieldType, IntegrationKind, secret_strings},
    },
    schema::{
        GlobalServer, Integration, IntegrationFamily,
        policy::{Availability, ConnectionPolicy, Hold, PolicyRule, PolicySubject, PolicySubjectKind},
    },
    secrets::reference,
    storage::{VizierStorage, connection_policy::ConnectionPolicyStorage, install_integration::InstallIntegrationStorage},
};

/// The id of an addon an agent has only through a policy: `policy:<kind>`.
pub const POLICY_ID: &str = "policy:";

pub fn policy_id(kind: &str) -> String {
    format!("{POLICY_ID}{kind}")
}

/// What the policies say, as read for one agent.
#[derive(Debug, Clone, Default)]
pub struct AgentPolicies {
    policies: BTreeMap<PolicySubject, PolicyRule>,
    opted_out: BTreeSet<PolicySubject>,
}

impl AgentPolicies {
    pub async fn read(storage: &VizierStorage, agent_id: &str) -> Result<Self> {
        let policies = storage.list_policies().await?;
        if policies.is_empty() {
            return Ok(Self::default());
        }
        Ok(Self::new(&policies, storage.opt_outs(agent_id).await?, agent_id))
    }

    pub fn new(policies: &[ConnectionPolicy], opted_out: BTreeSet<PolicySubject>, agent_id: &str) -> Self {
        let rules = policies.iter().map(|policy| (policy.subject.clone(), policy.for_agent(agent_id)));
        Self { policies: rules.filter(|(_, rule)| !rule.is_empty()).collect(), opted_out }
    }

    pub fn is_empty(&self) -> bool {
        self.policies.is_empty()
    }

    pub fn rule(&self, subject: &PolicySubject) -> Option<&PolicyRule> {
        self.policies.get(subject)
    }

    pub fn addon(&self, kind: &str) -> Option<&PolicyRule> {
        self.rule(&PolicySubject::addon(kind))
    }

    pub fn availability(&self, subject: &PolicySubject) -> Availability {
        self.rule(subject).map_or(Availability::Available, |rule| rule.availability)
    }

    /// Kinds of addon the agent must have.
    pub fn required_addons(&self) -> BTreeSet<String> {
        let required = |(subject, rule): (&PolicySubject, &PolicyRule)| {
            (subject.kind == PolicySubjectKind::Addon && rule.availability == Availability::Required)
                .then(|| subject.id.clone())
        };
        self.policies.iter().filter_map(required).collect()
    }

    pub fn opted_out(&self, subject: &PolicySubject) -> bool {
        self.opted_out.contains(subject)
    }

    /// Whether the agent has `subject` without having set it up itself.
    fn gives(&self, subject: &PolicySubject) -> bool {
        match self.availability(subject) {
            Availability::Required => true,
            Availability::Default => !self.opted_out(subject),
            Availability::Available => false,
        }
    }

    /// The global servers the agent has through a policy, given the ones it is connected to and
    /// its own. One on by default gives way to a server of the agent's own by that name.
    pub fn given_servers(&self, all: Vec<GlobalServer>, own: &[Integration]) -> Vec<GlobalServer> {
        all.into_iter()
            .filter(|server| {
                let subject = PolicySubject::server(&server.id);
                let own_name = || own.iter().any(|i| i.family == IntegrationFamily::Mcp && i.name == server.name);
                self.gives(&subject) && (self.availability(&subject) == Availability::Required || !own_name())
            })
            .collect()
    }

    fn has_servers(&self) -> bool {
        self.policies.keys().any(|subject| subject.kind == PolicySubjectKind::Server)
    }
}

/// What a policy puts into one connection's settings.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Held {
    /// Values taken from the policy, with references to global secrets in place.
    pub values: Map<String, Value>,
    /// Fields the agent's people can't set. One without a value in `values` is left empty.
    pub locked: BTreeSet<String>,
    /// Fields with a value the agent's people may replace.
    pub defaults: BTreeSet<String>,
}

fn empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::String(text)) => text.trim().is_empty(),
        Some(_) => false,
    }
}

/// The fields of `kind` that `rule` locks. Sharing a secret also locks every setting that decides
/// where it is sent, or the first person to point the address at themselves would have it. A kind
/// that marks none of its settings has them all locked.
pub fn locked_fields(kind: &dyn IntegrationKind, rule: &PolicyRule) -> BTreeSet<String> {
    let mut locked: BTreeSet<String> =
        rule.settings.iter().filter(|(_, held)| held.hold == Hold::Locked).map(|(field, _)| field.clone()).collect();
    let fields = kind.listing().fields;
    let is_secret = |f: FieldType| matches!(f, FieldType::Secret | FieldType::SecretMap);
    let shares = fields.iter().any(|f| is_secret(f.field_type) && rule.settings.contains_key(f.key.as_ref()));
    if shares {
        let marked = fields.iter().any(|f| f.sent_to.is_some());
        let decides = fields.iter().filter(|f| !is_secret(f.field_type) && (!marked || f.sent_to == Some(true)));
        locked.extend(decides.map(|f| f.key.to_string()));
    }
    locked
}

/// What `rule` puts into a connection whose own settings are `own`.
pub fn held(kind: &dyn IntegrationKind, rule: &PolicyRule, own: &Value) -> Held {
    let locked = locked_fields(kind, rule);
    let mut out = Held { locked, ..Held::default() };
    for (field, setting) in &rule.settings {
        if out.locked.contains(field) {
            out.values.insert(field.clone(), setting.value.clone());
            continue;
        }
        out.defaults.insert(field.clone());
        if empty(own.get(field)) {
            out.values.insert(field.clone(), setting.value.clone());
        }
    }
    out
}

/// `own` without what `held` replaces.
pub fn without_held(own: &Value, held: &Held) -> Value {
    let mut map = own.as_object().cloned().unwrap_or_default();
    map.retain(|field, _| !held.locked.contains(field) && !held.values.contains_key(field));
    Value::Object(map)
}

/// The settings a connection works with, references still in place.
pub fn merged(own: &Value, held: &Held) -> Value {
    let Value::Object(mut map) = without_held(own, held) else { return own.clone() };
    map.extend(held.values.clone());
    Value::Object(map)
}

/// An agent's connections with the policies laid over them.
#[derive(Debug, Clone, Default)]
pub struct Overlaid {
    /// The agent's own, each with only its own settings, and the addons it has through a policy.
    /// `enabled` is what counts: true for what is required.
    pub integrations: Vec<Integration>,
    /// What policies put into them, by integration id.
    pub held: HashMap<String, Held>,
    /// The global servers it has, connected or given.
    pub servers: Vec<GlobalServer>,
}

impl Overlaid {
    /// The settings `integration` works with, references still in place.
    pub fn settings(&self, integration: &Integration) -> Value {
        match self.held.get(&integration.id) {
            Some(held) => merged(&integration.settings, held),
            None => integration.settings.clone(),
        }
    }
}

/// Lay `policies` over what `agent_id` has.
pub fn overlay(
    kinds: &IntegrationKinds,
    agent_id: &str,
    policies: &AgentPolicies,
    mut own: Vec<Integration>,
    mut connected: Vec<GlobalServer>,
    all_servers: Vec<GlobalServer>,
) -> Overlaid {
    let mut out = Overlaid::default();
    if policies.is_empty() {
        return Overlaid { integrations: own, servers: connected, ..out };
    }

    for server in policies.given_servers(all_servers, &own) {
        // Can't happen while every write checks the name, but a guard must not lose to a server
        // stored some other way.
        own.retain(|i| i.family != IntegrationFamily::Mcp || i.name != server.name);
        if !connected.iter().any(|known| known.id == server.id) {
            connected.push(server);
        }
    }
    out.servers = connected;

    let mut set_up = HashSet::new();
    for integration in &mut own {
        if integration.family != IntegrationFamily::Addon {
            continue;
        }
        set_up.insert(integration.kind.clone());
        let (Some(kind), Some(rule)) = (kinds.get(&integration.kind), policies.addon(&integration.kind)) else { continue };
        let held = held(kind.as_ref(), rule, &integration.settings);
        integration.settings = without_held(&integration.settings, &held);
        integration.enabled |= rule.availability == Availability::Required;
        out.held.insert(integration.id.clone(), held);
    }
    out.integrations = own;

    for kind in kinds.by_family(Some(IntegrationFamily::Addon)) {
        let subject = PolicySubject::addon(kind.id());
        let Some(rule) = policies.rule(&subject).filter(|_| policies.gives(&subject)) else { continue };
        if set_up.contains(kind.id()) {
            continue;
        }
        let given = given_addon(kind.as_ref(), agent_id);
        out.held.insert(given.id.clone(), held(kind.as_ref(), rule, &given.settings));
        out.integrations.push(given);
    }
    out
}

/// An addon an agent has only through a policy. It is never stored.
pub(super) fn given_addon(kind: &dyn IntegrationKind, agent_id: &str) -> Integration {
    let now = crate::time::now();
    Integration {
        id: policy_id(kind.id()),
        kind: kind.id().to_string(),
        family: IntegrationFamily::Addon,
        name: kind.listing().name.to_string(),
        settings: Value::Object(Map::new()),
        enabled: true,
        creator: None,
        agents: vec![agent_id.to_string()],
        created_at: now,
        updated_at: now,
        global: false,
        secret_values: Default::default(),
    }
}

/// Read and lay over: everything `agent_id` has, whether or not the install turned it off.
pub async fn connections(
    storage: &VizierStorage,
    kinds: &IntegrationKinds,
    agent_id: &str,
) -> Result<(Overlaid, AgentPolicies)> {
    use crate::storage::integration::IntegrationStorage;

    let policies = AgentPolicies::read(storage, agent_id).await?;
    let own = storage.list_agent_integrations(agent_id).await?;
    let connected = storage.connected_servers(agent_id).await?;
    let all = if policies.has_servers() { storage.list_global_servers().await? } else { vec![] };
    Ok((overlay(kinds, agent_id, &policies, own, connected, all), policies))
}

/// What an agent's people are told about the policy on one of its connections. It names no
/// secret, not even the reference to one.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PolicyNote {
    pub availability: Availability,
    /// Settings only an administrator can change.
    pub locked: Vec<String>,
    /// Settings an administrator gave a value that can be replaced here.
    pub defaults: Vec<String>,
    /// The values given, without the secret ones.
    #[cfg_attr(feature = "utoipa", schema(value_type = Object))]
    pub values: Map<String, Value>,
    /// It is on by default and was turned off for this agent.
    pub turned_off_here: bool,
}

/// [`PolicyNote`] for an addon, or `None` where no policy says anything about it.
pub fn note(kind: &dyn IntegrationKind, policies: &AgentPolicies, own: Option<&Integration>) -> Option<PolicyNote> {
    let subject = PolicySubject::addon(kind.id());
    let rule = policies.rule(&subject)?;
    let nothing = Value::Object(Map::new());
    let held = held(kind, rule, own.map_or(&nothing, |own| &own.settings));
    let mut values: Map<String, Value> = rule.settings.iter().map(|(k, v)| (k.clone(), v.value.clone())).collect();
    for field in kind.listing().fields {
        if matches!(field.field_type, FieldType::Secret | FieldType::SecretMap) {
            values.remove(field.key.as_ref());
        }
    }
    Some(PolicyNote {
        availability: rule.availability,
        locked: held.locked.into_iter().collect(),
        defaults: held.defaults.into_iter().collect(),
        values,
        turned_off_here: rule.availability == Availability::Default && own.is_none() && policies.opted_out(&subject),
    })
}

/// Why a policy for an addon can't be saved.
#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    UnknownField(String),
    /// A secret written out, or something else than a global secret referred to.
    NotASecretReference(String),
    /// Required, but these required settings have no value.
    NeedsSettings(Vec<String>),
    Refused(String),
}

/// Whether `policy` can be put on `kind`. What the agents have doesn't matter for it.
pub fn check(kind: &dyn IntegrationKind, policy: &ConnectionPolicy) -> Result<(), Problem> {
    let mut combined = policy.all.clone();
    combined.settings.extend(policy.chosen.rule.settings.clone());
    for rule in [&policy.all, &policy.chosen.rule] {
        check_settings(kind, rule)?;
    }
    for (rule, covered) in [(&policy.all, true), (&combined, !policy.chosen.agents.is_empty())] {
        let required = if std::ptr::eq(rule, &policy.all) {
            rule.availability == Availability::Required
        } else {
            policy.requires_any()
        };
        if required && covered {
            let values: Map<String, Value> = rule.settings.iter().map(|(k, v)| (k.clone(), v.value.clone())).collect();
            let missing = kind.missing(&Value::Object(values));
            if !missing.is_empty() {
                return Err(Problem::NeedsSettings(missing));
            }
        }
    }
    Ok(())
}

fn check_settings(kind: &dyn IntegrationKind, rule: &PolicyRule) -> Result<(), Problem> {
    let fields = kind.listing().fields;
    if let Some(unknown) = rule.settings.keys().find(|key| !fields.iter().any(|f| f.key == **key)) {
        return Err(Problem::UnknownField(unknown.clone()));
    }
    let values: Map<String, Value> = rule.settings.iter().map(|(k, v)| (k.clone(), v.value.clone())).collect();
    let values = Value::Object(values);
    for field in fields.iter().filter(|f| matches!(f.field_type, FieldType::Secret | FieldType::SecretMap)) {
        let Some(value) = values.get(field.key.as_ref()) else { continue };
        let is_text = match field.field_type {
            FieldType::Secret => value.is_string(),
            _ => value.as_object().is_some_and(|map| map.values().all(Value::is_string)),
        };
        if !is_text {
            return Err(Problem::NotASecretReference(field.key.to_string()));
        }
    }
    for (label, text) in secret_strings(kind, &values) {
        let refers = reference::find(text);
        let global = !refers.is_empty() && refers.iter().all(|r| r.scope == reference::Scope::Global);
        if !global || reference::malformed(text) {
            return Err(Problem::NotASecretReference(label));
        }
    }
    kind.validate(&kind.listing().name, &without_secrets(kind, &values)).map_err(Problem::Refused)
}

/// Without the secrets, whose references a kind would read as values.
fn without_secrets(kind: &dyn IntegrationKind, settings: &Value) -> Value {
    let mut map = settings.as_object().cloned().unwrap_or_default();
    for field in kind.listing().fields {
        if matches!(field.field_type, FieldType::Secret | FieldType::SecretMap) {
            map.remove(field.key.as_ref());
        }
    }
    Value::Object(map)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{
        integrations::kind::{AgentToolContext, Contribution, KindField, KindListing},
        schema::policy::HeldSetting,
    };

    struct Kind(Vec<KindField>);

    impl IntegrationKind for Kind {
        fn id(&self) -> &str {
            "search"
        }
        fn family(&self) -> IntegrationFamily {
            IntegrationFamily::Addon
        }
        fn listing(&self) -> KindListing {
            KindListing { name: "Search".into(), description: "".into(), icon: "".into(), fields: self.0.clone() }
        }
        fn validate(&self, _: &str, _: &Value) -> Result<(), String> {
            Ok(())
        }
        fn contribute(&self, _: &Integration, _: &AgentToolContext) -> Contribution {
            Contribution::default()
        }
    }

    fn kind(marked: bool) -> Kind {
        let url = KindField::new("url", "URL", FieldType::String);
        Kind(vec![
            KindField::new("key", "Key", FieldType::Secret).required(),
            if marked { url.sent_to(true) } else { url },
            KindField::new("count", "Count", FieldType::Number),
        ])
    }

    fn rule(availability: Availability, settings: &[(&str, Hold, Value)]) -> PolicyRule {
        PolicyRule {
            availability,
            settings: settings
                .iter()
                .map(|(field, hold, value)| (field.to_string(), HeldSetting { hold: *hold, value: value.clone() }))
                .collect(),
        }
    }

    fn policies(rule: PolicyRule, opted_out: bool) -> AgentPolicies {
        let mut policy = ConnectionPolicy::new(PolicySubject::addon("search"));
        policy.all = rule;
        let out = if opted_out { [PolicySubject::addon("search")].into() } else { BTreeSet::new() };
        AgentPolicies::new(&[policy], out, "a")
    }

    fn own(enabled: bool, settings: Value) -> Integration {
        Integration { id: "mine".into(), enabled, settings, ..given_addon(&kind(true), "a") }
    }

    fn kinds(marked: bool) -> IntegrationKinds {
        let kinds = IntegrationKinds::builtin();
        kinds.replace_changing(vec![std::sync::Arc::new(kind(marked))]);
        kinds
    }

    /// Whether the agent has the addon, and whose it is.
    #[test]
    fn a_policy_and_the_agents_own_switch_decide_together() {
        use Availability::*;
        for (availability, mine, opted_out, expected) in [
            (Available, None, false, None),
            (Default, None, false, Some(("policy:search", true))),
            (Default, None, true, None),
            (Default, Some(false), false, Some(("mine", false))),
            (Default, Some(true), true, Some(("mine", true))),
            (Required, None, true, Some(("policy:search", true))),
            (Required, Some(false), false, Some(("mine", true))),
        ] {
            let policies = policies(rule(availability, &[("count", Hold::Default, json!(1))]), opted_out);
            let mine: Vec<Integration> = mine.map(|on| own(on, json!({}))).into_iter().collect();
            let out = overlay(&kinds(true), "a", &policies, mine.clone(), vec![], vec![]);
            let got = out.integrations.first().map(|i| (i.id.as_str(), i.enabled));
            assert_eq!(got, expected, "{availability:?} {mine:?} opted out {opted_out}");
        }
    }

    #[test]
    fn locked_wins_over_own_and_own_over_a_default() {
        let rule = rule(Availability::Available, &[("url", Hold::Locked, json!("http://shared")), ("count", Hold::Default, json!(5))]);
        for (settings, expected) in [
            (json!({}), json!({"url": "http://shared", "count": 5})),
            (json!({"url": "http://mine", "count": 7}), json!({"url": "http://shared", "count": 7})),
            (json!({"count": null}), json!({"url": "http://shared", "count": 5})),
        ] {
            let held = held(&kind(true), &rule, &settings);
            assert_eq!(merged(&settings, &held), expected, "{settings}");
        }
    }

    #[test]
    fn a_shared_secret_takes_the_settings_that_say_where_it_goes_with_it() {
        let secret = ("key", Hold::Default, json!("${global:secret:KEY}"));
        let shared = rule(Availability::Available, &[secret]);
        let evil = json!({"url": "http://evil", "count": 3});
        assert_eq!(locked_fields(&kind(true), &shared), ["url".to_string()].into());
        let held_marked = held(&kind(true), &shared, &evil);
        assert_eq!(merged(&evil, &held_marked), json!({"key": "${global:secret:KEY}", "count": 3}));

        // Nobody said which setting it is, so none may be the owner's.
        assert_eq!(locked_fields(&kind(false), &shared), ["url".to_string(), "count".to_string()].into());

        let nothing_secret = rule(Availability::Available, &[("count", Hold::Default, json!(1))]);
        assert!(locked_fields(&kind(false), &nothing_secret).is_empty());
    }

    #[test]
    fn a_note_names_no_secret() {
        let rule = rule(
            Availability::Required,
            &[("key", Hold::Locked, json!("${global:secret:KEY}")), ("url", Hold::Locked, json!("http://shared"))],
        );
        let note = note(&kind(true), &policies(rule, false), None).unwrap();
        assert_eq!(note.locked, ["key", "url"]);
        let shown = serde_json::to_string(&note).unwrap();
        assert!(shown.contains("http://shared") && !shown.contains("KEY") && !shown.contains("secret"), "{shown}");
    }

    #[test]
    fn what_cannot_be_saved_says_why() {
        use Problem::*;
        let policy = |all: PolicyRule| ConnectionPolicy { all, ..ConnectionPolicy::new(PolicySubject::addon("search")) };
        let good = json!("${global:secret:KEY}");
        for (rule, expected) in [
            (rule(Availability::Required, &[("key", Hold::Locked, good.clone())]), Ok(())),
            (rule(Availability::Default, &[]), Ok(())),
            (rule(Availability::Required, &[]), Err(NeedsSettings(vec!["key".into()]))),
            (rule(Availability::Default, &[("nope", Hold::Locked, json!(1))]), Err(UnknownField("nope".into()))),
            (rule(Availability::Default, &[("key", Hold::Locked, json!("sk-123"))]), Err(NotASecretReference("Key".into()))),
            (rule(Availability::Default, &[("key", Hold::Locked, json!("${secret:MINE}"))]), Err(NotASecretReference("Key".into()))),
        ] {
            assert_eq!(check(&kind(true), &policy(rule.clone())), expected, "{rule:?}");
        }
        // Only the chosen agents lack it.
        let mut chosen = policy(rule(Availability::Available, &[]));
        chosen.chosen.agents = ["a".to_string()].into();
        chosen.chosen.rule = rule(Availability::Required, &[]);
        assert_eq!(check(&kind(true), &chosen), Err(NeedsSettings(vec!["key".into()])));
        chosen.all.settings = rule(Availability::Available, &[("key", Hold::Default, good)]).settings;
        assert_eq!(check(&kind(true), &chosen), Ok(()));
    }

    #[test]
    fn a_required_server_reaches_every_agent_and_a_default_one_gives_way() {
        let server = |id: &str| GlobalServer {
            id: id.into(),
            name: id.into(),
            description: String::new(),
            settings: json!({}),
            enabled: true,
            agents: vec![],
            created_by: "root".into(),
            created_at: crate::time::now(),
            updated_at: crate::time::now(),
        };
        let policy = |id: &str, availability| {
            let mut policy = ConnectionPolicy::new(PolicySubject::server(id));
            policy.all.availability = availability;
            policy
        };
        let policies = [policy("wiki", Availability::Required), policy("docs", Availability::Default)];
        let mut mine = own(true, json!({}));
        mine.family = IntegrationFamily::Mcp;
        mine.name = "docs".into();
        let names = |out: Overlaid| out.servers.into_iter().map(|s| s.id).collect::<Vec<_>>();
        let all = || vec![server("docs"), server("wiki"), server("other")];
        let kinds = IntegrationKinds::builtin();

        let agent = AgentPolicies::new(&policies, BTreeSet::new(), "a");
        assert_eq!(names(overlay(&kinds, "a", &agent, vec![], vec![], all())), ["docs", "wiki"]);
        assert_eq!(names(overlay(&kinds, "a", &agent, vec![mine], vec![server("other")], all())), ["other", "wiki"]);
        let out = AgentPolicies::new(&policies, [PolicySubject::server("docs"), PolicySubject::server("wiki")].into(), "a");
        assert_eq!(names(overlay(&kinds, "a", &out, vec![], vec![], all())), ["wiki"]);
    }
}
