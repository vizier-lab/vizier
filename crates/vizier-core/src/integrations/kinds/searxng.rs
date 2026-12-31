use serde_json::{Value, json};

use crate::{
    agents::tools::{
        VizierToolSet,
        searxng::{NewsSearch, SafeSearch, SearxngConfig, SearxngSearch, WebSearch},
    },
    integrations::kind::{
        AgentToolContext, Contribution, FieldType, IntegrationKind, KindField, KindListing,
        string_setting,
    },
    schema::{Integration, IntegrationFamily},
};

pub struct SearxngKind;

/// The engines setting: comma-separated text, as the Addons form sends it, or a list, as an
/// agent or the API may.
fn engines(settings: &Value) -> Vec<String> {
    let names: Vec<&str> = match settings.get("engines") {
        Some(Value::String(text)) => text.split(',').collect(),
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).collect(),
        _ => vec![],
    };
    names
        .into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

fn safesearch(settings: &Value) -> SafeSearch {
    string_setting(settings, "safesearch")
        .and_then(SafeSearch::parse)
        .unwrap_or(SafeSearch::Moderate)
}

impl IntegrationKind for SearxngKind {
    fn id(&self) -> &'static str {
        "searxng"
    }

    fn required_flag(&self) -> Option<&'static str> {
        Some("addon-searxng")
    }

    fn family(&self) -> IntegrationFamily {
        IntegrationFamily::Addon
    }

    fn listing(&self) -> KindListing {
        KindListing {
            name: "SearXNG".into(),
            description: "Search the web and the news through a SearXNG instance".into(),
            icon: "searxng".into(),
            fields: vec![
                KindField::new("url", "Instance URL", FieldType::String).required().sent_to(true),
                KindField::new("safesearch", "Safe search", FieldType::Select)
                    .options(SafeSearch::OPTIONS.to_vec())
                    .default(json!("moderate")),
                KindField::new("language", "Language", FieldType::String).advanced(),
                KindField::new("engines", "Engines (comma-separated)", FieldType::String).advanced(),
                KindField::new("username", "Username", FieldType::String).advanced(),
                KindField::new("password", "Password", FieldType::Secret).advanced(),
            ],
        }
    }

    fn validate(&self, _name: &str, settings: &Value) -> Result<(), String> {
        if let Some(url) = string_setting(settings, "url") {
            let parsed = reqwest::Url::parse(url.trim())
                .map_err(|_| format!("'{url}' is not a URL, e.g. https://search.example.com"))?;
            if !matches!(parsed.scheme(), "http" | "https") {
                return Err("the instance URL must start with http:// or https://".into());
            }
            if parsed.query().is_some() || parsed.fragment().is_some() {
                return Err("give the instance's address without a query or a '#'".into());
            }
        }
        match settings.get("safesearch") {
            None | Some(Value::Null) => {}
            Some(Value::String(s)) if SafeSearch::parse(s).is_some() => {}
            Some(_) => return Err("safesearch must be off, moderate or strict".into()),
        }
        match settings.get("engines") {
            None | Some(Value::Null) => {}
            Some(Value::String(_)) => {}
            Some(Value::Array(list)) if list.iter().all(Value::is_string) => {}
            Some(_) => return Err("engines must be engine names, separated by commas".into()),
        }
        if string_setting(settings, "username").is_none()
            && string_setting(settings, "password").is_some()
        {
            return Err("a password needs a username".into());
        }
        Ok(())
    }

    fn contribute(&self, integration: &Integration, ctx: &AgentToolContext) -> Contribution {
        let settings = &integration.settings;
        let Some(url) = string_setting(settings, "url") else {
            return Contribution::default();
        };
        let config = SearxngConfig {
            url: url.trim().to_string(),
            safesearch: safesearch(settings),
            language: string_setting(settings, "language").map(|s| s.trim().to_string()),
            engines: engines(settings),
            basic_auth: string_setting(settings, "username").map(|user| {
                (
                    user.to_string(),
                    string_setting(settings, "password").map(String::from),
                )
            }),
        };
        let health = Some((ctx.health.clone(), integration.id.clone()));
        Contribution {
            native: VizierToolSet::new()
                .tool(SearxngSearch::<WebSearch>::new(config.clone(), health.clone()))
                .tool(SearxngSearch::<NewsSearch>::new(config, health)),
            mcp: None,
            addon: Some("searxng".into()),
            hooks: vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_url_is_required_and_checked() {
        assert_eq!(SearxngKind.missing(&json!({"safesearch": "off"})), ["url"]);
        assert!(SearxngKind.missing(&json!({"url": "http://localhost:8888"})).is_empty());
        assert!(SearxngKind.validate("s", &json!({"url": "http://localhost:8888"})).is_ok());
        assert!(SearxngKind.validate("s", &json!({"url": "https://example.com/searx/"})).is_ok());
        assert!(SearxngKind.validate("s", &json!({"url": "search.example.com"})).is_err());
        assert!(SearxngKind.validate("s", &json!({"url": "ftp://example.com"})).is_err());
        assert!(SearxngKind.validate("s", &json!({"url": "https://e.com/search?q=x"})).is_err());
    }

    #[test]
    fn options_are_checked() {
        let ok = json!({"url": "http://h", "safesearch": "strict", "engines": ["ddg"]});
        assert!(SearxngKind.validate("s", &ok).is_ok());
        assert!(SearxngKind.validate("s", &json!({"safesearch": "high"})).is_err());
        assert!(SearxngKind.validate("s", &json!({"safesearch": 1})).is_err());
        assert!(SearxngKind.validate("s", &json!({"engines": "ddg, brave"})).is_ok());
        assert!(SearxngKind.validate("s", &json!({"engines": [1]})).is_err());
        assert!(SearxngKind.validate("s", &json!({"password": "pw"})).is_err());
        assert!(SearxngKind.validate("s", &json!({"username": "me", "password": "pw"})).is_ok());
    }

    #[test]
    fn an_edit_without_the_password_keeps_it() {
        let stored = json!({"url": "http://h", "username": "me", "password": "hunter2-long"});
        assert_eq!(
            SearxngKind.redact(&stored),
            json!({"url": "http://h", "username": "me", "password": "••••long"})
        );
        assert_eq!(
            SearxngKind.merge_secrets(&stored, json!({"url": "http://h2", "username": "me"})),
            json!({"url": "http://h2", "username": "me", "password": "hunter2-long"})
        );
    }

    #[test]
    fn settings_are_read_leniently() {
        assert_eq!(safesearch(&json!({})), SafeSearch::Moderate);
        assert_eq!(safesearch(&json!({"safesearch": "off"})), SafeSearch::Off);
        assert_eq!(engines(&json!({"engines": [" ddg ", "", 3, "brave"]})), ["ddg", "brave"]);
        assert_eq!(engines(&json!({"engines": " ddg, ,brave "})), ["ddg", "brave"]);
        assert!(engines(&json!({"engines": ""})).is_empty());
    }
}
