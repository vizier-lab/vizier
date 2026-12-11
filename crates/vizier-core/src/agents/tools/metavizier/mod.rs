//! The Metavizier addon's tools. They decide nothing about access: each one asks
//! [`crate::metavizier::acting`] who it is for and calls the service a person's own click calls.

mod agents;

pub use agents::{CreateAgent, ListOptions};
