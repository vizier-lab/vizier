//! The control role alone, with workers that exist only as heartbeats: what it decides is read
//! back from the placement records it writes.

#[path = "common/cluster.rs"]
mod cluster;

use std::time::Duration;

use cluster::{eventually, node_of, placed, scripted_worker, store_agent};
use vizier_fleet::placement::NO_WORKER;
use vizier_fleet::testing::Harness;

#[tokio::test]
async fn a_new_agent_goes_to_the_least_loaded_worker() {
    let harness = Harness::new().await.expect("harness");
    let _busy = scripted_worker(&harness, "w-busy", 7);
    let _idle = scripted_worker(&harness, "w-idle", 0);
    let control = harness.start_control("c1").await.expect("control");
    eventually("control to lead", || async { control.is_leader().then_some(()) }).await;

    store_agent(&harness, "alpha").await;
    let first = eventually("alpha to be placed", || node_of(&harness, "alpha")).await;
    assert_eq!(first, "w-idle", "equal agent counts: the worker running fewer turns wins");

    // Now each worker would hold one agent if the next goes to the busy one.
    store_agent(&harness, "beta").await;
    let second = eventually("beta to be placed", || node_of(&harness, "beta")).await;
    assert_eq!(second, "w-busy", "fewer placed agents wins before running turns");

    control.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn with_no_worker_an_agent_is_marked_unplaceable() {
    let harness = Harness::new().await.expect("harness");
    store_agent(&harness, "alpha").await;
    let control = harness.start_control("c1").await.expect("control");

    let record = eventually("alpha's record", || placed(&harness, "alpha")).await;
    assert_eq!(record.node, None);
    assert_eq!(record.unplaceable.as_deref(), Some(NO_WORKER));

    // A worker arriving takes it.
    let _w = scripted_worker(&harness, "w1", 0);
    let node = eventually("alpha to be placed", || node_of(&harness, "alpha")).await;
    assert_eq!(node, "w1");
    control.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn a_leaving_worker_has_its_agents_reassigned() {
    let harness = Harness::new().await.expect("harness");
    let w1 = scripted_worker(&harness, "w1", 0);
    let _w2 = scripted_worker(&harness, "w2", 0);
    for agent in ["a", "b"] {
        store_agent(&harness, agent).await;
    }
    let control = harness.start_control("c1").await.expect("control");
    eventually("both agents placed", || async {
        (node_of(&harness, "a").await.is_some() && node_of(&harness, "b").await.is_some()).then_some(())
    })
    .await;
    let on_w1 = if node_of(&harness, "a").await.as_deref() == Some("w1") { "a" } else { "b" };
    let epoch = placed(&harness, on_w1).await.expect("placed").epoch;

    // A crash: the heartbeat stops being renewed and runs out.
    drop(w1);
    let record = eventually("the orphan to move", || async {
        placed(&harness, on_w1).await.filter(|record| record.is_on("w2"))
    })
    .await;
    assert!(record.epoch > epoch, "a move raises the epoch");
    control.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn a_joining_worker_is_given_agents_until_balanced_but_load_alone_moves_nothing() {
    let harness = Harness::new().await.expect("harness");
    let w1 = scripted_worker(&harness, "w1", 0);
    let agents = ["a", "b", "c", "d"];
    for agent in agents {
        store_agent(&harness, agent).await;
    }
    let control = harness.start_control("c1").await.expect("control");
    eventually("every agent on w1", || async {
        for agent in agents {
            if node_of(&harness, agent).await.as_deref() != Some("w1") {
                return None;
            }
        }
        Some(())
    })
    .await;

    // A busier w1 is not a reason to move anything while no worker joined.
    w1.set_load(vizier_fleet::NodeLoad { running_turns: 50, held_agents: 4 });
    tokio::time::sleep(Duration::from_millis(800)).await;
    for agent in agents {
        assert_eq!(node_of(&harness, agent).await.as_deref(), Some("w1"), "{agent} moved on load alone");
    }

    let _w2 = scripted_worker(&harness, "w2", 0);
    eventually("two agents on each worker", || async {
        let mut on_w2 = 0;
        for agent in agents {
            if node_of(&harness, agent).await.as_deref() == Some("w2") {
                on_w2 += 1;
            }
        }
        (on_w2 == 2).then_some(())
    })
    .await;
    // And it stops there.
    tokio::time::sleep(Duration::from_millis(800)).await;
    let mut on_w2 = 0;
    for agent in agents {
        if node_of(&harness, agent).await.as_deref() == Some("w2") {
            on_w2 += 1;
        }
    }
    assert_eq!(on_w2, 2);
    control.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn a_standby_takes_over_when_the_leader_stops() {
    let harness = Harness::new().await.expect("harness");
    let first = harness.start_control("c1").await.expect("first control");
    eventually("c1 to lead", || async { first.is_leader().then_some(()) }).await;
    let second = harness.start_control("c2").await.expect("second control");
    // A loaded machine can starve c1's renewals until c2 rightly takes over, so check the
    // invariant itself rather than which node leads.
    for _ in 0..30 {
        assert!(!(first.is_leader() && second.is_leader()), "one leader at a time");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    first.shutdown().await.expect("shutdown");
    eventually("c2 to lead", || async { second.is_leader().then_some(()) }).await;
    second.shutdown().await.expect("shutdown");
}

async fn leads(control: &vizier_fleet::Control) -> Option<()> {
    control.is_leader().then_some(())
}

async fn stops_leading(control: &vizier_fleet::Control) -> Option<()> {
    (!control.is_leader()).then_some(())
}

/// Start a control node whose lease calls go through `leases`.
async fn control_with_leases(
    harness: &Harness,
    backend: &vizier_schema::InProcess,
    leases: std::sync::Arc<cluster::FailingRenews>,
    node: &str,
) -> vizier_fleet::Control {
    vizier_fleet::Control::start_with(
        cluster::bus_with_leases(backend, leases),
        harness.node_config(node).expect("config"),
        node,
        harness.node_options(),
    )
    .await
    .expect("control")
}

#[tokio::test]
async fn a_leader_that_cannot_renew_stops_before_its_lease_runs_out_and_the_standby_leads_after() {
    let backend = vizier_schema::InProcess::new();
    let harness = Harness::with_bus(backend.bus()).await.expect("harness");
    let leases_a = cluster::FailingRenews::new(backend.clone());
    let a = control_with_leases(&harness, &backend, leases_a.clone(), "c1").await;
    cluster::eventually("c1 to lead", || leads(&a)).await;
    let b = harness.start_control("c2").await.expect("c2");

    leases_a.fail(true);
    cluster::eventually("c1 to stop leading", || stops_leading(&a)).await;
    // The lease is still c1's when it stops: nobody leads in between, never two at once.
    assert!(!b.is_leader(), "the standby must wait for the lease to expire");
    let taken = vizier_schema::Leases::acquire(&backend, vizier_fleet::LEADER_LEASE, Duration::from_secs(1)).await;
    assert!(
        matches!(taken, Err(vizier_schema::BusError::LeaseHeld)),
        "c1 stopped before its lease expired: {taken:?}"
    );

    cluster::eventually("c2 to lead", || leads(&b)).await;
    assert!(!a.is_leader());
    a.shutdown().await.expect("shutdown");
    b.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn the_old_leaders_late_write_to_a_running_task_is_refused() {
    use vizier_core::schema::TaskRunState;
    use vizier_core::storage::task_run::TaskRunStorage;

    let backend = vizier_schema::InProcess::new();
    let harness = Harness::with_bus(backend.bus()).await.expect("harness");
    let leases_a = cluster::FailingRenews::new(backend.clone());
    let a = control_with_leases(&harness, &backend, leases_a.clone(), "c1").await;
    cluster::eventually("c1 to lead", || leads(&a)).await;
    let storage = a.runtime().deps().storage.clone();
    let run = storage
        .open_task_run("alpha".into(), "daily".into(), vizier_core::time::now(), "session".into())
        .await
        .expect("the leader opens a run");

    // c1 is cut off; c2 takes over and claims control under a newer token.
    leases_a.fail(true);
    let b = harness.start_control("c2").await.expect("c2");
    cluster::eventually("c2 to lead", || leads(&b)).await;

    let late = storage.close_task_run(run, TaskRunState::Answered, vizier_core::time::now()).await;
    assert!(late.is_err(), "a write under the old claim must be refused: {late:?}");
    a.shutdown().await.expect("shutdown");
    b.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn the_cluster_view_names_the_nodes_the_leader_and_an_unplaceable_agent() {
    let harness = Harness::new().await.expect("harness");
    store_agent(&harness, "alpha").await;
    let control = harness.start_control("c1").await.expect("control");
    let watch = vizier_fleet::ClusterWatch::start(harness.bus.state.clone(), std::sync::Arc::new(harness.storage.clone()))
        .await
        .expect("watch");
    let view = eventually("the view to show the leader and the agent", || async {
        let view = watch.view().await;
        let ready = view.leader.as_deref() == Some("c1")
            && view.nodes.iter().any(|n| n.node_id == "c1")
            && view.agents.iter().any(|a| a.unplaceable.is_some());
        ready.then_some(view)
    })
    .await;
    let alpha = view.agents.iter().find(|a| a.agent_id == "alpha").expect("alpha listed");
    assert_eq!(alpha.node, None);
    assert_eq!(alpha.unplaceable.as_deref(), Some(NO_WORKER));
    control.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn the_cluster_view_dates_only_a_networked_bus() {
    use vizier_schema::{BusConnection, ConnectionState};

    let harness = Harness::new().await.expect("harness");
    let (state, storage) = (&harness.bus.state, &harness.storage);
    let line = |kind: &'static str, bus: vizier_schema::Bus| async move {
        vizier_fleet::ClusterWatch::start(state.clone(), std::sync::Arc::new(storage.clone()))
            .await
            .expect("watch")
            .with_bus(kind, bus)
            .view()
            .await
            .bus
            .expect("bus line")
    };

    let local = line("vizier (local)", harness.bus.clone()).await;
    assert_eq!((local.state.as_str(), local.since), ("connected", None));

    let (_tx, rx) = tokio::sync::watch::channel(BusConnection::now(ConnectionState::Connected));
    let remote = line("vizier", harness.bus.clone().with_connection(rx)).await;
    assert_eq!(remote.state, "connected");
    assert!(remote.since.is_some());
}

#[tokio::test]
async fn a_one_shot_task_due_across_failovers_runs_exactly_once() {
    use vizier_core::schema::{Requester, Task, TaskSchedule};
    use vizier_core::storage::task::TaskStorage;
    use vizier_core::storage::task_run::TaskRunStorage;

    let backend = vizier_schema::InProcess::new();
    let harness = Harness::with_bus(backend.bus()).await.expect("harness");
    store_agent(&harness, "alpha").await;
    let now = vizier_core::time::now();
    harness
        .storage
        .save_task(Task {
            slug: "once".into(),
            requester: Requester::Agent("alpha".into()),
            agent_id: "alpha".into(),
            title: "Once".into(),
            instruction: "run once".into(),
            is_active: true,
            schedule: TaskSchedule::OneTimeTask(now),
            last_executed_at: None,
            timestamp: now,
        })
        .await
        .expect("task saved");
    let runs = || async {
        harness.storage.list_task_runs("alpha".into(), "once".into(), None, None, 10).await.expect("runs").len()
    };

    // The first leader fires the due task as soon as it leads.
    let leases_a = cluster::FailingRenews::new(backend.clone());
    let a = control_with_leases(&harness, &backend, leases_a.clone(), "c1").await;
    eventually("c1 to lead", || leads(&a)).await;
    eventually("the task to run", || async { (runs().await == 1).then_some(()) }).await;

    // Three failovers, each new leader ticking at once: none of them runs it again.
    let b = harness.start_control("c2").await.expect("c2");
    leases_a.fail(true);
    eventually("c2 to lead", || leads(&b)).await;
    let c = harness.start_control("c3").await.expect("c3");
    b.shutdown().await.expect("c2 leaves");
    eventually("c3 to lead", || leads(&c)).await;
    let d = harness.start_control("c4").await.expect("c4");
    c.shutdown().await.expect("c3 leaves");
    eventually("c4 to lead", || leads(&d)).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(runs().await, 1, "a one-shot task runs once, whoever leads");

    a.shutdown().await.expect("shutdown");
    d.shutdown().await.expect("shutdown");
}
