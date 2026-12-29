//! How hard a model thinks: the levels a provider and model offer, what a requested level
//! becomes there, and the request fields that ask for it.
//!
//! Every provider difference is decided here, from the catalogue's facts about the model. The
//! result is a ready JSON fragment on `ResolvedModel`; dialects only merge it into their body.

use std::collections::HashSet;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::dialect::DialectKind;
use crate::catalogue::data::Capabilities;
use crate::config::provider::ProviderId;

/// How hard the model thinks before it answers. A level the model doesn't have is replaced by
/// the nearest lower one it has, or by its lowest. `off` and `on` are for models that only
/// switch thinking off or on.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Off,
    On,
    Minimal,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl Effort {
    pub fn as_str(self) -> &'static str {
        match self {
            Effort::Off => "off",
            Effort::On => "on",
            Effort::Minimal => "minimal",
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
            Effort::Xhigh => "xhigh",
            Effort::Max => "max",
        }
    }

    fn from_catalogue(value: &str) -> Option<Self> {
        Some(match value {
            "none" => Effort::Off,
            "minimal" => Effort::Minimal,
            "low" => Effort::Low,
            "medium" => Effort::Medium,
            "high" => Effort::High,
            "xhigh" => Effort::Xhigh,
            "max" => Effort::Max,
            _ => return None,
        })
    }

    fn is_level(self) -> bool {
        !matches!(self, Effort::Off | Effort::On)
    }

    /// Thinking tokens for a model that takes an allowance instead of named levels.
    fn budget(self) -> u64 {
        match self {
            Effort::Off | Effort::On | Effort::Minimal => 1024,
            Effort::Low => 4096,
            Effort::Medium => 10240,
            Effort::High => 24576,
            Effort::Xhigh | Effort::Max => 32768,
        }
    }
}

/// One way a model lets a request steer its thinking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ReasoningOption {
    /// Named levels.
    Effort { values: Vec<Effort> },
    /// Thinking can be switched off and on.
    Toggle,
    /// A thinking allowance in tokens.
    BudgetTokens { min: Option<u64>, max: Option<u64> },
}

impl ReasoningOption {
    /// The catalogue's `reasoning_options`. An option or level this build doesn't know is
    /// dropped, so a new one upstream never costs the model its other facts.
    pub fn parse_all(raw: &Value) -> Vec<Self> {
        raw.as_array()
            .into_iter()
            .flatten()
            .filter_map(|option| match option.get("type")?.as_str()? {
                "effort" => {
                    let values: Vec<Effort> = option
                        .get("values")?
                        .as_array()?
                        .iter()
                        .filter_map(|v| Effort::from_catalogue(v.as_str()?))
                        .collect();
                    (!values.is_empty()).then_some(ReasoningOption::Effort { values })
                }
                "toggle" => Some(ReasoningOption::Toggle),
                "budget_tokens" => Some(ReasoningOption::BudgetTokens {
                    min: option.get("min").and_then(Value::as_u64),
                    max: option.get("max").and_then(Value::as_u64),
                }),
                _ => None,
            })
            .collect()
    }

    /// Ollama's `/api/show` `thinking.values`: booleans for a switch, strings for levels.
    pub fn from_ollama(values: &[Value]) -> Vec<Self> {
        let levels: Vec<Effort> = values
            .iter()
            .filter_map(|v| Effort::from_catalogue(v.as_str()?))
            .collect();
        let has = |b: bool| values.iter().any(|v| v.as_bool() == Some(b));
        let mut out = vec![];
        if has(false) && (has(true) || !levels.is_empty()) {
            out.push(ReasoningOption::Toggle);
        }
        if !levels.is_empty() {
            out.push(ReasoningOption::Effort { values: levels });
        }
        out
    }
}

/// What a requested effort becomes on a model offering `offered`: the nearest lower level, else
/// the lowest. `None` leaves the model at its own default.
pub fn replace(requested: Effort, offered: &[Effort]) -> Option<Effort> {
    if offered.contains(&requested) {
        return Some(requested);
    }
    let levels = || offered.iter().copied().filter(|e| e.is_level());
    match requested {
        Effort::On => None,
        Effort::Off => levels().min(),
        _ => levels()
            .filter(|l| *l < requested)
            .max()
            .or_else(|| levels().min())
            .or_else(|| offered.contains(&Effort::On).then_some(Effort::On)),
    }
}

/// The model an effort is decided for.
#[derive(Debug, Clone, Copy)]
pub struct Target<'a> {
    pub provider: &'a ProviderId,
    pub model: &'a str,
    pub dialect: DialectKind,
    pub caps: &'a Capabilities,
}

/// The shape of the request fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Route {
    /// Anthropic `thinking: adaptive` with `output_config.effort`.
    Adaptive,
    /// Anthropic `thinking: enabled` with a token allowance.
    ThinkingBudget,
    Responses,
    Chat,
    OpenRouter,
    /// Chat Completions with a `thinking` switch beside `reasoning_effort` (DeepSeek, Z.ai, BytePlus Agent Plan).
    ChatThinking,
    GeminiLevel,
    GeminiBudget,
    Ollama,
}

impl Route {
    fn can_switch_off(self) -> bool {
        matches!(
            self,
            Route::Adaptive | Route::ThinkingBudget | Route::OpenRouter | Route::ChatThinking | Route::Ollama
        )
    }
}

impl Target<'_> {
    fn values(&self) -> impl Iterator<Item = Effort> + '_ {
        self.caps.reasoning_options.iter().flat_map(|o| match o {
            ReasoningOption::Effort { values } => values.as_slice(),
            _ => &[],
        }).copied()
    }

    fn toggle(&self) -> bool {
        self.caps.reasoning_options.contains(&ReasoningOption::Toggle)
    }

    fn budget(&self) -> Option<(Option<u64>, Option<u64>)> {
        self.caps.reasoning_options.iter().find_map(|o| match o {
            ReasoningOption::BudgetTokens { min, max } => Some((*min, *max)),
            _ => None,
        })
    }

    fn is_claude(&self) -> bool {
        self.model.to_ascii_lowercase().contains("claude")
    }

    fn is_openai_family(&self) -> bool {
        let model = self.model.to_ascii_lowercase();
        let o_series = model
            .strip_prefix('o')
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
        o_series || model.starts_with("gpt") || model.starts_with("codex")
    }

    fn route(&self) -> Option<Route> {
        Some(match self.dialect {
            DialectKind::Bedrock if !self.is_claude() => return None,
            DialectKind::Anthropic | DialectKind::Bedrock => {
                // The generation that reaches `max` is the one that takes adaptive thinking.
                if self.budget().is_some() && !self.values().any(|v| v == Effort::Max) {
                    Route::ThinkingBudget
                } else {
                    Route::Adaptive
                }
            }
            DialectKind::OpenAiResponses => Route::Responses,
            DialectKind::OpenAiChat => match self.provider.as_str() {
                "openrouter" => Route::OpenRouter,
                "deepseek" | "zai" | "zai-coding-plan" | "zhipuai" | "zhipuai-coding-plan"
                | "byteplus-agent-plan" => {
                    Route::ChatThinking
                }
                // OpenAI's reasoning models refuse an effort together with tools on this API,
                // and every turn sends tools.
                p if p.starts_with("azure") && self.is_openai_family() => return None,
                _ => Route::Chat,
            },
            DialectKind::Gemini if self.values().next().is_some() => Route::GeminiLevel,
            DialectKind::Gemini => Route::GeminiBudget,
            DialectKind::Ollama => Route::Ollama,
        })
    }

    /// The levels this model offers, in order; empty when nothing is known to work.
    pub fn offered(&self) -> Vec<Effort> {
        let Some(route) = self.route() else {
            return vec![];
        };
        let mut levels: Vec<Effort> = self.values().filter(|v| v.is_level()).collect();
        if levels.is_empty()
            && matches!(route, Route::ThinkingBudget | Route::GeminiBudget)
            && self.budget().is_some()
        {
            levels = vec![Effort::Low, Effort::Medium, Effort::High];
        }
        let switch = self.toggle() && route.can_switch_off();
        let off = switch
            || match route {
                // Gemini's levels can't say "none"; an allowance can when it may be zero.
                Route::GeminiLevel => false,
                Route::GeminiBudget => self.budget().is_some_and(|(min, _)| min == Some(0)),
                _ => !levels.is_empty() && self.values().any(|v| v == Effort::Off),
            };
        if levels.is_empty() {
            return if switch { vec![Effort::Off, Effort::On] } else { vec![] };
        }
        if off {
            levels.push(Effort::Off);
        }
        levels.sort();
        levels.dedup();
        levels
    }

    /// The request fields for a level this model offers. `output_cap` is the request's output
    /// limit, which a thinking allowance counts against.
    fn effort_part(&self, effort: Effort, output_cap: Option<u64>) -> Option<Part> {
        let allowance = || {
            let (min, max) = self.budget()?;
            let min = min.unwrap_or(0);
            let mut tokens = effort.budget().clamp(min, max.unwrap_or(u64::MAX).max(min));
            if let Some(cap) = output_cap {
                tokens = tokens.min(cap.saturating_sub(ANSWER_ROOM));
            }
            (tokens >= min.max(1)).then_some(tokens)
        };
        let level = effort.is_level().then(|| effort.as_str());
        let (fields, names): (Value, &'static [&'static str]) = match self.route()? {
            Route::Adaptive | Route::ThinkingBudget if effort == Effort::Off => {
                (json!({"thinking": {"type": "disabled"}}), THINKING_NAMES)
            }
            Route::Adaptive => {
                let mut fields = json!({"thinking": {"type": "adaptive"}});
                if let Some(level) = level {
                    fields["output_config"] = json!({"effort": level});
                }
                (fields, THINKING_NAMES)
            }
            Route::ThinkingBudget => {
                let mut fields =
                    json!({"thinking": {"type": "enabled", "budget_tokens": allowance()?}});
                if self.values().any(|v| v == effort) {
                    fields["output_config"] = json!({"effort": effort.as_str()});
                }
                (fields, THINKING_NAMES)
            }
            Route::Responses => {
                (json!({"reasoning": {"effort": level.unwrap_or("none")}}), &["effort"])
            }
            Route::Chat => (json!({"reasoning_effort": level.unwrap_or("none")}), &["effort"]),
            Route::OpenRouter => (
                match level {
                    Some(level) => json!({"reasoning": {"effort": level}}),
                    None => json!({"reasoning": {"enabled": effort == Effort::On}}),
                },
                &["effort", "reasoning.enabled"],
            ),
            Route::ChatThinking => {
                let kind = if effort == Effort::Off { "disabled" } else { "enabled" };
                let mut fields = json!({"thinking": {"type": kind}});
                if let Some(level) = level {
                    fields["reasoning_effort"] = json!(level);
                }
                (fields, &["effort", "thinking.type"])
            }
            Route::GeminiLevel => (
                json!({"generationConfig": {"thinkingConfig": {"thinkingLevel": level?}}}),
                GEMINI_NAMES,
            ),
            Route::GeminiBudget => {
                let tokens = if effort == Effort::Off { 0 } else { allowance()? };
                (
                    json!({"generationConfig": {"thinkingConfig": {"thinkingBudget": tokens}}}),
                    GEMINI_NAMES,
                )
            }
            Route::Ollama => (
                json!({"think": level.map_or(json!(effort == Effort::On), |l| json!(l))}),
                &["think"],
            ),
        };
        Some(self.part(fields, names))
    }

    fn part(&self, fields: Value, names: &'static [&'static str]) -> Part {
        let fields = if self.dialect == DialectKind::Bedrock {
            json!({"additionalModelRequestFields": fields})
        } else {
            fields
        };
        Part { fields, names }
    }

    /// The fields that ask for reasoning in readable form, and whether they may go out on their
    /// own. They must never switch thinking on: at Model default that leaves only Claude models
    /// that always think, which are the ones with levels and no switch.
    fn readable_part(&self) -> Option<(Part, bool)> {
        let reasons = self.caps.reasoning == Some(true);
        match self.route()? {
            Route::Adaptive if self.is_claude() => {
                let always_thinks = !self.toggle() && self.values().any(Effort::is_level);
                let fields = json!({"thinking": {"type": "adaptive", "display": "summarized"}});
                Some((self.part(fields, &["display"]), always_thinks))
            }
            Route::Responses if reasons => {
                Some((self.part(json!({"reasoning": {"summary": "auto"}}), &["summar"]), true))
            }
            Route::GeminiLevel | Route::GeminiBudget if reasons => {
                let fields = json!({"generationConfig": {"thinkingConfig": {"includeThoughts": true}}});
                let names = &["includethoughts", "include_thoughts"];
                Some((self.part(fields, names), true))
            }
            _ => None,
        }
    }

    /// The levels a person can choose from: none once this provider and model refused one.
    pub fn offer(&self, refused: &Refusals) -> Vec<Effort> {
        if refused.has(self.provider, self.model, Refused::Effort) {
            return vec![];
        }
        self.offered()
    }

    /// What to send for `requested` (`None` is Model default), leaving out what this provider
    /// and model were seen to refuse.
    pub fn plan(&self, requested: Option<Effort>, output_cap: Option<u64>, refused: &Refusals) -> Reasoning {
        let offered = self.offer(refused);
        let level = requested.and_then(|e| replace(e, &offered));
        let effort = level.and_then(|level| self.effort_part(level, output_cap));
        let (readable, readable_alone) = self
            .readable_part()
            .filter(|_| level != Some(Effort::Off))
            .filter(|_| !refused.has(self.provider, self.model, Refused::Readable))
            .filter(|(_, alone)| *alone || effort.is_some())
            .map_or((None, false), |(part, alone)| (Some(part), alone));
        Reasoning {
            level: level.filter(|_| effort.is_some()),
            effort,
            readable,
            readable_alone,
        }
    }
}

/// Output tokens left for the answer when a thinking allowance is cut to fit the output limit.
const ANSWER_ROOM: u64 = 1024;

/// Phrases rather than a bare "thinking", which also names the thinking blocks of a replayed
/// message: refusing one of those says nothing about the effort.
const THINKING_NAMES: &[&str] = &[
    "effort",
    "output_config",
    "budget_tokens",
    "thinking.type",
    "thinking.adaptive",
    "thinking.enabled",
    "thinking.disabled",
    "adaptive thinking",
    "support thinking",
];
const GEMINI_NAMES: &[&str] = &[
    "thinkinglevel", "thinking_level", "thinking level", "thinkingbudget", "thinking_budget",
    "thinking budget", "thinkingconfig", "thinking_config", "thinking is not",
];

/// A fragment of the request body, and the words (lowercase) by which a provider's error names it.
#[derive(Debug, Clone, PartialEq)]
struct Part {
    fields: Value,
    names: &'static [&'static str],
}

/// Which half of [`Reasoning`] a provider refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Refused {
    Effort,
    Readable,
}

/// The thinking fields of one model's requests, ready to merge into a body.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reasoning {
    /// The level in force after replacement; `None` is Model default.
    pub level: Option<Effort>,
    effort: Option<Part>,
    readable: Option<Part>,
    /// `readable` doesn't change how the model thinks, so it may be sent without an effort.
    readable_alone: bool,
}

impl Reasoning {
    pub fn apply(&self, body: &mut Value) {
        for part in [&self.effort, &self.readable].into_iter().flatten() {
            merge(body, &part.fields);
        }
    }

    /// Which part a provider's 400 is about, the readable form first: it is the one the run can
    /// lose without the person's choice being ignored.
    pub fn named_in(&self, error: &str) -> Option<Refused> {
        let error = error.to_lowercase();
        let named = |part: &Option<Part>| {
            part.as_ref()
                .is_some_and(|p| p.names.iter().any(|name| error.contains(name)))
        };
        if named(&self.readable) {
            Some(Refused::Readable)
        } else if named(&self.effort) {
            Some(Refused::Effort)
        } else {
            None
        }
    }

    pub fn without(&self, refused: Refused) -> Self {
        let mut rest = self.clone();
        match refused {
            Refused::Readable => rest.readable = None,
            Refused::Effort => {
                rest.level = None;
                rest.effort = None;
                if !rest.readable_alone {
                    rest.readable = None;
                }
            }
        }
        rest
    }
}

fn merge(into: &mut Value, from: &Value) {
    match (into, from) {
        (Value::Object(into), Value::Object(from)) => {
            for (key, value) in from {
                merge(into.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
        (into, from) => *into = from.clone(),
    }
}

/// What providers were seen to refuse, for the life of the process. Not stored: a provider that
/// starts accepting a field would stay blocked.
#[derive(Debug, Default)]
pub struct Refusals(Mutex<HashSet<(ProviderId, String, Refused)>>);

impl Refusals {
    pub fn has(&self, provider: &ProviderId, model: &str, refused: Refused) -> bool {
        let seen = self.0.lock();
        // The common case: nothing was ever refused, so no key is built.
        !seen.is_empty() && seen.contains(&(provider.clone(), model.to_string(), refused))
    }

    pub fn remember(&self, provider: &ProviderId, model: &str, refused: Refused) {
        self.0.lock().insert((provider.clone(), model.to_string(), refused));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Effort::*;

    fn caps(options: Value) -> Capabilities {
        Capabilities {
            reasoning: Some(true),
            reasoning_options: ReasoningOption::parse_all(&options),
            ..Default::default()
        }
    }

    struct Case {
        provider: ProviderId,
        model: &'static str,
        dialect: DialectKind,
        caps: Capabilities,
    }

    fn case(provider: &str, model: &'static str, dialect: DialectKind, options: Value) -> Case {
        Case {
            provider: ProviderId::new(provider.to_string()).unwrap(),
            model,
            dialect,
            caps: caps(options),
        }
    }

    impl Case {
        fn target(&self) -> Target<'_> {
            Target {
                provider: &self.provider,
                model: self.model,
                dialect: self.dialect,
                caps: &self.caps,
            }
        }

        fn body(&self, effort: Option<Effort>) -> Value {
            let mut body = json!({});
            self.target()
                .plan(effort, Some(64000), &Refusals::default())
                .apply(&mut body);
            body
        }
    }

    fn levels(values: &[&str]) -> Value {
        json!({"type": "effort", "values": values})
    }

    #[test]
    fn a_missing_level_becomes_the_nearest_lower_one() {
        let full = [Off, Low, Medium, High];
        for (requested, offered, expected) in [
            (High, &full[..], Some(High)),
            (Max, &full, Some(High)),
            (Minimal, &full, Some(Low)),
            (Off, &full, Some(Off)),
            (On, &full, None),
            (Medium, &[Low, High], Some(Low)),
            (Off, &[Low, High], Some(Low)),
            (Off, &[Medium, High], Some(Medium)),
            (On, &[Low, High], None),
            (High, &[Off, On], Some(On)),
            (Off, &[Off, On], Some(Off)),
            (High, &[], None),
            (Off, &[], None),
        ] {
            assert_eq!(replace(requested, offered), expected, "{requested:?} of {offered:?}");
        }
    }

    #[test]
    fn unknown_options_and_levels_are_dropped() {
        assert_eq!(
            ReasoningOption::parse_all(&json!([
                {"type": "effort", "values": ["none", "low", "default", "turbo", 3]},
                {"type": "toggle"},
                {"type": "budget_tokens", "min": 1024},
                {"type": "someday"},
                "nonsense"
            ])),
            vec![
                ReasoningOption::Effort { values: vec![Off, Low] },
                ReasoningOption::Toggle,
                ReasoningOption::BudgetTokens { min: Some(1024), max: None },
            ]
        );
        assert!(ReasoningOption::parse_all(&json!([])).is_empty());
        assert!(ReasoningOption::parse_all(&Value::Null).is_empty());
    }

    #[test]
    fn ollama_values_mix_switches_and_levels() {
        let offer = |values: Value| {
            let mut c = case("ollama", "m", DialectKind::Ollama, json!([]));
            c.caps.reasoning_options = ReasoningOption::from_ollama(values.as_array().unwrap());
            c.target().offered()
        };
        assert_eq!(offer(json!([false, true])), [Off, On]);
        assert_eq!(offer(json!(["low", "medium", "high"])), [Low, Medium, High]);
        assert_eq!(offer(json!([false, "low", "high"])), [Off, Low, High]);
        assert_eq!(offer(json!([false])), []);
    }

    /// One row per route: what it offers and what it sends.
    #[test]
    fn each_route_offers_and_sends_its_own_form() {
        use DialectKind::*;
        let all = || levels(&["low", "medium", "high", "xhigh", "max"]);
        let toggle = || json!({"type": "toggle"});
        let budget = || json!({"type": "budget_tokens", "min": 1024});

        let c = case("anthropic", "claude-opus-5-6", Anthropic, json!([all()]));
        assert_eq!(c.target().offered(), [Low, Medium, High, Xhigh, Max]);
        assert_eq!(
            c.body(Some(High)),
            json!({"thinking": {"type": "adaptive", "display": "summarized"}, "output_config": {"effort": "high"}})
        );

        let c = case("anthropic", "claude-haiku-5-5", Anthropic, json!([toggle(), all()]));
        assert_eq!(c.target().offered(), [Off, Low, Medium, High, Xhigh, Max]);
        assert_eq!(c.body(Some(Off)), json!({"thinking": {"type": "disabled"}}));

        let c = case("anthropic", "claude-haiku-4-5", Anthropic, json!([toggle(), budget()]));
        assert_eq!(c.target().offered(), [Off, Low, Medium, High]);
        assert_eq!(
            c.body(Some(Medium)),
            json!({"thinking": {"type": "enabled", "budget_tokens": 10240}})
        );

        let c = case(
            "anthropic", "claude-opus-4-5", Anthropic,
            json!([toggle(), levels(&["low", "medium", "high"]), budget()]),
        );
        assert_eq!(
            c.body(Some(Low)),
            json!({"thinking": {"type": "enabled", "budget_tokens": 4096}, "output_config": {"effort": "low"}})
        );

        let c = case("minimax", "MiniMax-M3", Anthropic, json!([toggle()]));
        assert_eq!(c.target().offered(), [Off, On]);
        assert_eq!(c.body(Some(High)), json!({"thinking": {"type": "adaptive"}}));

        let c = case("amazon-bedrock", "us.anthropic.claude-opus-5-6", Bedrock, json!([all()]));
        assert_eq!(
            c.body(Some(Low)),
            json!({"additionalModelRequestFields": {
                "thinking": {"type": "adaptive", "display": "summarized"},
                "output_config": {"effort": "low"},
            }})
        );
        let c = case("amazon-bedrock", "openai.gpt-oss-120b", Bedrock, json!([all()]));
        assert_eq!(c.target().offered(), []);

        let c = case("openai", "gpt-5.6", OpenAiResponses, json!([levels(&["none", "low", "high"])]));
        assert_eq!(c.target().offered(), [Off, Low, High]);
        assert_eq!(c.body(Some(High)), json!({"reasoning": {"effort": "high", "summary": "auto"}}));
        assert_eq!(c.body(Some(Off)), json!({"reasoning": {"effort": "none"}}));

        let c = case("xai", "grok-4.3", OpenAiChat, json!([levels(&["none", "low"]), toggle()]));
        assert_eq!(c.body(Some(Low)), json!({"reasoning_effort": "low"}));
        assert_eq!(c.body(Some(Off)), json!({"reasoning_effort": "none"}));
        let c = case("moonshotai", "kimi", OpenAiChat, json!([toggle()]));
        assert_eq!(c.target().offered(), [], "an unverified switch is not offered");

        let c = case("openrouter", "anthropic/claude-opus-5", OpenAiChat, json!([toggle(), all()]));
        assert_eq!(c.body(Some(Max)), json!({"reasoning": {"effort": "max"}}));
        assert_eq!(c.body(Some(Off)), json!({"reasoning": {"enabled": false}}));
        let c = case("openrouter", "x/y", OpenAiChat, json!([toggle()]));
        assert_eq!(c.body(Some(On)), json!({"reasoning": {"enabled": true}}));

        let c = case(
            "deepseek", "deepseek-v4-pro", OpenAiChat,
            json!([toggle(), levels(&["low", "high", "max"])]),
        );
        assert_eq!(
            c.body(Some(Medium)),
            json!({"thinking": {"type": "enabled"}, "reasoning_effort": "low"})
        );
        assert_eq!(c.body(Some(Off)), json!({"thinking": {"type": "disabled"}}));
        let c = case("zai", "glm-5", OpenAiChat, json!([toggle()]));
        assert_eq!(c.body(Some(On)), json!({"thinking": {"type": "enabled"}}));

        let c = case("azure", "gpt-5.4", OpenAiChat, json!([all()]));
        assert_eq!(c.target().offered(), []);
        assert_eq!(c.body(Some(High)), json!({}));
        let c = case("azure", "deepseek-v4", OpenAiChat, json!([all()]));
        assert_eq!(c.body(Some(High)), json!({"reasoning_effort": "high"}));

        let c = case("google", "gemini-4-neon", Gemini, json!([levels(&["low", "medium"])]));
        assert_eq!(
            c.body(Some(Medium)),
            json!({"generationConfig": {"thinkingConfig": {"thinkingLevel": "medium", "includeThoughts": true}}})
        );
        let c = case(
            "google", "gemini-2.5-flash", Gemini,
            json!([toggle(), {"type": "budget_tokens", "min": 0, "max": 24576}]),
        );
        assert_eq!(c.target().offered(), [Off, Low, Medium, High]);
        assert_eq!(
            c.body(Some(Off)),
            json!({"generationConfig": {"thinkingConfig": {"thinkingBudget": 0}}})
        );
        let c = case(
            "google", "gemini-2.5-pro", Gemini,
            json!([toggle(), {"type": "budget_tokens", "min": 128, "max": 32768}]),
        );
        assert_eq!(c.target().offered(), [Low, Medium, High], "its allowance can't be zero");

        let c = case("ollama", "gpt-oss", Ollama, json!([levels(&["low", "high"])]));
        assert_eq!(c.body(Some(High)), json!({"think": "high"}));
    }

    /// Model default asks only for readable text, and only where that can't switch thinking on.
    #[test]
    fn model_default_never_changes_how_a_model_thinks() {
        use DialectKind::*;
        let all = levels(&["low", "high", "max"]);
        let always = case("anthropic", "claude-opus-5-6", Anthropic, json!([all]));
        assert_eq!(
            always.body(None),
            json!({"thinking": {"type": "adaptive", "display": "summarized"}})
        );
        for silent in [
            case("anthropic", "claude-opus-4-8", Anthropic, json!([{"type": "toggle"}, all])),
            case("anthropic", "claude-haiku-4-5", Anthropic, json!([{"type": "budget_tokens"}])),
            case("minimax", "MiniMax-M4", Anthropic, json!([all])),
            case("deepseek", "deepseek-v4-pro", OpenAiChat, json!([all])),
            case("xai", "grok-4.7", OpenAiChat, json!([all])),
        ] {
            assert_eq!(silent.body(None), json!({}), "{}", silent.model);
        }
        let openai = case("openai", "gpt-5.6", OpenAiResponses, json!([all]));
        assert_eq!(openai.body(None), json!({"reasoning": {"summary": "auto"}}));
        let mut plain = case("openai", "gpt-4o", OpenAiResponses, json!([]));
        plain.caps.reasoning = Some(false);
        assert_eq!(plain.body(None), json!({}));
    }

    #[test]
    fn an_allowance_fits_the_model_and_the_output_limit() {
        let c = case(
            "anthropic", "claude-haiku-4-5", DialectKind::Anthropic,
            json!([{"type": "budget_tokens", "min": 1024, "max": 20000}]),
        );
        let tokens = |cap: u64| {
            let mut body = json!({});
            c.target()
                .plan(Some(High), Some(cap), &Refusals::default())
                .apply(&mut body);
            body.pointer("/thinking/budget_tokens").and_then(Value::as_u64)
        };
        assert_eq!(tokens(64000), Some(20000));
        assert_eq!(tokens(8000), Some(6976));
        assert_eq!(tokens(2000), None, "too little is left to think with");
    }

    #[test]
    fn a_refusal_drops_the_part_it_names() {
        let c = case(
            "openai", "gpt-5.6", DialectKind::OpenAiResponses,
            json!([levels(&["low", "high"])]),
        );
        let refused = Refusals::default();
        let plan = c.target().plan(Some(High), None, &refused);
        assert_eq!(
            plan.named_in("Your organization must be verified to generate reasoning summaries"),
            Some(Refused::Readable)
        );
        assert_eq!(plan.named_in("Unsupported parameter: 'reasoning.effort'"), Some(Refused::Effort));
        assert_eq!(plan.named_in("max_tokens is too large"), None);

        refused.remember(&c.provider, c.model, Refused::Effort);
        let plan = c.target().plan(Some(High), None, &refused);
        assert_eq!(plan.level, None);
        let mut body = json!({});
        plan.apply(&mut body);
        assert_eq!(body, json!({"reasoning": {"summary": "auto"}}));
    }

    /// The display setting lives inside `thinking`, so on a model that thinks only when asked it
    /// has to go with the effort.
    #[test]
    fn dropping_the_effort_never_leaves_thinking_on() {
        let c = case(
            "anthropic", "claude-opus-4-8", DialectKind::Anthropic,
            json!([{"type": "toggle"}, levels(&["low", "max"])]),
        );
        let plan = c.target().plan(Some(Low), None, &Refusals::default());
        let mut body = json!({});
        plan.without(Refused::Effort).apply(&mut body);
        assert_eq!(body, json!({}));
        assert_eq!(
            plan.named_in("messages.3: `thinking` blocks cannot be modified"),
            None,
            "a complaint about a replayed block is not about the effort"
        );
    }
}
