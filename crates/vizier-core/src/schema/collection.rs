//! Model collections: stored sets of real models that act as a provider.

use serde::{Deserialize, Serialize};

use crate::config::provider::ProviderId;
use crate::time::Timestamp;

pub const MAX_NAME_CHARS: usize = 64;
pub const MAX_TOPIC_CHARS: usize = 200;
pub const MAX_RULES: usize = 20;

/// A named set of collection models, stored in `model_collection`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct Collection {
    pub id: ProviderId,
    pub name: String,
    #[serde(default)]
    pub models: Vec<CollectionModel>,
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub created_at: Timestamp,
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub updated_at: Timestamp,
}

/// Whether a collection model answers in words or draws pictures.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum CollectionKind {
    #[default]
    Chat,
    Image,
}

/// One named entry in a collection: a usual model, ordered fallbacks and ordered rules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct CollectionModel {
    /// Given by the server once and kept when a client sends it back.
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub kind: CollectionKind,
    pub steps: Vec<RealModel>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reader: Option<RealModel>,
}

/// One piece of an agent's work that cannot run because of a role limit or a missing collection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct StoppedWork {
    /// `chat`, `learning`, `scheduled`, `triggers`, `read_image`, `triage` or `image_gen`.
    pub work: String,
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub provider: ProviderId,
    pub model: String,
    /// The collection model's name, or the model id for a real model.
    pub name: String,
    /// `not_allowed` or `missing`.
    pub reason: String,
}

/// A model of a connected provider, as a choice names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct RealModel {
    #[cfg_attr(feature = "utoipa", schema(value_type = String))]
    pub provider: ProviderId,
    pub model: String,
}

impl RealModel {
    pub fn new(provider: ProviderId, model: impl Into<String>) -> Self {
        Self {
            provider,
            model: model.into(),
        }
    }
}

/// When a rule applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum RuleWhen {
    Topic,
    Images,
    LongChat,
    References,
}

/// One rule: a condition, its topic when it has one, and the real model to use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct Rule {
    pub when: RuleWhen,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic: Option<String>,
    #[serde(rename = "use")]
    pub r#use: RealModel,
}

/// A validation failure naming the field, and the model's name where the field belongs to one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid {
    pub field: String,
    pub message: String,
}

impl Invalid {
    fn field(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
        }
    }

    /// The same failure with the collection model's name in front.
    fn on_model(&self, model: &str) -> Self {
        Self {
            field: self.field.clone(),
            message: format!("{}: {}", model, self.message),
        }
    }
}

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.message, self.field)
    }
}

impl std::error::Error for Invalid {}

pub fn new_collection_id() -> ProviderId {
    let hex = uuid::Uuid::new_v4().simple().to_string();
    let id = format!("collection.{}", &hex[..8]);
    ProviderId::new(id).unwrap_or_else(|_| ProviderId::new_static("collection.00000000"))
}

pub fn new_model_id() -> String {
    let hex = uuid::Uuid::new_v4().simple().to_string();
    format!("m-{}", &hex[..8])
}

fn check_name(name: &str, field: &str) -> Result<(), Invalid> {
    let trimmed = name.trim();
    let chars = trimmed.chars().count();
    if chars == 0 || chars > MAX_NAME_CHARS {
        return Err(Invalid::field(
            field,
            format!("must be 1 to {MAX_NAME_CHARS} characters"),
        ));
    }
    Ok(())
}

fn check_real_model(real: &RealModel, field: &str) -> Result<(), Invalid> {
    if real.provider.is_collection() {
        return Err(Invalid::field(
            field,
            "a collection cannot hold another collection",
        ));
    }
    if real.model.trim().is_empty() {
        return Err(Invalid::field(field, "a model id is required"));
    }
    Ok(())
}

/// Check one collection model on its own: name, kind, steps, rules and reader.
pub fn validate_model(model: &CollectionModel) -> Result<(), Invalid> {
    check_name(&model.name, "name").map_err(|e| e.on_model(&model.name))?;
    if model.steps.is_empty() {
        return Err(Invalid::field("steps", "at least a usual model is required").on_model(&model.name));
    }
    for (i, step) in model.steps.iter().enumerate() {
        check_real_model(step, &format!("steps[{i}]")).map_err(|e| e.on_model(&model.name))?;
        if model.steps[..i].contains(step) {
            return Err(Invalid::field(
                format!("steps[{i}]"),
                "the same real model appears twice",
            )
            .on_model(&model.name));
        }
    }
    if model.rules.len() > MAX_RULES {
        return Err(Invalid::field("rules", format!("at most {MAX_RULES} rules")).on_model(&model.name));
    }
    let mut needs_reader = false;
    for (i, rule) in model.rules.iter().enumerate() {
        let field = format!("rules[{i}]");
        match rule.when {
            RuleWhen::Topic => {
                let topic = rule.topic.as_deref().map(str::trim).unwrap_or("");
                let chars = topic.chars().count();
                if chars == 0 || chars > MAX_TOPIC_CHARS {
                    return Err(Invalid::field(
                        format!("{field}.topic"),
                        format!("must be 1 to {MAX_TOPIC_CHARS} characters"),
                    )
                    .on_model(&model.name));
                }
                needs_reader = true;
            }
            RuleWhen::Images | RuleWhen::LongChat => {
                if model.kind != CollectionKind::Chat {
                    return Err(Invalid::field(
                        format!("{field}.when"),
                        "this condition is for chat models only",
                    )
                    .on_model(&model.name));
                }
            }
            RuleWhen::References => {
                if model.kind != CollectionKind::Image {
                    return Err(Invalid::field(
                        format!("{field}.when"),
                        "this condition is for image models only",
                    )
                    .on_model(&model.name));
                }
            }
        }
        check_real_model(&rule.r#use, &format!("{field}.use")).map_err(|e| e.on_model(&model.name))?;
    }
    if needs_reader && model.reader.is_none() {
        return Err(Invalid::field("reader", "a topic rule needs a reader").on_model(&model.name));
    }
    if let Some(reader) = &model.reader {
        check_real_model(reader, "reader").map_err(|e| e.on_model(&model.name))?;
    }
    Ok(())
}

/// Check a whole collection: its name, its models, their unique names and ids.
pub fn validate_collection(collection: &Collection) -> Result<(), Invalid> {
    check_name(&collection.name, "name")?;
    let mut names: Vec<String> = Vec::new();
    let mut ids: Vec<&str> = Vec::new();
    for (i, model) in collection.models.iter().enumerate() {
        validate_model(model)?;
        let name = model.name.trim().to_lowercase();
        if names.contains(&name) {
            return Err(Invalid::field(
                format!("models[{i}].name"),
                format!("another model in the collection is named \"{}\"", model.name.trim()),
            ));
        }
        names.push(name);
        if model.id.trim().is_empty() {
            return Err(Invalid::field(
                format!("models[{i}].id"),
                "a model id is required",
            )
            .on_model(&model.name));
        }
        if ids.contains(&model.id.as_str()) {
            return Err(Invalid::field(
                format!("models[{i}].id"),
                "two models share this id",
            )
            .on_model(&model.name));
        }
        ids.push(&model.id);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn real(provider: &str, model: &str) -> RealModel {
        RealModel::new(
            ProviderId::new(provider).unwrap_or(ProviderId::new_static("openai")),
            model,
        )
    }

    fn model(kind: CollectionKind, steps: Vec<RealModel>, rules: Vec<Rule>, reader: Option<RealModel>) -> CollectionModel {
        CollectionModel {
            id: new_model_id(),
            name: "Everyday".into(),
            kind,
            steps,
            rules,
            reader,
        }
    }

    fn collection(models: Vec<CollectionModel>) -> Collection {
        Collection {
            id: new_collection_id(),
            name: "Team models".into(),
            models,
            created_at: crate::time::now(),
            updated_at: crate::time::now(),
        }
    }

    #[test]
    fn ids_have_the_documented_shape() {
        let id = new_collection_id();
        assert!(id.is_collection());
        assert!(id.as_str().starts_with("collection."));
        assert_eq!(id.as_str().len(), "collection.".len() + 8);
        let mid = new_model_id();
        assert!(mid.starts_with("m-"));
        assert_eq!(mid.len(), 10);
    }

    #[test]
    fn a_valid_chat_and_image_collection_pass() {
        let chat = model(
            CollectionKind::Chat,
            vec![real("anthropic", "a"), real("openai", "b")],
            vec![
                Rule { when: RuleWhen::Topic, topic: Some("code".into()), r#use: real("anthropic", "c") },
                Rule { when: RuleWhen::Images, topic: None, r#use: real("google", "d") },
                Rule { when: RuleWhen::LongChat, topic: None, r#use: real("anthropic", "e") },
            ],
            Some(real("anthropic", "r")),
        );
        let image = CollectionModel {
            name: "Pictures".into(),
            ..model(
                CollectionKind::Image,
                vec![real("openai", "g")],
                vec![Rule { when: RuleWhen::References, topic: None, r#use: real("openai", "g") }],
                None,
            )
        };
        assert!(validate_collection(&collection(vec![chat, image])).is_ok());
    }

    #[test]
    fn names_are_limited_and_unique_regardless_of_case() {
        let mut c = collection(vec![model(CollectionKind::Chat, vec![real("openai", "a")], vec![], None)]);
        c.name = "   ".into();
        assert_eq!(validate_collection(&c).unwrap_err().field, "name");
        c.name = "x".repeat(65);
        assert_eq!(validate_collection(&c).unwrap_err().field, "name");
        c.name = "Team models".into();
        let mut second = c.models[0].clone();
        second.id = new_model_id();
        second.name = "everyday".into();
        c.models.push(second);
        let err = validate_collection(&c).unwrap_err();
        assert_eq!(err.field, "models[1].name");
    }

    #[test]
    fn a_model_needs_a_step_and_no_duplicate_steps() {
        let empty = collection(vec![model(CollectionKind::Chat, vec![], vec![], None)]);
        assert_eq!(validate_collection(&empty).unwrap_err().field, "steps");
        let dup = collection(vec![model(
            CollectionKind::Chat,
            vec![real("openai", "a"), real("openai", "a")],
            vec![],
            None,
        )]);
        let err = validate_collection(&dup).unwrap_err();
        assert_eq!(err.field, "steps[1]");
        assert!(err.message.contains("Everyday"));
    }

    #[test]
    fn a_collection_cannot_hold_a_collection() {
        let nested = collection(vec![model(
            CollectionKind::Chat,
            vec![RealModel::new(new_collection_id(), "m-1")],
            vec![],
            None,
        )]);
        assert_eq!(validate_collection(&nested).unwrap_err().field, "steps[0]");
    }

    #[test]
    fn rule_conditions_match_the_kind() {
        let chat = collection(vec![model(
            CollectionKind::Chat,
            vec![real("openai", "a")],
            vec![Rule { when: RuleWhen::References, topic: None, r#use: real("openai", "b") }],
            None,
        )]);
        assert_eq!(validate_collection(&chat).unwrap_err().field, "rules[0].when");
        let image = collection(vec![model(
            CollectionKind::Image,
            vec![real("openai", "a")],
            vec![Rule { when: RuleWhen::Images, topic: None, r#use: real("openai", "b") }],
            None,
        )]);
        assert_eq!(validate_collection(&image).unwrap_err().field, "rules[0].when");
    }

    #[test]
    fn a_topic_rule_needs_a_topic_and_a_reader_and_rules_stop_at_twenty() {
        let missing_topic = collection(vec![model(
            CollectionKind::Chat,
            vec![real("openai", "a")],
            vec![Rule { when: RuleWhen::Topic, topic: None, r#use: real("openai", "b") }],
            Some(real("openai", "r")),
        )]);
        assert_eq!(validate_collection(&missing_topic).unwrap_err().field, "rules[0].topic");
        let missing_reader = collection(vec![model(
            CollectionKind::Chat,
            vec![real("openai", "a")],
            vec![Rule { when: RuleWhen::Topic, topic: Some("code".into()), r#use: real("openai", "b") }],
            None,
        )]);
        assert_eq!(validate_collection(&missing_reader).unwrap_err().field, "reader");
        let too_many = collection(vec![model(
            CollectionKind::Chat,
            vec![real("openai", "a")],
            (0..21)
                .map(|_| Rule { when: RuleWhen::Images, topic: None, r#use: real("openai", "b") })
                .collect(),
            None,
        )]);
        assert_eq!(validate_collection(&too_many).unwrap_err().field, "rules");
    }

    #[test]
    fn a_models_kind_may_be_left_out_and_is_chat() {
        let m: CollectionModel = serde_json::from_value(serde_json::json!({
            "name": "Everyday",
            "steps": [{"provider": "openai", "model": "a"}],
        }))
        .unwrap();
        assert_eq!(m.kind, CollectionKind::Chat);
        assert!(m.rules.is_empty());
        assert!(m.reader.is_none());
    }
}
