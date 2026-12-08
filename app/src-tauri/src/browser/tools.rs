//! The browser tools' inputs and results, as the WebUI declares them to the model.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

/// A tool's error, read by the model as `code: message`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fail {
    pub code: String,
    pub message: String,
}

impl Fail {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    pub fn no_browser() -> Self {
        Self::new("no_browser", "no browser is open in this conversation; open a page first")
    }

    /// An error the page driver threw.
    pub fn from_page(error: &str) -> Self {
        match error.split_once(": ") {
            Some((code, message)) if ["stale_ref", "no_element", "refused", "unsupported"].contains(&code) => {
                Self::new(code, message)
            }
            _ => Self::new("unsupported", error),
        }
    }
}

impl std::fmt::Display for Fail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

/// What the driver says about a page.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct PageState {
    pub url: String,
    pub title: String,
    pub ready: String,
    /// Differs for every document, so a new one is noticed even at the same address.
    pub doc: String,
    pub mutations: u64,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl PageState {
    /// The webview's own page for an address it could not load.
    pub fn failed_to_load(&self) -> bool {
        self.url.starts_with("chrome-error:")
    }
}

/// A file the WebUI uploads and names on the tool's result.
#[derive(Debug, Clone, Serialize)]
pub struct Blob {
    pub name: String,
    pub mime: String,
    pub base64: String,
    /// The model receives it in its next step.
    pub see: bool,
}

/// A successful call.
#[derive(Debug, Clone, Default)]
pub struct Done {
    pub result: Value,
    pub blobs: Vec<Blob>,
}

pub fn page_json(state: &PageState, tab: &str) -> Value {
    json!({ "url": state.url, "title": state.title, "tab": tab })
}

/// The part every result carries.
pub fn report(page: Value, changed: bool, navigated: bool, new_tab: Option<&str>) -> Value {
    json!({
        "page": page,
        "changed": changed,
        "navigated": navigated,
        "new_tab": new_tab,
        "downloads": [],
    })
}

#[derive(Debug, Deserialize)]
pub struct OpenArgs {
    pub url: String,
    #[serde(default)]
    pub new_tab: bool,
}

#[derive(Debug, Deserialize)]
pub struct GoArgs {
    pub to: Go,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Go {
    Back,
    Forward,
    Reload,
}

#[derive(Debug, Default, Deserialize)]
pub struct ReadArgs {
    pub text: Option<bool>,
    pub max_chars: Option<u64>,
    pub within: Option<String>,
}

impl ReadArgs {
    pub fn driver_options(&self, from: u64) -> Value {
        json!({
            "text": self.text.unwrap_or(true),
            "maxChars": self.max_chars.unwrap_or(20_000).clamp(1, 100_000),
            "within": self.within,
            "from": from,
        })
    }
}

#[derive(Debug, Deserialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum WaitFor {
    Settle,
    Element,
    Text,
    Navigation,
    Download,
}

#[derive(Debug, Deserialize)]
pub struct WaitArgs {
    #[serde(rename = "for")]
    pub wanted: WaitFor,
    pub value: Option<String>,
    pub timeout_ms: Option<u64>,
}

impl WaitArgs {
    pub fn timeout(&self) -> std::time::Duration {
        std::time::Duration::from_millis(self.timeout_ms.unwrap_or(10_000).clamp(1_000, 20_000))
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct ScreenshotArgs {
    pub see: Option<bool>,
}

#[derive(Debug, Deserialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum TabsAction {
    List,
    Switch,
    Close,
}

#[derive(Debug, Deserialize)]
pub struct TabsArgs {
    pub action: TabsAction,
    pub tab: Option<String>,
}

/// Read a tool's input.
pub fn input<T: serde::de::DeserializeOwned>(args: &Value) -> Result<T, Fail> {
    serde_json::from_value(args.clone()).map_err(|e| Fail::new("unsupported", format!("bad input: {e}")))
}

/// The address to open: `http(s)`, or a bare host.
pub fn address(input: &str) -> Result<Url, Fail> {
    let input = input.trim();
    let with_scheme = if input.contains("://") || input == "about:blank" {
        input.to_string()
    } else {
        format!("https://{input}")
    };
    let url = Url::parse(&with_scheme).map_err(|_| Fail::new("unreachable", format!("{input} is not a web address")))?;
    let web = matches!(url.scheme(), "http" | "https" | "about");
    if !web || !super::guard::may_navigate(&url) {
        return Err(Fail::new("refused", format!("{input} cannot be opened in the browser")));
    }
    Ok(url)
}

/// A name no other file of the conversation has, so the result names the stored file.
pub fn picture_name() -> String {
    let id = uuid::Uuid::new_v4().simple().to_string();
    format!("page-{}.png", &id[..8])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_web_addresses() {
        assert_eq!(address("example.com/a").unwrap().as_str(), "https://example.com/a");
        assert_eq!(address(" http://localhost:4790/ ").unwrap().as_str(), "http://localhost:4790/");
        for refused in ["file:///etc/passwd", "ftp://example.com", "http://tauri.localhost/"] {
            assert_eq!(address(refused).unwrap_err().code, "refused", "{refused}");
        }
        assert_eq!(address("javascript:alert(1)").unwrap_err().code, "unreachable");
    }

    #[test]
    fn results_carry_the_page_and_what_changed() {
        let state = PageState {
            url: "https://fares.example/".into(),
            title: "Where to next?".into(),
            ..Default::default()
        };
        assert_eq!(
            report(page_json(&state, "t1"), true, false, None),
            json!({
                "page": { "url": "https://fares.example/", "title": "Where to next?", "tab": "t1" },
                "changed": true,
                "navigated": false,
                "new_tab": null,
                "downloads": [],
            })
        );
    }

    #[test]
    fn a_page_error_keeps_its_code() {
        assert_eq!(Fail::from_page("stale_ref: ref_1 is old").to_string(), "stale_ref: ref_1 is old");
        assert_eq!(Fail::from_page("TypeError: x is not a function").code, "unsupported");
    }

    #[test]
    fn limits_hold() {
        let read: ReadArgs = input(&json!({ "max_chars": 10_000_000 })).unwrap();
        assert_eq!(read.driver_options(3)["maxChars"], 100_000);
        let wait: WaitArgs = input(&json!({ "for": "text", "timeout_ms": 5 })).unwrap();
        assert_eq!(wait.timeout().as_millis(), 1_000);
        assert_eq!(input::<GoArgs>(&json!({ "to": "sideways" })).unwrap_err().code, "unsupported");
        assert!(picture_name().ends_with(".png"));
    }
}
