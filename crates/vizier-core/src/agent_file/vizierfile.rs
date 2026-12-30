//! The Vizierfile: one agent's definition as YAML a person can read and change.

use std::collections::BTreeMap;

use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use serde_yaml::Value;

use crate::config::provider::ProviderId;
use crate::schema::{CollectionModel, IntegrationFamily, trigger::{OverlapPolicy, TriageConfig}};
use crate::service::agents::CreateAgentRequest;
use crate::storage::custom_tool::CustomToolDefinition;

use super::FORMAT;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Vizierfile {
    pub format: u32,
    pub vizier_version: String,
    /// The settings a new agent is created with, as the Custom page sends them.
    pub agent: CreateAgentRequest,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<SkillDefinition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub functions: Vec<FunctionDefinition>,
    pub requires: Requirements,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedules: Option<Vec<ScheduleDefinition>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub triggers: Option<Vec<TriggerDefinition>>,
}

/// One skill folder: its slug and its text files by path inside the folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillDefinition {
    pub name: String,
    pub files: BTreeMap<String, String>,
}

/// One function (custom tool) at its current version.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FunctionDefinition {
    #[serde(flatten)]
    pub definition: CustomToolDefinition,
    #[serde(default = "yes")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Requirements {
    pub model: ModelRequirement,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub integrations: Vec<IntegrationRequirement>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secrets: Vec<SecretRequirement>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collections: Vec<CollectionRequirement>,
}

/// One collection carried with the file, under a reference only the file means.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct CollectionRequirement {
    #[serde(rename = "ref")]
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub r#ref: ProviderId,
    pub name: String,
    pub models: Vec<CollectionModel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ModelRequirement {
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub provider: ProviderId,
    pub model: String,
}

/// An integration the agent uses. Its keys never travel: `needs` names the settings the
/// receiving install must fill in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct IntegrationRequirement {
    /// Unique in the file; requirements are referred to by it.
    pub name: String,
    /// The integration kind, e.g. `brave_search`.
    pub kind: String,
    pub family: IntegrationFamily,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    /// Whether the agent can be created without it.
    #[serde(default = "yes")]
    pub needed: bool,
    /// Whether it was switched on.
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Its settings with every secret taken out.
    #[cfg_attr(feature = "utoipa", schema(value_type = Object))]
    pub settings: serde_json::Value,
    /// The settings that were taken out, by path (`api_key`, `env.GITHUB_TOKEN`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<String>,
    /// Functions or triggers that use it. When all of them are left out, so is it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub used_by: Vec<String>,
}

/// A secret the agent uses, by name only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SecretRequirement {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    #[serde(default = "yes")]
    pub needed: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub used_by: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ScheduleDefinition {
    pub slug: String,
    pub title: String,
    pub instruction: String,
    pub schedule: ScheduleSpec,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ScheduleSpec {
    /// A cron expression, in the install's local time.
    Cron(String),
    /// Once, at this RFC 3339 time.
    At(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct TriggerDefinition {
    pub slug: String,
    /// `webhook` or `monitor`.
    pub kind: String,
    pub title: String,
    pub instruction: String,
    /// Its settings with every secret taken out. A webhook gets a new address and secret.
    #[cfg_attr(feature = "utoipa", schema(value_type = Object))]
    pub settings: serde_json::Value,
    pub active: bool,
    #[serde(default)]
    pub overlap: OverlapPolicy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hourly_limit: Option<u32>,
    #[serde(default)]
    pub cooldown_secs: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub triage: Option<TriageConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_hours: Option<u32>,
}

fn yes() -> bool {
    true
}

/// Why a Vizierfile could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// Not YAML, or not a Vizierfile at all.
    NotVizier(String),
    /// Written in a format this build doesn't know.
    NewerFormat(u32),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReadError::NotVizier(why) => write!(f, "not a Vizier agent file: {why}"),
            ReadError::NewerFormat(found) => write!(
                f,
                "made by a newer Vizier (format {found}); update Vizier to import it"
            ),
        }
    }
}

impl Vizierfile {
    pub fn to_yaml(&self) -> Result<String> {
        let mut value = serde_yaml::to_value(self)?;
        drop_nulls(&mut value);
        Ok(serde_yaml::to_string(&value)?)
    }

    /// Reads a Vizierfile, returning it with the dotted path of every key this build doesn't
    /// know. Unknown keys are kept out, never an error, so a file from a newer Vizier in the same
    /// format still imports.
    pub fn from_yaml(text: &str) -> std::result::Result<(Vizierfile, Vec<String>), ReadError> {
        let mut raw: Value =
            serde_yaml::from_str(text).map_err(|e| ReadError::NotVizier(e.to_string()))?;
        if !raw.is_mapping() {
            return Err(ReadError::NotVizier("expected a mapping".into()));
        }
        let format = raw
            .get("format")
            .and_then(Value::as_u64)
            .ok_or_else(|| ReadError::NotVizier("no format".into()))?;
        if format > FORMAT as u64 {
            return Err(ReadError::NewerFormat(format as u32));
        }
        drop_nulls(&mut raw);
        let file: Vizierfile =
            serde_yaml::from_value(raw.clone()).map_err(|e| ReadError::NotVizier(e.to_string()))?;
        file.check().map_err(|e| ReadError::NotVizier(e.to_string()))?;

        let mut known =
            serde_yaml::to_value(&file).map_err(|e| ReadError::NotVizier(e.to_string()))?;
        drop_nulls(&mut known);
        let mut unknown = Vec::new();
        unknown_keys(&raw, &known, "", &mut unknown);
        Ok((file, unknown))
    }

    fn check(&self) -> Result<()> {
        if self.agent.agent_id.trim().is_empty() {
            return Err(anyhow!("agent.agent_id is required"));
        }
        if self.agent.name.trim().is_empty() {
            return Err(anyhow!("agent.name is required"));
        }
        let mut seen = std::collections::HashSet::new();
        for name in self.requires.integrations.iter().map(|r| &r.name) {
            if !seen.insert(name) {
                return Err(anyhow!("two integrations are named '{name}'"));
            }
        }
        let mut seen = std::collections::HashSet::new();
        for name in self.requires.secrets.iter().map(|r| &r.name) {
            if !seen.insert(name) {
                return Err(anyhow!("two secrets are named '{name}'"));
            }
        }
        crate::agent_file::collections::validate_file(self)?;
        Ok(())
    }
}

/// Nulls say nothing a missing key doesn't, and only clutter a file meant to be read.
fn drop_nulls(value: &mut Value) {
    match value {
        Value::Mapping(map) => {
            map.retain(|_, v| !v.is_null());
            for (_, v) in map.iter_mut() {
                drop_nulls(v);
            }
        }
        Value::Sequence(items) => items.iter_mut().for_each(drop_nulls),
        Value::Tagged(tagged) => drop_nulls(&mut tagged.value),
        _ => {}
    }
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Sequence(items) => items.is_empty(),
        Value::Mapping(map) => map.is_empty(),
        _ => false,
    }
}

/// Keys in `raw` that reading dropped: present in the file, absent once it is written back.
fn unknown_keys(raw: &Value, known: &Value, at: &str, out: &mut Vec<String>) {
    match (raw, known) {
        (Value::Mapping(raw), Value::Mapping(known)) => {
            for (key, value) in raw {
                let name = match key {
                    Value::String(s) => s.clone(),
                    other => serde_yaml::to_string(other).unwrap_or_default().trim().to_string(),
                };
                let path = if at.is_empty() { name.clone() } else { format!("{at}.{name}") };
                match known.get(key) {
                    Some(inner) => unknown_keys(value, inner, &path, out),
                    // An empty list or map is what leaving the key out writes back.
                    None if is_empty(value) => {}
                    None => out.push(path),
                }
            }
        }
        (Value::Sequence(raw), Value::Sequence(known)) => {
            for (i, (value, inner)) in raw.iter().zip(known).enumerate() {
                unknown_keys(value, inner, &format!("{at}[{i}]"), out);
            }
        }
        (Value::Tagged(raw), Value::Tagged(known)) => {
            unknown_keys(&raw.value, &known.value, at, out);
        }
        _ => {}
    }
}

#[cfg(test)]
pub(crate) fn sample() -> Vizierfile {
    let agent: CreateAgentRequest = serde_json::from_value(serde_json::json!({
        "agent_id": "pele",
        "name": "Pele",
        "description": "Plans trips",
        "provider": "dummyplug",
        "model": "dummy",
        "system_prompt": "You are Pele.\nYou plan trips.\n",
    }))
    .expect("sample agent");
    Vizierfile {
        format: FORMAT,
        vizier_version: "0.18.3".into(),
        agent,
        skills: vec![SkillDefinition {
            name: "itinerary".into(),
            files: BTreeMap::from([("SKILL.md".into(), "---\nname: itinerary\n---\nPlan.\n".into())]),
        }],
        functions: vec![],
        requires: Requirements {
            model: ModelRequirement { provider: ProviderId::DUMMYPLUG, model: "dummy".into() },
            integrations: vec![IntegrationRequirement {
                name: "brave".into(),
                kind: "brave_search".into(),
                family: IntegrationFamily::Addon,
                purpose: None,
                needed: true,
                enabled: true,
                settings: serde_json::json!({ "safe_search": "moderate" }),
                needs: vec!["api_key".into()],
                used_by: vec![],
            }],
            secrets: vec![SecretRequirement {
                name: "OPENWEATHER_KEY".into(),
                purpose: None,
                needed: true,
                used_by: vec![],
            }],
            collections: vec![],
        },
        schedules: Some(vec![ScheduleDefinition {
            slug: "weekly-digest".into(),
            title: "Weekly digest".into(),
            instruction: "Summarise the week".into(),
            schedule: ScheduleSpec::Cron("0 9 * * 1".into()),
            active: true,
        }]),
        triggers: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_yaml() {
        let file = sample();
        let text = file.to_yaml().unwrap();
        assert!(text.starts_with("format: 1\n"), "{text}");
        assert!(!text.contains("null"), "nulls are dropped: {text}");
        assert!(text.contains("system_prompt: |"), "long text is a block: {text}");
        let (back, unknown) = Vizierfile::from_yaml(&text).unwrap();
        assert!(unknown.is_empty(), "{unknown:?}");
        assert_eq!(back.to_yaml().unwrap(), text);
    }

    #[test]
    fn unknown_keys_are_collected_not_refused() {
        let mut text = sample().to_yaml().unwrap();
        text.push_str("galaxy: far\n");
        text = text.replace("agent:\n", "agent:\n  mood: sunny\n");
        let (_, unknown) = Vizierfile::from_yaml(&text).unwrap();
        assert_eq!(unknown, vec!["agent.mood".to_string(), "galaxy".to_string()]);
    }

    #[test]
    fn a_newer_format_is_refused() {
        let text = sample().to_yaml().unwrap().replace("format: 1", "format: 99");
        assert_eq!(Vizierfile::from_yaml(&text).unwrap_err(), ReadError::NewerFormat(99));
    }

    #[test]
    fn duplicate_requirements_and_missing_names_are_refused() {
        let mut file = sample();
        file.requires.secrets.push(file.requires.secrets[0].clone());
        assert!(matches!(
            Vizierfile::from_yaml(&file.to_yaml().unwrap()),
            Err(ReadError::NotVizier(_))
        ));
        assert!(matches!(Vizierfile::from_yaml("format: 1\n"), Err(ReadError::NotVizier(_))));
        assert!(matches!(Vizierfile::from_yaml("- a list"), Err(ReadError::NotVizier(_))));
    }
}
