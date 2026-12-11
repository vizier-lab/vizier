//! The SearXNG addon's tools: a search on a SearXNG instance the person runs or trusts,
//! through its JSON API (`GET /search?format=json`).

use std::{marker::PhantomData, time::Duration};

use reqwest::StatusCode;
use serde::{Deserialize, Serialize};

use crate::{
    agents::tools::{ToolCategory, ToolContext, VizierTool},
    error::VizierError,
    integrations::IntegrationHealth,
};

mod response;

pub use response::{SearxngInfobox, SearxngResponse, SearxngResult};

#[cfg(test)]
mod tests;

/// Long enough for an instance that waits on its slowest engine, short enough not to hang a turn.
const TIMEOUT: Duration = Duration::from_secs(20);

/// How results are filtered by SearXNG's own safe search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SafeSearch {
    Off,
    Moderate,
    Strict,
}

impl SafeSearch {
    pub const OPTIONS: [&'static str; 3] = ["off", "moderate", "strict"];

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "off" => Some(Self::Off),
            "moderate" => Some(Self::Moderate),
            "strict" => Some(Self::Strict),
            _ => None,
        }
    }

    /// The `safesearch` query value SearXNG expects.
    fn level(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::Moderate => 1,
            Self::Strict => 2,
        }
    }
}

/// One SearXNG addon's settings, read from its integration.
#[derive(Debug, Clone)]
pub struct SearxngConfig {
    /// The instance's address, with any path prefix it is served under.
    pub url: String,
    pub safesearch: SafeSearch,
    /// A language code such as `en` or `de-CH`; the instance's default when empty.
    pub language: Option<String>,
    /// Engines to ask instead of the instance's defaults for the category.
    pub engines: Vec<String>,
    /// HTTP basic auth, for an instance behind a reverse proxy that asks for it.
    pub basic_auth: Option<(String, Option<String>)>,
}

pub trait SearchCategory {
    const NAME: &'static str;
    /// The SearXNG category searched.
    const CATEGORY: &'static str;
    fn description() -> &'static str;
}

pub struct WebSearch;
impl SearchCategory for WebSearch {
    const NAME: &'static str = "searxng_search_web";
    const CATEGORY: &'static str = "general";
    fn description() -> &'static str {
        "Search the web through the SearXNG instance, which asks several search engines at once"
    }
}

pub struct NewsSearch;
impl SearchCategory for NewsSearch {
    const NAME: &'static str = "searxng_search_news";
    const CATEGORY: &'static str = "news";
    fn description() -> &'static str {
        "Find recent news through the SearXNG instance"
    }
}

/// How far back results may go.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum TimeRange {
    Day,
    Week,
    Month,
    Year,
}

impl TimeRange {
    fn as_str(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
            Self::Year => "year",
        }
    }
}

#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema)]
pub struct SearxngSearchArgs {
    /// Terms, keywords or a question to search for.
    pub query: String,
    /// Page of the results, starting from 1. Defaults to 1.
    #[serde(default)]
    pub page: Option<u32>,
    /// Only results from the last day, week, month or year. Not every engine honours it.
    #[serde(default)]
    pub time_range: Option<TimeRange>,
}

/// One of the SearXNG addon's tools (`searxng_search_web`, `searxng_search_news`).
pub struct SearxngSearch<T: SearchCategory> {
    _category: PhantomData<T>,
    config: SearxngConfig,
    client: reqwest::Client,
    /// Where a failure the person must fix (unreachable instance, JSON switched off, rejected
    /// login) is recorded, so the addon's card shows it; cleared on the next success.
    health: Option<(IntegrationHealth, String)>,
}

impl<T: SearchCategory> SearxngSearch<T> {
    pub fn new(config: SearxngConfig, health: Option<(IntegrationHealth, String)>) -> Self {
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .user_agent(concat!("vizier/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_default();
        Self { _category: PhantomData, config, client, health }
    }

    fn endpoint(&self) -> String {
        format!("{}/search", self.config.url.trim_end_matches('/'))
    }

    fn params(&self, args: &SearxngSearchArgs) -> Vec<(&'static str, String)> {
        let mut params = vec![
            ("q", args.query.clone()),
            ("format", "json".to_string()),
            ("categories", T::CATEGORY.to_string()),
            ("pageno", args.page.unwrap_or(1).max(1).to_string()),
            ("safesearch", self.config.safesearch.level().to_string()),
        ];
        if let Some(language) = &self.config.language {
            params.push(("language", language.clone()));
        }
        if !self.config.engines.is_empty() {
            params.push(("engines", self.config.engines.join(",")));
        }
        if let Some(range) = args.time_range {
            params.push(("time_range", range.as_str().to_string()));
        }
        params
    }

    /// Records a failure on the addon's card and returns it as the tool's error.
    fn fail(&self, card: String, error: String) -> VizierError {
        if let Some((health, id)) = &self.health {
            health.fail(id, card);
        }
        VizierError(error)
    }

    pub async fn search(&self, args: SearxngSearchArgs) -> Result<SearxngResponse, VizierError> {
        let mut request = self
            .client
            .get(self.endpoint())
            .query(&self.params(&args))
            .header(reqwest::header::ACCEPT, "application/json");
        if let Some((user, password)) = &self.config.basic_auth {
            request = request.basic_auth(user, password.as_ref());
        }

        let response = match request.send().await {
            Ok(response) => response,
            Err(err) => {
                return Err(self.fail(
                    format!("Could not reach the SearXNG instance at {}", self.config.url),
                    format!("searxng: could not reach {}: {err}", self.config.url),
                ));
            }
        };

        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        match status {
            StatusCode::OK => {}
            StatusCode::UNAUTHORIZED => {
                return Err(self.fail(
                    "The SearXNG instance rejected the username or password (401)".into(),
                    "searxng: the instance answered 401; check the addon's username and password".into(),
                ));
            }
            // SearXNG answers 403 when `json` is not among `search.formats` in its settings.yml.
            StatusCode::FORBIDDEN => {
                return Err(self.fail(
                    "The SearXNG instance refuses JSON: add `json` to `search.formats` in its settings.yml".into(),
                    "searxng: the instance answered 403, which usually means its JSON API is off; \
                     the person running it must add `json` to `search.formats` in settings.yml"
                        .into(),
                ));
            }
            StatusCode::TOO_MANY_REQUESTS => {
                return Err(VizierError(
                    "searxng: the instance's limiter refused the search (429); wait before \
                     searching again"
                        .into(),
                ));
            }
            _ => {
                return Err(VizierError(format!(
                    "searxng: the instance answered {status}: {}",
                    snippet(&body)
                )));
            }
        }

        let raw: response::RawResponse = match serde_json::from_str(&body) {
            Ok(raw) => raw,
            // A 200 that is not JSON is the HTML page of an instance, or of a login wall.
            Err(_) => {
                return Err(self.fail(
                    "The SearXNG instance did not answer with JSON: check the address and that `json` is in `search.formats`".into(),
                    format!(
                        "searxng: the instance did not answer with JSON (is the address right, and is \
                         `json` in `search.formats`?): {}",
                        snippet(&body)
                    ),
                ));
            }
        };

        if let Some((health, id)) = &self.health {
            health.clear(id);
        }
        Ok(raw.into())
    }
}

/// The start of a body, for an error message.
fn snippet(body: &str) -> String {
    let body = body.trim();
    match body.char_indices().nth(200) {
        Some((end, _)) => format!("{}…", &body[..end]),
        None => body.to_string(),
    }
}

#[async_trait::async_trait]
impl<T: SearchCategory + Send + Sync> VizierTool for SearxngSearch<T> {
    type Input = SearxngSearchArgs;
    type Output = SearxngResponse;

    /// Listed under the `searxng` addon's category, not a built-in one.
    fn category() -> Option<ToolCategory> {
        None
    }

    fn name() -> String {
        T::NAME.to_string()
    }

    fn description(&self) -> String {
        T::description().to_string()
    }

    async fn call(&self, args: Self::Input, _ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        self.search(args).await
    }
}
