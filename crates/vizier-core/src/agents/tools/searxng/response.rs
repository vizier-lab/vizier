//! SearXNG's JSON answer as it comes (`RawResponse`, lenient: fields differ between versions
//! and engines) and the trimmed shape the model reads (`SearxngResponse`).

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Default, Deserialize)]
pub(super) struct RawResponse {
    #[serde(default)]
    query: String,
    #[serde(default)]
    results: Vec<RawResult>,
    /// Plain strings on older instances, objects with an `answer` on newer ones.
    #[serde(default)]
    answers: Vec<Value>,
    #[serde(default)]
    corrections: Vec<Value>,
    #[serde(default)]
    infoboxes: Vec<RawInfobox>,
    #[serde(default)]
    suggestions: Vec<Value>,
    /// `[engine, reason]` pairs.
    #[serde(default)]
    unresponsive_engines: Vec<Vec<Value>>,
}

#[derive(Debug, Default, Deserialize)]
struct RawResult {
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    engine: Option<String>,
    #[serde(default)]
    engines: Vec<String>,
    #[serde(default, rename = "publishedDate")]
    published_date: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawInfobox {
    #[serde(default)]
    infobox: String,
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    id: Option<String>,
}

/// What a SearXNG search found.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SearxngResponse {
    /// The query as searched.
    pub query: String,
    /// The results, best first.
    pub results: Vec<SearxngResult>,
    /// Direct answers some engines give (a calculation, a conversion, a definition).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<String>,
    /// Summary boxes about the topic, such as an encyclopedia entry.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub infoboxes: Vec<SearxngInfobox>,
    /// Related searches worth trying.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggestions: Vec<String>,
    /// Spelling corrections of the query.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corrections: Vec<String>,
    /// Engines that did not answer this time (`engine: reason`); results may be thinner.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unresponsive_engines: Vec<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SearxngResult {
    pub title: String,
    pub url: String,
    /// A snippet of the page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// The engines that returned it; more engines usually means a stronger match.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub engines: Vec<String>,
    /// When it was published, if the engine said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_date: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SearxngInfobox {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// Where it comes from, usually a link to the entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// A string, or the `answer` (else `text`) of an object; `None` for anything else or empty.
fn text_of(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(s) => s.as_str(),
        Value::Object(map) => map
            .get("answer")
            .or_else(|| map.get("text"))
            .and_then(Value::as_str)?,
        _ => return None,
    };
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

impl From<RawResponse> for SearxngResponse {
    fn from(raw: RawResponse) -> Self {
        let results = raw
            .results
            .into_iter()
            .filter(|r| !r.url.is_empty())
            .map(|r| {
                let mut engines = r.engines;
                if engines.is_empty()
                    && let Some(engine) = r.engine
                {
                    engines.push(engine);
                }
                SearxngResult {
                    title: r.title.trim().to_string(),
                    url: r.url,
                    content: non_empty(r.content),
                    engines,
                    published_date: non_empty(r.published_date),
                }
            })
            .collect();

        let infoboxes = raw
            .infoboxes
            .into_iter()
            .filter(|b| !b.infobox.trim().is_empty())
            .map(|b| SearxngInfobox {
                title: b.infobox.trim().to_string(),
                content: non_empty(b.content),
                url: non_empty(b.id).filter(|id| id.starts_with("http")),
            })
            .collect();

        let unresponsive_engines = raw
            .unresponsive_engines
            .iter()
            .filter_map(|pair| {
                let engine = pair.first()?.as_str()?;
                Some(match pair.get(1).and_then(Value::as_str) {
                    Some(reason) => format!("{engine}: {reason}"),
                    None => engine.to_string(),
                })
            })
            .collect();

        Self {
            query: raw.query,
            results,
            answers: raw.answers.iter().filter_map(text_of).collect(),
            infoboxes,
            suggestions: raw.suggestions.iter().filter_map(text_of).collect(),
            corrections: raw.corrections.iter().filter_map(text_of).collect(),
            unresponsive_engines,
        }
    }
}
