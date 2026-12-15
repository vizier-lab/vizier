//! The Metavizier addon's tools. They decide nothing about access: each one asks
//! [`crate::metavizier::acting`] who it is for and calls the service a person's own click calls.

mod agents;
mod deletion;
mod integrations;

pub use agents::{CreateAgent, GetAgent, ListAgents, ListOptions, UpdateAgent};
pub use deletion::{ConfirmDeletion, RequestDeletion};
pub use integrations::{
    AddIntegration, ChangeIntegration, ConnectAgentGlobalServer, ListAgentIntegrations, RemoveIntegration,
};

use crate::{error::VizierError, service::ServiceError};

fn refused(e: ServiceError) -> VizierError {
    VizierError(e.message().to_string())
}
