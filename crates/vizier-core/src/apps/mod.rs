//! Agent apps (`specs/071-agent-apps`): person-owned apps on the rail, driven by an agent the
//! person chooses, each with its own page, data, functions, schedules and conversations.
//!
//! The data shapes ([`manifest`], [`turn`], [`events`], [`limits`]) are in every build, so no
//! shared type changes shape with a flag. Everything that does something is behind `subapp`, and
//! runs only when the host also sets [`crate::runtime::RuntimeOptions::apps`] (research D1).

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
pub mod tools;

#[cfg(feature = "subapp")]
pub use service::*;
pub use turn::AppTurnContext;

use std::sync::Arc;

use crate::{dependencies::VizierDependencies, schema::VizierSession};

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
