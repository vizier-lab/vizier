//! The cluster record: what every node of one cluster must agree on.
//!
//! The first node to start writes it; every later node compares itself with it and refuses to
//! join on any difference, naming both sides. Nodes must match exactly: a rolling upgrade that
//! changes the protocol or the build stops the old nodes first. The schema is the one field that
//! moves while the cluster runs: the leader migrates the database and then rewrites it, and a
//! node of the newer build waits for that before serving.

use std::collections::BTreeSet;
use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use vizier_schema::{BusError, SharedState, StateEvent, Versioned};

use crate::validate::{ConfigProblem, codes};

/// Where the record lives in shared state. It has no expiry: it outlives every node.
pub const CLUSTER_VERSION_KEY: &str = "cluster.version";

/// How many times a compare-and-swap is retried when other nodes keep writing in between.
const CAS_ATTEMPTS: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClusterVersion {
    /// `vizier_schema::FLEET_PROTOCOL` of the build.
    pub protocol: u32,
    /// The newest database migration, e.g. `0023_agent_change`.
    pub schema: String,
    /// The build's capability names, sorted and without duplicates.
    pub capabilities: Vec<String>,
}

impl ClusterVersion {
    /// Capabilities are normalised so two builds with the same set compare equal.
    pub fn new(
        protocol: u32,
        schema: impl Into<String>,
        capabilities: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        let capabilities: BTreeSet<String> = capabilities.into_iter().map(Into::into).collect();
        Self { protocol, schema: schema.into(), capabilities: capabilities.into_iter().collect() }
    }
}

/// How a node stands against the cluster record once protocol and build agree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Joined {
    /// The record matches this node (or this node just created it).
    Ready,
    /// The cluster's schema is older than this node's: the leader migrates and calls
    /// [`rewrite_schema`]; any other node calls [`wait_for_schema`] before serving.
    SchemaBehind { cluster: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClusterError {
    /// The node does not belong in this cluster; every difference is listed.
    Refused(Vec<ConfigProblem>),
    Bus(BusError),
    /// The record exists but cannot be read, or vanished while it was being rewritten.
    Unreadable(String),
}

impl fmt::Display for ClusterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(problems) => {
                let lines: Vec<&str> = problems.iter().map(|p| p.message.as_str()).collect();
                f.write_str(&lines.join("; "))
            }
            Self::Bus(e) => write!(f, "cluster: {e}"),
            Self::Unreadable(why) => write!(f, "cluster: {why}"),
        }
    }
}

impl std::error::Error for ClusterError {}

impl From<BusError> for ClusterError {
    fn from(e: BusError) -> Self {
        Self::Bus(e)
    }
}

/// Create the record if no node has, otherwise compare `mine` with it.
pub async fn check_or_create(
    state: &dyn SharedState,
    mine: &ClusterVersion,
) -> Result<Joined, ClusterError> {
    for _ in 0..CAS_ATTEMPTS {
        if let Some(stored) = state.get(CLUSTER_VERSION_KEY).await? {
            return compare(mine, &decode(&stored)?);
        }
        match state.cas(CLUSTER_VERSION_KEY, None, encode(mine)?).await {
            Ok(_) => {
                tracing::info!(protocol = mine.protocol, schema = %mine.schema, "created the cluster record");
                return Ok(Joined::Ready);
            }
            // Another node created it between the read and the write: compare with theirs.
            Err(BusError::Conflict) => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(ClusterError::Bus(BusError::Conflict))
}

/// Record that the database now stands at `schema`. Called by the leader after it migrated.
pub async fn rewrite_schema(state: &dyn SharedState, schema: &str) -> Result<(), ClusterError> {
    for _ in 0..CAS_ATTEMPTS {
        let stored = state
            .get(CLUSTER_VERSION_KEY)
            .await?
            .ok_or_else(|| ClusterError::Unreadable("the cluster record is missing".into()))?;
        let mut record = decode(&stored)?;
        if record.schema == schema {
            return Ok(());
        }
        record.schema = schema.to_string();
        match state.cas(CLUSTER_VERSION_KEY, Some(stored.revision), encode(&record)?).await {
            Ok(_) => {
                tracing::info!(schema, "rewrote the cluster schema");
                return Ok(());
            }
            Err(BusError::Conflict) => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(ClusterError::Bus(BusError::Conflict))
}

/// Wait until the record's schema is `schema`, for a node of a newer build while the leader
/// migrates. Refused with `schema_mismatch` if it is not there within `timeout`.
pub async fn wait_for_schema(
    state: &dyn SharedState,
    schema: &str,
    timeout: Duration,
) -> Result<(), ClusterError> {
    // Watch before reading, so a rewrite between the two is not missed.
    let mut watch = state.watch(CLUSTER_VERSION_KEY).await?;
    let mut seen = match state.get(CLUSTER_VERSION_KEY).await? {
        Some(stored) => decode(&stored)?.schema,
        None => String::new(),
    };
    let wait = async {
        while seen != schema {
            match watch.recv().await {
                Some(StateEvent::Put { key, value }) if key == CLUSTER_VERSION_KEY => {
                    seen = decode(&value)?.schema;
                }
                Some(_) => {}
                None => return Err(ClusterError::Bus(BusError::Closed)),
            }
        }
        Ok(())
    };
    match tokio::time::timeout(timeout, wait).await {
        Ok(done) => done,
        Err(_) => {
            let theirs = match state.get(CLUSTER_VERSION_KEY).await? {
                Some(stored) => decode(&stored)?.schema,
                None => "unset".into(),
            };
            Err(ClusterError::Refused(vec![schema_mismatch(schema, &theirs)]))
        }
    }
}

fn compare(mine: &ClusterVersion, theirs: &ClusterVersion) -> Result<Joined, ClusterError> {
    let mut problems = Vec::new();
    if mine.protocol != theirs.protocol {
        problems.push(ConfigProblem::new(
            codes::PROTOCOL_MISMATCH,
            format!("cluster: this node speaks protocol {}, the cluster {}", mine.protocol, theirs.protocol),
        ));
    }
    let behind = match schema_order(&mine.schema, &theirs.schema) {
        std::cmp::Ordering::Equal => false,
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => {
            problems.push(schema_mismatch(&mine.schema, &theirs.schema));
            false
        }
    };
    let mine_caps: BTreeSet<&str> = mine.capabilities.iter().map(String::as_str).collect();
    let theirs_caps: BTreeSet<&str> = theirs.capabilities.iter().map(String::as_str).collect();
    if mine_caps != theirs_caps {
        let missing: Vec<&str> = theirs_caps.difference(&mine_caps).copied().collect();
        let extra: Vec<&str> = mine_caps.difference(&theirs_caps).copied().collect();
        problems.push(ConfigProblem::new(
            codes::CAPABILITIES_MISMATCH,
            format!(
                "cluster: this build differs from the cluster's (missing: {}; extra: {})",
                list(&missing),
                list(&extra)
            ),
        ));
    }
    if !problems.is_empty() {
        return Err(ClusterError::Refused(problems));
    }
    Ok(if behind { Joined::SchemaBehind { cluster: theirs.schema.clone() } } else { Joined::Ready })
}

fn schema_mismatch(mine: &str, theirs: &str) -> ConfigProblem {
    ConfigProblem::new(
        codes::SCHEMA_MISMATCH,
        format!("cluster: this node's schema is {mine}, the database's {theirs}"),
    )
}

/// Migration names start with their number (`0023_agent_change`), so order by it; two names
/// with the same number but different text are different schemas and order as text.
fn schema_order(a: &str, b: &str) -> std::cmp::Ordering {
    let number = |s: &str| -> u64 {
        s.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)
    };
    number(a).cmp(&number(b)).then_with(|| a.cmp(b))
}

fn list(names: &[&str]) -> String {
    if names.is_empty() { "none".into() } else { names.join(", ") }
}

fn encode(record: &ClusterVersion) -> Result<Vec<u8>, ClusterError> {
    serde_json::to_vec(record).map_err(|e| ClusterError::Unreadable(format!("cannot encode the cluster record ({e})")))
}

fn decode(stored: &Versioned) -> Result<ClusterVersion, ClusterError> {
    serde_json::from_slice(&stored.value)
        .map_err(|e| ClusterError::Unreadable(format!("cannot read the cluster record ({e})")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schemas_order_by_their_migration_number() {
        use std::cmp::Ordering::*;
        assert_eq!(schema_order("0023_agent_change", "0022_rail_arrangement"), Greater);
        assert_eq!(schema_order("0009_subagents", "0010_custom_tools"), Less);
        assert_eq!(schema_order("0023_a", "0023_a"), Equal);
    }
}
