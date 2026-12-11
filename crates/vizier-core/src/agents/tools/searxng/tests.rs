use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use axum::{
    Router,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::get,
};
use serde_json::json;

use super::*;

/// One request the mock instance saw: its query and its `Authorization` header.
type Seen = (HashMap<String, String>, Option<String>);

/// What the mock instance saw, and what it answers.
#[derive(Clone, Default)]
struct Mock {
    seen: Arc<Mutex<Vec<Seen>>>,
    status: u16,
    body: String,
}

async fn handle(
    State(mock): State<Mock>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    mock.seen.lock().unwrap().push((params, auth));
    (StatusCode::from_u16(mock.status).unwrap(), mock.body.clone())
}

/// A mock instance served under a path prefix, as a reverse proxy would.
async fn instance(status: u16, body: impl Into<String>) -> (String, Mock) {
    let mock = Mock { status, body: body.into(), ..Default::default() };
    let app = Router::new()
        .route("/searx/search", get(handle))
        .with_state(mock.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/searx/", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, mock)
}

fn config(url: &str) -> SearxngConfig {
    SearxngConfig {
        url: url.to_string(),
        safesearch: SafeSearch::Moderate,
        language: None,
        engines: vec![],
        basic_auth: None,
    }
}

fn args(query: &str) -> SearxngSearchArgs {
    SearxngSearchArgs { query: query.into(), page: None, time_range: None }
}

fn tool<T: SearchCategory>(config: SearxngConfig) -> (SearxngSearch<T>, IntegrationHealth) {
    let health = IntegrationHealth::default();
    let tool = SearxngSearch::<T>::new(config, Some((health.clone(), "sx-1".into())));
    (tool, health)
}

#[tokio::test]
async fn a_search_sends_the_settings_and_trims_the_answer() {
    let body = json!({
        "query": "rust",
        "number_of_results": 0,
        "results": [
            {"title": " The Rust Language ", "url": "https://www.rust-lang.org/", "content": "A language…",
             "engine": "duckduckgo", "engines": ["duckduckgo", "brave"], "score": 4.0,
             "parsed_url": ["https", "www.rust-lang.org"], "publishedDate": null},
            {"title": "No address", "url": "", "content": "dropped"},
            {"title": "Old instance", "url": "https://example.com", "content": "", "engine": "bing",
             "publishedDate": "2025-01-02T00:00:00"}
        ],
        "answers": ["42", {"answer": "forty-two", "url": null}, {"other": 1}],
        "corrections": [],
        "infoboxes": [{"infobox": "Rust", "id": "https://en.wikipedia.org/wiki/Rust", "content": "A language.", "urls": []}],
        "suggestions": ["rust book", ""],
        "unresponsive_engines": [["google", "timeout"], ["qwant"]]
    });
    let (url, mock) = instance(200, body.to_string()).await;
    let mut config = config(&url);
    config.safesearch = SafeSearch::Strict;
    config.language = Some("en".into());
    config.engines = vec!["duckduckgo".into(), "brave".into()];
    config.basic_auth = Some(("me".into(), Some("pw".into())));
    let (tool, health) = tool::<NewsSearch>(config);
    health.fail("sx-1", "earlier failure".into());

    let answer = tool
        .search(SearxngSearchArgs { query: "rust".into(), page: Some(2), time_range: Some(TimeRange::Week) })
        .await
        .unwrap();

    let (params, auth) = mock.seen.lock().unwrap()[0].clone();
    assert_eq!(params["q"], "rust");
    assert_eq!(params["format"], "json");
    assert_eq!(params["categories"], "news");
    assert_eq!(params["pageno"], "2");
    assert_eq!(params["safesearch"], "2");
    assert_eq!(params["language"], "en");
    assert_eq!(params["engines"], "duckduckgo,brave");
    assert_eq!(params["time_range"], "week");
    assert!(auth.unwrap().starts_with("Basic "));

    assert_eq!(
        answer,
        SearxngResponse {
            query: "rust".into(),
            results: vec![
                SearxngResult {
                    title: "The Rust Language".into(),
                    url: "https://www.rust-lang.org/".into(),
                    content: Some("A language…".into()),
                    engines: vec!["duckduckgo".into(), "brave".into()],
                    published_date: None,
                },
                SearxngResult {
                    title: "Old instance".into(),
                    url: "https://example.com".into(),
                    content: None,
                    engines: vec!["bing".into()],
                    published_date: Some("2025-01-02T00:00:00".into()),
                },
            ],
            answers: vec!["42".into(), "forty-two".into()],
            infoboxes: vec![SearxngInfobox {
                title: "Rust".into(),
                content: Some("A language.".into()),
                url: Some("https://en.wikipedia.org/wiki/Rust".into()),
            }],
            suggestions: vec!["rust book".into()],
            corrections: vec![],
            unresponsive_engines: vec!["google: timeout".into(), "qwant".into()],
        }
    );
    assert_eq!(health.get("sx-1"), None, "a success clears the card");
}

#[tokio::test]
async fn the_web_tool_searches_the_general_category_from_page_one() {
    let (url, mock) = instance(200, r#"{"query":"q","results":[]}"#).await;
    let (tool, _) = tool::<WebSearch>(config(&url));
    let answer = tool.search(args("q")).await.unwrap();
    assert!(answer.results.is_empty());
    let (params, auth) = mock.seen.lock().unwrap()[0].clone();
    assert_eq!(params["categories"], "general");
    assert_eq!(params["pageno"], "1");
    assert_eq!(params["safesearch"], "1");
    assert!(!params.contains_key("language"));
    assert!(!params.contains_key("engines"));
    assert!(!params.contains_key("time_range"));
    assert_eq!(auth, None);
}

#[tokio::test]
async fn json_switched_off_is_explained_and_shown_on_the_card() {
    let (url, _) = instance(403, "Forbidden").await;
    let (tool, health) = tool::<WebSearch>(config(&url));
    let err = tool.search(args("q")).await.unwrap_err();
    assert!(err.0.contains("search.formats"), "{}", err.0);
    assert!(health.get("sx-1").unwrap().contains("search.formats"));
}

#[tokio::test]
async fn an_html_page_is_not_mistaken_for_results() {
    let (url, _) = instance(200, "<!DOCTYPE html><html>login</html>").await;
    let (tool, health) = tool::<WebSearch>(config(&url));
    let err = tool.search(args("q")).await.unwrap_err();
    assert!(err.0.contains("did not answer with JSON"), "{}", err.0);
    assert!(health.get("sx-1").is_some());
}

#[tokio::test]
async fn a_rejected_login_is_shown_on_the_card() {
    let (url, _) = instance(401, "").await;
    let (tool, health) = tool::<WebSearch>(config(&url));
    let err = tool.search(args("q")).await.unwrap_err();
    assert!(err.0.contains("401"), "{}", err.0);
    assert!(health.get("sx-1").unwrap().contains("username or password"));
}

#[tokio::test]
async fn the_limiter_is_a_tool_error_only() {
    let (url, _) = instance(429, "Too Many Requests").await;
    let (tool, health) = tool::<WebSearch>(config(&url));
    let err = tool.search(args("q")).await.unwrap_err();
    assert!(err.0.contains("429"), "{}", err.0);
    assert_eq!(health.get("sx-1"), None, "a busy instance is not misconfigured");
}

#[tokio::test]
async fn an_unreachable_instance_is_shown_on_the_card() {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let (tool, health) = tool::<WebSearch>(config(&format!("http://127.0.0.1:{port}")));
    let err = tool.search(args("q")).await.unwrap_err();
    assert!(err.0.contains("could not reach"), "{}", err.0);
    assert!(health.get("sx-1").unwrap().contains("Could not reach"));
}

#[test]
fn a_long_body_is_cut_on_a_character_boundary() {
    let body = "é".repeat(500);
    let cut = snippet(&body);
    assert_eq!(cut.chars().count(), 201);
    assert!(cut.ends_with('…'));
}

/// Against a real instance: `SEARXNG_URL=http://localhost:8888 cargo test -p vizier-core
/// --features addon-searxng searxng::tests::a_live_instance -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "needs a SearXNG instance with JSON on, named by SEARXNG_URL"]
async fn a_live_instance_answers_both_tools() {
    let url = std::env::var("SEARXNG_URL").expect("SEARXNG_URL");
    let (web, health) = tool::<WebSearch>(config(&url));
    let found = web.search(args("rust programming language")).await.unwrap();
    assert!(!found.results.is_empty(), "{found:?}");
    assert!(found.results.iter().all(|r| r.url.starts_with("http")));
    let (news, _) = tool::<NewsSearch>(config(&url));
    let recent = news
        .search(SearxngSearchArgs { query: "technology".into(), page: Some(1), time_range: Some(TimeRange::Week) })
        .await
        .unwrap();
    let page_two = web
        .search(SearxngSearchArgs { query: "rust programming language".into(), page: Some(2), time_range: None })
        .await
        .unwrap();
    assert_ne!(found.results.first().map(|r| &r.url), page_two.results.first().map(|r| &r.url));
    assert_eq!(health.get("sx-1"), None);
    tracing::info!(web = found.results.len(), news = recent.results.len(), "live search");
    for r in found.results.iter().take(3).chain(recent.results.iter().take(3)) {
        tracing::info!("{} | {} | {:?} | {:?}", r.title, r.url, r.engines, r.published_date);
    }
    tracing::info!("web unresponsive: {:?}", found.unresponsive_engines);
}
