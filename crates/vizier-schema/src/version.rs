//! The Fleet protocol version nodes of one cluster must agree on.

/// The version of everything nodes exchange beyond one envelope: subjects, message kinds and
/// their payloads, shared-state keys and their records, and lease names.
///
/// Raise it in the same change that alters the shape or meaning of any of those, so a node of
/// the new build refuses to join a cluster of the old one instead of misreading it. Every node
/// of a cluster must speak the same value. [`crate::WIRE_VERSION`] is separate: it versions the
/// envelope itself and is checked on every message.
pub const FLEET_PROTOCOL: u32 = 2;
