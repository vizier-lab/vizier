//! Agent apps: person-owned apps on the rail, driven by an agent the
//! person chooses, each with its own page, data, functions, schedules and conversations.
//!
//! The data shapes ([`manifest`], [`turn`], [`events`], [`limits`]) are in every build, so no
//! shared type changes shape with a flag. Everything that does something is behind `subapp`, and
//! runs only when the host also sets [`crate::runtime::RuntimeOptions::apps`].

pub mod assets;
pub mod events;
pub mod limits;
pub mod manifest;
pub mod turn;

#[cfg(feature = "subapp")]
pub mod access;
#[cfg(feature = "subapp")]
pub mod context;
#[cfg(feature = "subapp")]
pub mod database;
#[cfg(feature = "subapp")]
pub mod files;
#[cfg(feature = "subapp")]
pub mod frame;
#[cfg(feature = "subapp")]
pub mod functions;
#[cfg(feature = "subapp")]
pub mod requirements;
#[cfg(feature = "subapp")]
pub mod schedules;
#[cfg(feature = "subapp")]
mod service;
#[cfg(feature = "subapp")]
pub mod source;
#[cfg(feature = "subapp")]
pub mod stage_tools;
#[cfg(feature = "subapp")]
pub mod staged;
#[cfg(feature = "subapp")]
pub mod tools;

#[cfg(feature = "subapp")]
pub use service::*;
pub use turn::AppTurnContext;

use std::sync::Arc;

use crate::{dependencies::VizierDependencies, schema::VizierSession};

/// Whether this host offers apps: the build carries them and the host turned them on. Shared
/// code asks this before it reads anything of apps, whose tables exist only on SQLite builds
/// that carry them.
pub fn enabled(deps: &VizierDependencies) -> bool {
    #[cfg(feature = "subapp")]
    {
        deps.apps.is_some()
    }
    #[cfg(not(feature = "subapp"))]
    {
        let _ = deps;
        false
    }
}

/// Start the apps' schedules that came due; the scheduler calls this once a minute.
pub(crate) async fn tick(deps: &VizierDependencies, now: crate::time::Timestamp) {
    #[cfg(feature = "subapp")]
    schedules::tick(deps, now).await;
    #[cfg(not(feature = "subapp"))]
    let _ = (deps, now);
}

/// Run one call of an app function that no turn makes, with the driver's running instance;
/// refused where apps are off or the driver isn't running.
pub(crate) async fn run_function(
    deps: &VizierDependencies,
    agent: Option<Arc<crate::agents::agent::VizierAgent>>,
    call: crate::schema::AppCall,
) -> crate::schema::AppCallOutcome {
    let refused = |reason: &str| crate::schema::AppCallOutcome::Refused {
        status: "unavailable".into(),
        reason: reason.into(),
    };
    #[cfg(feature = "subapp")]
    {
        let _ = deps;
        match agent {
            Some(agent) => functions::call_in_host(agent, call).await,
            None => refused("the driver isn't running"),
        }
    }
    #[cfg(not(feature = "subapp"))]
    {
        let _ = (deps, agent, call);
        refused("apps are off")
    }
}

/// The apps `agent_id` drives, read before it is deleted; empty where apps are off.
pub async fn driven_by(deps: &VizierDependencies, agent_id: &str) -> Vec<crate::storage::app::AppRecord> {
    #[cfg(feature = "subapp")]
    if deps.apps.is_some() {
        use crate::storage::app::AppStorage;
        return deps
            .storage
            .list_apps_for_driver(agent_id)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(agent_id, "could not list the agent's apps: {e}");
                vec![]
            });
    }
    let _ = (deps, agent_id);
    vec![]
}

/// The agent that drove `apps` was deleted: their open views and their owners are told.
pub async fn driver_lost(
    deps: &VizierDependencies,
    apps: Vec<crate::storage::app::AppRecord>,
    agent_id: &str,
    agent_name: &str,
) {
    for app in apps {
        #[cfg(feature = "subapp")]
        if let Some(service) = &deps.apps {
            service.publish_to_owner(
                &app.owner_user_id,
                events::AppEvent::DriverChanged {
                    app_id: app.id.clone(),
                    driver: None,
                },
            );
        }
        deps.notifications
            .app_driver_lost(
                &app.id,
                &app.name,
                &app.owner_user_id,
                agent_id,
                agent_name,
                crate::time::now(),
            )
            .await;
    }
}

/// The app a turn in `session` works on, or `None`: always `None` without the `subapp` feature
/// or when the host did not turn apps on.
pub async fn turn_context(
    deps: &VizierDependencies,
    session: &VizierSession,
) -> Option<Arc<AppTurnContext>> {
    #[cfg(feature = "subapp")]
    {
        context::for_turn(deps, session).await
    }
    #[cfg(not(feature = "subapp"))]
    {
        let _ = (deps, session);
        None
    }
}
