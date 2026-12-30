//! Changing some of an agent's settings and nothing else.
//!
//! [`super::agents::update`] takes a whole form and fills what it leaves out with defaults, which
//! is right for a form and wrong for "only change its model".

use std::str::FromStr;

use duration_string::DurationString;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    Services,
    agents::{load, save},
    catalogue,
    error::ServiceError,
};
use crate::{
    access::{AgentAction, may},
    auth::Principal,
    config::provider::ProviderId,
    dependencies::VizierDependencies,
    llm::Effort,
    schema::{
        AgentConfig, ModelOverride,
        agent::{
            Activities, ActivitiesPatch, AgentActivity, ImageGenToolSettings, ReadImageToolSettings,
            SttToolSettings, TtsToolSettings, given,
        },
    },
};

/// The settings to change. What is left out stays as it is.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct AgentPatch {
    /// The name people see.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// What the agent is for, in a sentence. `null` clears it.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "given")]
    pub description: Option<Option<String>>,
    /// Its standing instructions. `null` clears them.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "given")]
    pub system_prompt: Option<Option<String>>,
    /// A provider's id. Change `model` with it: the two must go together.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<ProviderId>,
    /// One of the provider's model ids.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// How hard the chat model thinks. `null` for the model's own default.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "given")]
    pub effort: Option<Option<Effort>>,
    /// The models and effort of its other work: learning, scheduled tasks and triggers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activities: Option<ActivitiesPatch>,
    /// How many steps it may take in one turn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking_depth: Option<usize>,
    /// How full its context may get before it is summarised, 0 to 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checkpoint_threshold: Option<f64>,
    /// The most tokens it may write in one answer. `null` for the model's own limit.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "given")]
    pub max_tokens: Option<Option<u64>>,
    /// The context window in tokens. `null` for the model's own.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "given")]
    pub context_window: Option<Option<u64>>,
    /// How long one turn may run, such as `10m`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt_timeout: Option<String>,
    /// How likely it is to answer unasked in a group chat, 0 to 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub silent_read_initiative_chance: Option<f32>,
    /// Whether it learns from each chat once the chat is quiet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reflection_enabled: Option<bool>,
    /// Whether it tidies its memory on a schedule. Needs `dream_schedule`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dream_enabled: Option<bool>,
    /// When it dreams, as a cron expression. `null` clears it.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "given")]
    pub dream_schedule: Option<Option<String>>,
    /// The old name of `activities.learning.provider`; ignored when that is given.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "given")]
    pub dream_provider: Option<Option<ProviderId>>,
    /// The old name of `activities.learning.model`; ignored when that is given.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "given")]
    pub dream_model: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<AgentToolsPatch>,
}

/// Built-in abilities. Settings that are sent replace that ability's settings as a whole.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct AgentToolsPatch {
    /// Read web pages.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fetch: Option<bool>,
    /// Make HTTP requests.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_client: Option<bool>,
    /// How long one tool call may run, such as `30s` or `30m`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<String>,
    /// Speak: turn text into voice messages.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tts: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tts_settings: Option<TtsToolSettings>,
    /// Listen: turn voice messages into text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stt: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stt_settings: Option<SttToolSettings>,
    /// Look at images with a vision model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read_image: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read_image_settings: Option<ReadImageToolSettings>,
    /// Generate images.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_gen: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_gen_settings: Option<ImageGenToolSettings>,
}

// ---- rules a value has to meet, shared by creating and changing ----

pub fn duration(field: &str, value: &str) -> Result<DurationString, String> {
    DurationString::from_string(value.to_string())
        .map_err(|_| format!("{field} must be a length of time such as 30s, 10m or 1h, not '{value}'"))
}

pub fn fraction(field: &str, value: f64) -> Result<(), String> {
    if (0.0..=1.0).contains(&value) {
        Ok(())
    } else {
        Err(format!("{field} must be from 0 to 1, not {value}"))
    }
}

pub fn positive(field: &str, value: u64) -> Result<(), String> {
    if value > 0 { Ok(()) } else { Err(format!("{field} must be more than 0")) }
}

/// The dream settings as a whole.
pub fn dreams(enabled: bool, schedule: Option<&str>) -> Result<(), String> {
    match schedule.map(str::trim).filter(|schedule| !schedule.is_empty()) {
        Some(schedule) => {
            croner::Cron::from_str(schedule)
                .map_err(|e| format!("dream_schedule '{schedule}' is not a cron expression: {e}"))?;
        }
        None if enabled => return Err("dream_schedule is needed when dream_enabled is on".into()),
        None => {}
    }
    Ok(())
}

/// Each kind of work names a whole model of its own, or none.
pub fn whole_models(activities: &Activities) -> Result<(), String> {
    for activity in AgentActivity::ALL {
        if activities.get(activity).is_some_and(|setting| setting.is_half_a_model()) {
            return Err(format!(
                "give both a provider and a model for {}, or neither",
                activity.label()
            ));
        }
    }
    Ok(())
}

/// Refuse a model nobody could choose, before anything is built with it.
pub async fn chat_model(deps: &VizierDependencies, provider: &ProviderId, model: &str) -> Result<(), ServiceError> {
    let choice = ModelOverride { provider: provider.to_string(), model: model.to_string() };
    catalogue::validate_chat_model_override(deps, &choice).await.map(|_| ()).map_err(|_| {
        ServiceError::invalid(format!(
            "'{model}' from '{provider}' can't be chosen: no connected provider offers it"
        ))
    })
}

impl AgentPatch {
    /// Every setting a patch can change, as the agent has it now.
    pub fn of(config: &AgentConfig) -> Self {
        let tools = &config.tools;
        Self {
            name: Some(config.name.clone()),
            description: Some(config.description.clone()),
            system_prompt: Some(config.system_prompt.clone()),
            provider: Some(config.provider.clone()),
            model: Some(config.model.clone()),
            effort: Some(config.effort),
            activities: Some(ActivitiesPatch::of(&config.activities)),
            thinking_depth: Some(config.thinking_depth),
            checkpoint_threshold: Some(config.checkpoint_threshold),
            max_tokens: Some(config.max_tokens),
            context_window: Some(config.context_window),
            prompt_timeout: Some(config.prompt_timeout.to_string()),
            silent_read_initiative_chance: Some(config.silent_read_initiative_chance),
            reflection_enabled: Some(config.reflects()),
            dream_enabled: Some(config.dream_enabled),
            dream_schedule: Some(config.dream_schedule.clone()),
            dream_provider: Some(config.activities.learning.provider.clone()),
            dream_model: Some(config.activities.learning.model.clone()),
            tools: Some(AgentToolsPatch {
                fetch: Some(tools.fetch.enabled),
                http_client: Some(tools.http_client.enabled),
                timeout: Some(tools.timeout.to_string()),
                tts: Some(tools.tts.enabled),
                tts_settings: Some(tools.tts.settings.clone()),
                stt: Some(tools.stt.enabled),
                stt_settings: Some(tools.stt.settings.clone()),
                read_image: Some(tools.read_image.enabled),
                read_image_settings: Some(tools.read_image.settings.clone()),
                image_gen: Some(tools.image_gen.enabled),
                image_gen_settings: Some(tools.image_gen.settings.clone()),
            }),
        }
    }

    /// Put the settings given into `config`, or say what is wrong with one.
    fn apply(self, config: &mut AgentConfig) -> Result<(), String> {
        fn put<T>(slot: &mut T, value: Option<T>) {
            if let Some(value) = value {
                *slot = value;
            }
        }

        if let Some(name) = self.name {
            let name = name.trim();
            if name.is_empty() {
                return Err("the name can't be empty".into());
            }
            config.name = name.to_string();
        }
        if let Some(depth) = self.thinking_depth {
            positive("thinking_depth", depth as u64)?;
        }
        if let Some(threshold) = self.checkpoint_threshold {
            fraction("checkpoint_threshold", threshold)?;
        }
        if let Some(chance) = self.silent_read_initiative_chance {
            fraction("silent_read_initiative_chance", f64::from(chance))?;
        }
        if let Some(Some(tokens)) = self.max_tokens {
            positive("max_tokens", tokens)?;
        }
        if let Some(Some(tokens)) = self.context_window {
            positive("context_window", tokens)?;
        }
        if let Some(timeout) = self.prompt_timeout {
            config.prompt_timeout = duration("prompt_timeout", &timeout)?;
        }
        put(&mut config.description, self.description);
        put(&mut config.system_prompt, self.system_prompt);
        put(&mut config.provider, self.provider);
        put(&mut config.model, self.model);
        put(&mut config.effort, self.effort);
        self.activities.unwrap_or_default().apply(
            self.dream_provider,
            self.dream_model,
            &mut config.activities,
        );
        put(&mut config.thinking_depth, self.thinking_depth);
        put(&mut config.checkpoint_threshold, self.checkpoint_threshold);
        put(&mut config.max_tokens, self.max_tokens);
        put(&mut config.context_window, self.context_window);
        put(&mut config.silent_read_initiative_chance, self.silent_read_initiative_chance);
        // Written only when it changes something, so an agent patched with what it already has
        // stays as it was.
        if let Some(on) = self.reflection_enabled.filter(|on| *on != config.reflects()) {
            config.reflection_enabled = Some(on);
        }
        // Resolved before dreaming changes, which a config without the setting still follows.
        if self.dream_enabled.is_some_and(|on| on != config.dream_enabled) {
            config.reflection_enabled.get_or_insert(config.dream_enabled);
        }
        put(&mut config.dream_enabled, self.dream_enabled);
        put(&mut config.dream_schedule, self.dream_schedule);
        if let Some(given) = self.tools {
            let tools = &mut config.tools;
            if let Some(timeout) = given.timeout {
                tools.timeout = duration("tools.timeout", &timeout)?;
            }
            put(&mut tools.fetch.enabled, given.fetch);
            put(&mut tools.http_client.enabled, given.http_client);
            put(&mut tools.tts.enabled, given.tts);
            put(&mut tools.tts.settings, given.tts_settings);
            put(&mut tools.stt.enabled, given.stt);
            put(&mut tools.stt.settings, given.stt_settings);
            put(&mut tools.read_image.enabled, given.read_image);
            put(&mut tools.read_image.settings, given.read_image_settings);
            put(&mut tools.image_gen.enabled, given.image_gen);
            put(&mut tools.image_gen.settings, given.image_gen_settings);
        }
        Ok(())
    }
}

/// The names of the settings that differ, as a patch spells them (`model`, `tools.fetch`).
fn changed(before: &AgentConfig, after: &AgentConfig) -> Vec<String> {
    let json = |config| serde_json::to_value(AgentPatch::of(config)).unwrap_or_default();
    fn differing(before: &Value, after: &Value, prefix: &str, out: &mut Vec<String>) {
        let (Some(before), Some(after)) = (before.as_object(), after.as_object()) else { return };
        for (key, value) in after {
            if before.get(key) == Some(value) {
                continue;
            }
            match key.as_str() {
                "tools" => differing(&before["tools"], value, "tools.", out),
                "activities" => differing(&before["activities"], value, "activities.", out),
                // The learning model again, under its old names.
                "dream_provider" | "dream_model" => {}
                _ => out.push(format!("{prefix}{key}")),
            }
        }
    }
    let mut out = vec![];
    differing(&json(before), &json(after), "", &mut out);
    out
}

/// What a patch did.
#[derive(Debug, Clone)]
pub struct AgentPatched {
    /// The agent as it is now.
    pub config: AgentConfig,
    /// The settings that changed. Empty when nothing differed, and then nothing was saved.
    pub changed: Vec<String>,
    pub warnings: Vec<String>,
}

/// Change the settings given, and only those. Nothing is saved, and the agent keeps running
/// undisturbed, when they are what it already has.
pub async fn patch(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    patch: AgentPatch,
) -> Result<AgentPatched, ServiceError> {
    let existing = load(s, agent_id).await?;
    may(who, &existing, AgentAction::EditConfig)?;

    let mut config = existing.clone();
    patch.apply(&mut config).map_err(ServiceError::invalid)?;
    let changed = changed(&existing, &config);
    if changed.is_empty() {
        return Ok(AgentPatched { config: existing, changed, warnings: vec![] });
    }

    // Only what this patch touched: an agent whose provider has since been disconnected can
    // still be renamed.
    let touched = |names: &[&str]| changed.iter().any(|name| names.contains(&name.as_str()));
    super::model_limits::check_agent_changes(s.deps(), Some(&existing), who, &config).await?;
    if touched(&["provider", "model"]) {
        chat_model(s.deps(), &config.provider, &config.model).await?;
    }
    if touched(&["dream_enabled", "dream_schedule"]) {
        dreams(config.dream_enabled, config.dream_schedule.as_deref())
            .map_err(ServiceError::invalid)?;
    }
    whole_models(&config.activities).map_err(ServiceError::invalid)?;
    for activity in AgentActivity::ALL {
        let model = |config: &AgentConfig| {
            config
                .activities
                .get(activity)
                .and_then(|setting| setting.model())
                .map(|(provider, model)| (provider.clone(), model.to_string()))
        };
        if let Some((provider, name)) = model(&config).filter(|_| model(&config) != model(&existing)) {
            chat_model(s.deps(), &provider, &name).await?;
        }
    }

    let saved = save(s, agent_id, &existing, config.clone()).await?;
    let warnings = saved.warnings.into_iter().map(|warning| warning.message).collect();
    Ok(AgentPatched { config, changed, warnings })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// An agent with a value the form never shows in every corner.
    fn stored() -> AgentConfig {
        let mut config = crate::tests_support::agent_config("a");
        config.owner_id = Some("alice".into());
        config.reflection_enabled = Some(false);
        config.shared_to = vec![crate::schema::Share::new("dave", crate::schema::Preset::Chat)];
        config.limits.content_cap = 12_345;
        config.completion_retry.max_attempts = 9;
        config.chunking.target_size = 77;
        config.avatar_url = Some("/face.png".into());
        config.core = Some("core".into());
        config.description = Some("old".into());
        config.max_tokens = Some(100);
        config
    }

    fn patched(change: Value) -> Result<(Value, Value, Vec<String>), String> {
        let before = stored();
        let mut after = before.clone();
        serde_json::from_value::<AgentPatch>(change).map_err(|e| e.to_string())?.apply(&mut after)?;
        let names = changed(&before, &after);
        Ok((serde_json::to_value(&before).unwrap(), serde_json::to_value(&after).unwrap(), names))
    }

    #[test]
    fn learning_stays_on_when_dreaming_is_patched_off() {
        // Saved before there was such a setting: it follows dreaming.
        let mut config = stored();
        config.reflection_enabled = None;
        config.dream_enabled = true;
        config.dream_schedule = Some("0 3 * * *".into());
        let patch: AgentPatch = serde_json::from_value(json!({ "dream_enabled": false })).unwrap();

        patch.apply(&mut config).unwrap();

        assert_eq!((config.dream_enabled, config.reflects()), (false, true));
    }

    #[test]
    fn a_field_changes_itself_and_nothing_else() {
        for (change, name) in [
            (json!({ "name": "New" }), "name"),
            (json!({ "description": "new" }), "description"),
            (json!({ "description": null }), "description"),
            (json!({ "system_prompt": "Be brief." }), "system_prompt"),
            (json!({ "provider": "openai" }), "provider"),
            (json!({ "model": "other" }), "model"),
            (json!({ "thinking_depth": 7 }), "thinking_depth"),
            (json!({ "checkpoint_threshold": 0.5 }), "checkpoint_threshold"),
            (json!({ "max_tokens": null }), "max_tokens"),
            (json!({ "context_window": 9000 }), "context_window"),
            (json!({ "prompt_timeout": "7m" }), "prompt_timeout"),
            (json!({ "silent_read_initiative_chance": 0.5 }), "silent_read_initiative_chance"),
            (json!({ "reflection_enabled": true }), "reflection_enabled"),
            (json!({ "dream_enabled": true }), "dream_enabled"),
            (json!({ "dream_schedule": "0 3 * * *" }), "dream_schedule"),
            (json!({ "effort": "low" }), "effort"),
            (json!({ "activities": { "learning": { "effort": "low" } } }), "activities.learning"),
            (json!({ "activities": { "scheduled": { "provider": "openai", "model": "x" } } }), "activities.scheduled"),
            (json!({ "activities": { "triggers": { "effort": "off" } } }), "activities.triggers"),
            (json!({ "dream_provider": "openai", "dream_model": "other" }), "activities.learning"),
            (json!({ "tools": { "fetch": true } }), "tools.fetch"),
            (json!({ "tools": { "http_client": true } }), "tools.http_client"),
            (json!({ "tools": { "timeout": "9s" } }), "tools.timeout"),
            (json!({ "tools": { "tts": true } }), "tools.tts"),
            (json!({ "tools": { "tts_settings": { "voice": "x" } } }), "tools.tts_settings"),
            (json!({ "tools": { "stt": true } }), "tools.stt"),
            (json!({ "tools": { "stt_settings": { "language": "id" } } }), "tools.stt_settings"),
            (json!({ "tools": { "read_image": true } }), "tools.read_image"),
            (json!({ "tools": { "read_image_settings": { "model": "v" } } }), "tools.read_image_settings"),
            (json!({ "tools": { "image_gen": true } }), "tools.image_gen"),
            (json!({ "tools": { "image_gen_settings": { "size": "1x1" } } }), "tools.image_gen_settings"),
        ] {
            let (before, after, names) = patched(change.clone()).unwrap();
            assert_eq!(names, [name], "{change}");
            let differing = |a: &Value, b: &Value| -> Vec<String> {
                let (a, b) = (a.as_object().unwrap(), b.as_object().unwrap());
                let keys: std::collections::BTreeSet<_> = a.keys().chain(b.keys()).collect();
                keys.into_iter().filter(|key| a.get(*key) != b.get(*key)).cloned().collect()
            };
            let (top, tool) = name.split_once('.').map_or((name, None), |(top, rest)| (top, Some(rest)));
            assert_eq!(differing(&before, &after), [top], "{change}");
            if let Some(tool) = tool.filter(|_| top == "tools") {
                let tool = tool.trim_end_matches("_settings");
                assert_eq!(differing(&before["tools"], &after["tools"]), [tool], "{change}");
            }
        }
    }

    #[test]
    fn what_is_already_so_is_no_change() {
        let same = json!({ "description": "old", "max_tokens": 100, "tools": { "fetch": false } });
        assert!(patched(same).unwrap().2.is_empty());
        assert!(patched(json!({})).unwrap().2.is_empty());
        let mut everything = stored();
        let all = AgentPatch::of(&everything);
        all.apply(&mut everything).unwrap();
        assert_eq!(serde_json::to_value(&everything).unwrap(), serde_json::to_value(stored()).unwrap());
    }

    #[test]
    fn a_bad_value_is_refused_by_name() {
        for (change, named) in [
            (json!({ "name": " " }), "name"),
            (json!({ "thinking_depth": 0 }), "thinking_depth"),
            (json!({ "max_tokens": 0 }), "max_tokens"),
            (json!({ "context_window": 0 }), "context_window"),
            (json!({ "checkpoint_threshold": 2 }), "checkpoint_threshold"),
            (json!({ "silent_read_initiative_chance": -1 }), "silent_read_initiative_chance"),
            (json!({ "prompt_timeout": "soon" }), "prompt_timeout"),
            (json!({ "tools": { "timeout": "soon" } }), "tools.timeout"),
            // Not settings of a patch: silently ignoring them would read as done.
            (json!({ "owner_id": "bob" }), "owner_id"),
            (json!({ "tools": { "shell": {} } }), "shell"),
        ] {
            let error = patched(change.clone()).expect_err("refused");
            assert!(error.contains(named), "{change}: {error}");
        }
    }

    #[test]
    fn dreams_need_a_readable_schedule() {
        assert!(dreams(false, None).is_ok());
        assert!(dreams(true, Some("0 3 * * *")).is_ok());
        assert!(dreams(true, None).unwrap_err().contains("dream_schedule"));
        assert!(dreams(false, Some("at night")).unwrap_err().contains("at night"));
    }

    #[test]
    fn an_activity_needs_a_whole_model_or_none() {
        let mut config = stored();
        let half: AgentPatch =
            serde_json::from_value(json!({ "activities": { "triggers": { "model": "x" } } })).unwrap();
        half.apply(&mut config).unwrap();
        assert!(whole_models(&config.activities).unwrap_err().contains("triggers"));
        assert!(whole_models(&stored().activities).is_ok());
    }

    #[test]
    fn an_agent_read_and_sent_back_with_one_change_keeps_that_change() {
        let mut config = stored();
        config.activities.learning.provider = Some("openai".parse().unwrap());
        config.activities.learning.model = Some("old".into());
        let mut sent = serde_json::to_value(AgentPatch::of(&config)).unwrap();
        assert_eq!(sent["dream_model"], "old");
        sent["activities"]["learning"]["model"] = json!("new");

        serde_json::from_value::<AgentPatch>(sent).unwrap().apply(&mut config).unwrap();

        assert_eq!(config.activities.learning.model.as_deref(), Some("new"));
    }
}
