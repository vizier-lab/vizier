//! The cluster record on the in-process bus: the first node creates it, a node that differs is
//! refused naming both sides, and the schema moves only through the leader.

use std::sync::Arc;
use std::time::Duration;

use vizier_schema::{InProcess, SharedState};
use vizier_fleet::{
    CLUSTER_VERSION_KEY, ClusterError, ClusterVersion, Joined, check_or_create, codes, rewrite_schema,
    wait_for_schema,
};

fn state() -> Arc<dyn SharedState> {
    InProcess::new().bus().state
}

fn node() -> ClusterVersion {
    ClusterVersion::new(1, "0023_agent_change", ["channel/discord", "addon/docker"])
}

fn refused(result: Result<Joined, ClusterError>) -> Vec<(&'static str, String)> {
    match result {
        Err(ClusterError::Refused(problems)) => problems.into_iter().map(|p| (p.code, p.message)).collect(),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[tokio::test]
async fn the_first_node_creates_the_record_and_an_equal_one_joins() {
    let state = state();
    assert_eq!(check_or_create(&*state, &node()).await, Ok(Joined::Ready));
    let stored = state.get(CLUSTER_VERSION_KEY).await.unwrap().expect("created");
    let record: ClusterVersion = serde_json::from_slice(&stored.value).unwrap();
    assert_eq!(record, node());
    assert_eq!(record.capabilities, ["addon/docker", "channel/discord"], "sorted");

    let same = ClusterVersion::new(1, "0023_agent_change", ["addon/docker", "channel/discord", "addon/docker"]);
    assert_eq!(check_or_create(&*state, &same).await, Ok(Joined::Ready));
}

#[tokio::test]
async fn nodes_starting_together_agree_on_one_record() {
    let state = state();
    let (one, two) = (node(), node());
    let (a, b) = tokio::join!(check_or_create(&*state, &one), check_or_create(&*state, &two));
    assert_eq!((a, b), (Ok(Joined::Ready), Ok(Joined::Ready)));

    let other = ClusterVersion::new(2, "0023_agent_change", ["addon/docker", "channel/discord"]);
    let state = self::state();
    let (a, b) = tokio::join!(check_or_create(&*state, &one), check_or_create(&*state, &other));
    assert!(a.is_ok() != b.is_ok(), "exactly one of two different nodes wins: {a:?} {b:?}");
}

#[tokio::test]
async fn another_protocol_is_refused_naming_both() {
    let state = state();
    check_or_create(&*state, &node()).await.unwrap();
    let mut other = node();
    other.protocol = 2;
    assert_eq!(
        refused(check_or_create(&*state, &other).await),
        [(codes::PROTOCOL_MISMATCH, "cluster: this node speaks protocol 2, the cluster 1".to_string())]
    );
}

#[tokio::test]
async fn an_older_schema_is_refused_naming_both() {
    let state = state();
    check_or_create(&*state, &node()).await.unwrap();
    let mut old = node();
    old.schema = "0022_rail_arrangement".into();
    assert_eq!(
        refused(check_or_create(&*state, &old).await),
        [(
            codes::SCHEMA_MISMATCH,
            "cluster: this node's schema is 0022_rail_arrangement, the database's 0023_agent_change".to_string()
        )]
    );
}

#[tokio::test]
async fn another_build_is_refused_listing_what_is_missing_and_extra() {
    let state = state();
    check_or_create(&*state, &node()).await.unwrap();
    let other = ClusterVersion::new(1, "0023_agent_change", ["channel/discord", "provider/media"]);
    assert_eq!(
        refused(check_or_create(&*state, &other).await),
        [(
            codes::CAPABILITIES_MISMATCH,
            "cluster: this build differs from the cluster's (missing: addon/docker; extra: provider/media)"
                .to_string()
        )]
    );
}

#[tokio::test]
async fn every_difference_is_named_at_once() {
    let state = state();
    check_or_create(&*state, &node()).await.unwrap();
    let other = ClusterVersion::new(9, "0001_initial", Vec::<String>::new());
    let codes_seen: Vec<_> = refused(check_or_create(&*state, &other).await).into_iter().map(|(c, _)| c).collect();
    assert_eq!(codes_seen, [codes::PROTOCOL_MISMATCH, codes::SCHEMA_MISMATCH, codes::CAPABILITIES_MISMATCH]);
}

#[tokio::test]
async fn a_newer_build_waits_for_the_leader_to_migrate() {
    let state = state();
    check_or_create(&*state, &node()).await.unwrap();
    let mut newer = node();
    newer.schema = "0024_next".into();
    assert_eq!(
        check_or_create(&*state, &newer).await,
        Ok(Joined::SchemaBehind { cluster: "0023_agent_change".into() })
    );

    let waiter = {
        let state = state.clone();
        tokio::spawn(async move { wait_for_schema(&*state, "0024_next", Duration::from_secs(5)).await })
    };
    tokio::task::yield_now().await;
    rewrite_schema(&*state, "0024_next").await.unwrap();
    assert_eq!(waiter.await.unwrap(), Ok(()));

    assert_eq!(check_or_create(&*state, &newer).await, Ok(Joined::Ready));
    let mut old = node();
    old.schema = "0023_agent_change".into();
    assert!(matches!(check_or_create(&*state, &old).await, Err(ClusterError::Refused(_))));
    // Rewriting to the same schema is a no-op, and the rest of the record is kept.
    rewrite_schema(&*state, "0024_next").await.unwrap();
    let stored = state.get(CLUSTER_VERSION_KEY).await.unwrap().unwrap();
    let record: ClusterVersion = serde_json::from_slice(&stored.value).unwrap();
    assert_eq!(record, newer);
}

#[tokio::test(start_paused = true)]
async fn waiting_gives_up_naming_both_schemas() {
    let state = state();
    check_or_create(&*state, &node()).await.unwrap();
    let result = wait_for_schema(&*state, "0024_next", Duration::from_secs(30)).await;
    match result {
        Err(ClusterError::Refused(problems)) => {
            assert_eq!(problems[0].code, codes::SCHEMA_MISMATCH);
            assert_eq!(problems[0].message, "cluster: this node's schema is 0024_next, the database's 0023_agent_change");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[tokio::test]
async fn rewriting_without_a_record_fails() {
    let state = state();
    assert!(matches!(rewrite_schema(&*state, "0024_next").await, Err(ClusterError::Unreadable(_))));
}
