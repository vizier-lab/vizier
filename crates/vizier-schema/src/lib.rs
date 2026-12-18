//! The Fleet bus contract.
//!
//! **Dependency rule:** this crate depends on no other `vizier-*` crate and on no transport,
//! web or CLI crate. The engine (`vizier-core`) and the roles (`vizier-fleet`) depend on it, never
//! the other way round.
//!
//! The contract is three traits ([`Messaging`], [`Leases`], [`SharedState`]) bundled in a
//! [`Bus`] that also says which of them the backend implements.

pub mod conformance;
pub mod contracts;
pub mod testing;
mod bus;
mod capabilities;
mod envelope;
mod error;
mod inprocess;
mod inprocess_leases;
mod leases;
mod messaging;
mod state;
mod subject;
mod version;
mod watch;

pub use bus::{Bus, BusConnection, ConnectionState};
pub use capabilities::{Capabilities, Capability};
pub use envelope::{Envelope, Headers, MAX_PAYLOAD, WIRE_VERSION};
pub use error::BusError;
pub use inprocess::InProcess;
pub use leases::{FencingToken, Lease, LeaseEvent, LeaseWatch, Leases};
pub use messaging::{Delivery, Messaging, SUBSCRIPTION_DEPTH, Subscription, SubscriptionSender, reply};
pub use state::{Revision, SharedState, StateEvent, StateWatch, Versioned};
pub use subject::{
    AGENTS_CMD, CLEANUP_CMD, DREAM_CMD, FILES_CMD, INBOX_EVENTS, INTEGRATION_CHANGED, MAX_SUBJECT_LEN,
    PROCESS_CMD, SKILL_CHANGED, Subject, SubjectPattern,
};
pub use version::FLEET_PROTOCOL;
pub use watch::{Watch, WatchSender};
