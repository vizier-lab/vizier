//! What an administrator decided about a connection for agents: which have it, and which of its
//! settings are given to them. Whether a kind is off for the install is [`super::KindOff`].

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::AgentId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum PolicySubjectKind {
    /// An addon, by kind id.
    Addon,
    /// A global MCP server, by id.
    Server,
}

impl PolicySubjectKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Addon => "addon",
            Self::Server => "server",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "addon" => Some(Self::Addon),
            "server" => Some(Self::Server),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PolicySubject {
    pub kind: PolicySubjectKind,
    pub id: String,
}

impl PolicySubject {
    pub fn addon(id: impl Into<String>) -> Self {
        Self { kind: PolicySubjectKind::Addon, id: id.into() }
    }

    pub fn server(id: impl Into<String>) -> Self {
        Self { kind: PolicySubjectKind::Server, id: id.into() }
    }
}

/// Whether agents have it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    /// Whoever manages an agent adds it.
    #[default]
    Available,
    /// Agents have it unless whoever manages them turns it off.
    Default,
    /// Agents have it, and only an administrator can change that.
    Required,
}

impl Availability {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Default => "default",
            Self::Required => "required",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "available" => Some(Self::Available),
            "default" => Some(Self::Default),
            "required" => Some(Self::Required),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Hold {
    /// Used where an agent has no value of its own.
    Default,
    /// Used instead of whatever an agent has.
    Locked,
}

impl Hold {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Locked => "locked",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "default" => Some(Self::Default),
            "locked" => Some(Self::Locked),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct HeldSetting {
    pub hold: Hold,
    /// For a secret, a reference to a global one: `${global:secret:NAME}`.
    pub value: Value,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PolicyRule {
    #[serde(default)]
    pub availability: Availability,
    /// By field key. A field that isn't here is each agent's own.
    #[serde(default)]
    pub settings: BTreeMap<String, HeldSetting>,
}

impl PolicyRule {
    /// Whether it decides nothing, so there is nothing to keep.
    pub fn is_empty(&self) -> bool {
        self.availability == Availability::Available && self.settings.is_empty()
    }
}

/// The rule for agents picked by hand. It wins over the one for all agents, field by field.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ChosenRule {
    pub agents: BTreeSet<AgentId>,
    #[serde(flatten)]
    pub rule: PolicyRule,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConnectionPolicy {
    pub subject: PolicySubject,
    pub all: PolicyRule,
    pub chosen: ChosenRule,
}

impl ConnectionPolicy {
    pub fn new(subject: PolicySubject) -> Self {
        Self { subject, all: PolicyRule::default(), chosen: ChosenRule::default() }
    }

    /// Whether any agent has it because of this.
    pub fn gives_it(&self) -> bool {
        self.all.availability.max(self.chosen.rule.availability) != Availability::Available
    }

    /// The two rules as one, for `agent_id`. Nothing weakens what is required of all agents.
    pub fn for_agent(&self, agent_id: &str) -> PolicyRule {
        let mut rule = self.all.clone();
        if self.chosen.agents.contains(agent_id) {
            if rule.availability != Availability::Required {
                rule.availability = self.chosen.rule.availability;
            }
            rule.settings.extend(self.chosen.rule.settings.clone());
        }
        rule
    }

    /// Whether any agent, there now or later, must have it.
    pub fn requires_any(&self) -> bool {
        self.all.availability == Availability::Required
            || (self.chosen.rule.availability == Availability::Required && !self.chosen.agents.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn held(hold: Hold, value: Value) -> HeldSetting {
        HeldSetting { hold, value }
    }

    #[test]
    fn the_rule_for_chosen_agents_wins_field_by_field_but_never_weakens_a_requirement() {
        let mut policy = ConnectionPolicy::new(PolicySubject::addon("x"));
        policy.all.settings = [
            ("a".to_string(), held(Hold::Locked, json!(1))),
            ("b".to_string(), held(Hold::Default, json!(2))),
        ]
        .into();
        policy.chosen.agents = ["one".to_string()].into();
        policy.chosen.rule.settings = [("a".to_string(), held(Hold::Default, json!(9)))].into();

        for (all, chosen, one, other) in [
            (Availability::Available, Availability::Required, Availability::Required, Availability::Available),
            (Availability::Default, Availability::Available, Availability::Available, Availability::Default),
            (Availability::Required, Availability::Available, Availability::Required, Availability::Required),
        ] {
            policy.all.availability = all;
            policy.chosen.rule.availability = chosen;
            assert_eq!(policy.for_agent("one").availability, one, "{all:?} {chosen:?}");
            assert_eq!(policy.for_agent("other").availability, other, "{all:?} {chosen:?}");
        }
        assert_eq!(policy.for_agent("one").settings["a"], held(Hold::Default, json!(9)));
        assert_eq!(policy.for_agent("one").settings["b"], held(Hold::Default, json!(2)));
        assert_eq!(policy.for_agent("other").settings["a"], held(Hold::Locked, json!(1)));
    }

    #[test]
    fn words_round_trip() {
        for v in [Availability::Available, Availability::Default, Availability::Required] {
            assert_eq!(Availability::parse(v.as_str()), Some(v));
        }
        for v in [Hold::Default, Hold::Locked] {
            assert_eq!(Hold::parse(v.as_str()), Some(v));
        }
        for v in [PolicySubjectKind::Addon, PolicySubjectKind::Server] {
            assert_eq!(PolicySubjectKind::parse(v.as_str()), Some(v));
        }
    }
}
