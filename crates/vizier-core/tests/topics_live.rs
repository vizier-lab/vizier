//! Live topic-reading check (T045): needs a real reader model and provider keys, so it is
//! ignored by default.

use std::time::Duration;

use vizier_core::{
    collections::reader::{self, Reading},
    config::{VizierConfig, provider::ProviderId},
    dependencies::VizierDependencies,
    llm::CompletionModel as _,
    schema::agent::CompletionRetryConfig,
};

#[derive(serde::Deserialize)]
struct Fixture {
    topics: Vec<String>,
    messages: Vec<Entry>,
}

#[derive(serde::Deserialize)]
struct Entry {
    intended: usize,
    message: String,
}

#[tokio::test]
#[ignore = "needs a real reader model and provider keys"]
async fn topics_fixture_matches_a_real_reader() {
    let Ok(provider_raw) = std::env::var("VIZIER_LIVE_READER_PROVIDER") else {
        eprintln!("set VIZIER_LIVE_READER_PROVIDER and VIZIER_LIVE_READER_MODEL to run this test");
        return;
    };
    let Ok(model_name) = std::env::var("VIZIER_LIVE_READER_MODEL") else {
        eprintln!("set VIZIER_LIVE_READER_MODEL to run this test");
        return;
    };
    let provider = ProviderId::parse(&provider_raw).expect("a valid provider id");
    let fixture: Fixture = serde_json::from_str(include_str!("fixtures/topics.json")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let deps = VizierDependencies::new(VizierConfig::with_workspace(dir.path().to_path_buf()))
        .await
        .unwrap();
    let resolved = vizier_core::llm::resolve::resolve(&deps, &provider, &model_name, &Default::default())
        .await
        .expect("the reader resolves from the environment's credentials");
    let model = vizier_core::llm::build(
        resolved,
        deps.http.clone(),
        CompletionRetryConfig {
            max_attempts: 1,
            ..Default::default()
        },
    );
    let mut matched = 0usize;
    for entry in &fixture.messages {
        let request = reader::build_request(&fixture.topics, &entry.message, &[], true);
        let deadline = Some(tokio::time::Instant::now() + Duration::from_secs(5));
        let answer = match model.complete_until_failure(request, deadline, false).await {
            Ok(response) => reader::parse(&response.text(), fixture.topics.len(), true),
            Err(e) => {
                eprintln!("reader failed for {:?}: {}", entry.message, e.message);
                Reading::None
            }
        };
        if answer == Reading::Topic(entry.intended) {
            matched += 1;
        }
    }
    assert!(
        matched >= 45,
        "at least 45 of 50 messages should match their intended topic, got {matched}"
    );
}
