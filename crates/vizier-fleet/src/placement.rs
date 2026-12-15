//! Which worker should hold each agent.
//!
//! The control leader writes the desired owner of every agent to `placement.agent.{id}`; the
//! worker named there competes for `lease.agent.{id}`, and the lease holder is the actual owner.
//! The two differ only while an agent moves. Only the leader writes placement, and every write
//! raises the record's epoch, so a worker can tell a stale record from a newer one.
//!
//! [`plan`] is the whole decision, kept free of the bus so it can be tested as a table: new and
//! orphaned agents go to the least-loaded live worker, a worker that joined is given agents one
//! at a time (idle agents first, so no turn is held up by a move) until loads differ by at most
//! one, nothing moves on load alone, and a draining worker's agents move away.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use vizier_core::server_role::ServerRole;
use vizier_schema::{BusError, SharedState, Subject};

use crate::nodes::NodeRecord;

/// The shared-state prefix every placement record lives under.
pub const PLACEMENT_PREFIX: &str = "placement.agent.";

/// Why an agent has no owner when no worker is alive.
pub const NO_WORKER: &str = "no worker";

/// The shared-state key of an agent's placement record.
pub fn placement_key(agent_id: &str) -> String {
    format!("{PLACEMENT_PREFIX}{}", Subject::encode_token(agent_id))
}

/// The agent a placement key is about, or `None` for a key that is not one.
pub fn agent_of_key(key: &str) -> Option<String> {
    let token = key.strip_prefix(PLACEMENT_PREFIX)?;
    Subject::decode_token(token).ok()
}

/// The lease whose holder owns `agent_id`; its token fences the agent's writes.
pub fn agent_lease(agent_id: &str) -> String {
    format!("lease.agent.{}", Subject::encode_token(agent_id))
}

/// One agent's desired owner, as JSON under [`placement_key`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacementRecord {
    /// The worker that should hold the agent; `None` while it cannot be placed.
    pub node: Option<String>,
    /// Raised on every change, so an older record is recognisable and ignored.
    pub epoch: u64,
    /// Why the agent has no worker, such as [`NO_WORKER`].
    #[serde(default)]
    pub unplaceable: Option<String>,
}

impl PlacementRecord {
    pub fn assigned(node: impl Into<String>, epoch: u64) -> Self {
        Self { node: Some(node.into()), epoch, unplaceable: None }
    }

    pub fn unplaceable(reason: impl Into<String>, epoch: u64) -> Self {
        Self { node: None, epoch, unplaceable: Some(reason.into()) }
    }

    pub fn is_on(&self, node: &str) -> bool {
        self.node.as_deref() == Some(node)
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice(bytes).ok()
    }

    pub fn encode(&self) -> Vec<u8> {
        // A struct of strings and integers always serializes.
        serde_json::to_vec(self).unwrap_or_default()
    }
}

/// The agent's placement record, if one was written and is readable.
pub async fn read(state: &dyn SharedState, agent_id: &str) -> Result<Option<PlacementRecord>, BusError> {
    Ok(state.get(&placement_key(agent_id)).await?.and_then(|v| PlacementRecord::decode(&v.value)))
}

/// What one look over placement decided.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Plan {
    /// Records to write, by agent id.
    pub writes: Vec<(String, PlacementRecord)>,
    /// Records of agents that are no longer stored.
    pub deletes: Vec<String>,
    /// Whether the live workers' loads differ by at most one once the writes are done.
    pub balanced: bool,
}

/// Whether `node` runs the worker role, by its heartbeat.
pub fn is_worker(node: &NodeRecord) -> bool {
    node.roles.iter().any(|role| role == ServerRole::Worker.as_str())
}

/// What [`plan`] is told beyond the records and the nodes.
#[derive(Debug, Clone, Copy, Default)]
pub struct PlanInput<'a> {
    /// Set only after a worker joined; without it no placed agent moves while its worker is
    /// alive, whatever the loads.
    pub rebalance: bool,
    /// Agents running a turn now, as far as the leader knows: a rebalance moves the others first.
    pub busy: Option<&'a BTreeSet<String>>,
    /// The epoch of an agent's first record: the leader's lease token, so a record written after
    /// the bus lost every record still reads as newer than any a worker remembers.
    pub first_epoch: u64,
}

/// Decide placement for `agents` (every stored agent), given the records written so far and the
/// live nodes.
///
/// A worker's load is the number of agents placed on it, then the turns its heartbeat reports
/// running, then its id: placement counts are exact the moment they are written, while a
/// heartbeat is up to one interval old. A draining worker takes nothing, and what it holds is
/// placed elsewhere.
pub fn plan(
    agents: &[String],
    current: &BTreeMap<String, PlacementRecord>,
    nodes: &[NodeRecord],
    input: PlanInput<'_>,
) -> Plan {
    let rebalance = input.rebalance;
    let first_epoch = input.first_epoch.max(1);
    let stored: BTreeSet<&String> = agents.iter().collect();
    let workers: BTreeMap<&str, u32> = nodes
        .iter()
        .filter(|node| is_worker(node) && !node.draining)
        .map(|node| (node.node_id.as_str(), node.load.running_turns))
        .collect();
    let mut placed: BTreeMap<&str, Vec<&String>> = workers.keys().map(|node| (*node, vec![])).collect();
    let mut plan = Plan {
        deletes: current.keys().filter(|id| !stored.contains(id)).cloned().collect(),
        ..Default::default()
    };

    let mut homeless = vec![];
    for agent in &stored {
        match current.get(*agent).and_then(|record| record.node.as_deref()) {
            Some(node) if workers.contains_key(node) => {
                if let Some(list) = placed.get_mut(node) {
                    list.push(agent);
                }
            }
            _ => homeless.push(*agent),
        }
    }

    fn least_loaded<'a>(placed: &BTreeMap<&'a str, Vec<&String>>, workers: &BTreeMap<&str, u32>) -> Option<&'a str> {
        placed
            .iter()
            .min_by_key(|(node, agents)| (agents.len(), workers.get(*node).copied().unwrap_or(0), **node))
            .map(|(node, _)| *node)
    }
    let next_epoch = |agent: &str| current.get(agent).map_or(first_epoch, |record| record.epoch + 1);

    for agent in homeless {
        match least_loaded(&placed, &workers) {
            Some(node) => {
                plan.writes.push((agent.clone(), PlacementRecord::assigned(node, next_epoch(agent))));
                if let Some(list) = placed.get_mut(node) {
                    list.push(agent);
                }
            }
            None => {
                let already = current
                    .get(agent)
                    .is_some_and(|record| record.node.is_none() && record.unplaceable.as_deref() == Some(NO_WORKER));
                if !already {
                    plan.writes.push((agent.clone(), PlacementRecord::unplaceable(NO_WORKER, next_epoch(agent))));
                }
            }
        }
    }

    let spread = |placed: &BTreeMap<&str, Vec<&String>>| {
        let loads = placed.values().map(Vec::len);
        loads.clone().max().unwrap_or(0) - loads.min().unwrap_or(0)
    };
    // One move per look: the moved agent changes hands (release, lease, take) before the next.
    if rebalance && spread(&placed) > 1 {
        let from = placed
            .iter()
            .max_by_key(|(node, agents)| (agents.len(), std::cmp::Reverse(**node)))
            .map(|(node, _)| *node);
        let to = least_loaded(&placed, &workers);
        fn idle_first<'a>(agents: &mut Vec<&'a String>, busy: Option<&BTreeSet<String>>) -> Option<&'a String> {
            match agents.iter().rposition(|agent| !busy.is_some_and(|busy| busy.contains(*agent))) {
                Some(at) => Some(agents.remove(at)),
                None => agents.pop(),
            }
        }
        if let (Some(from), Some(to)) = (from, to)
            && let Some(agent) = placed.get_mut(from).and_then(|agents| idle_first(agents, input.busy))
        {
            plan.writes.push((agent.clone(), PlacementRecord::assigned(to, next_epoch(agent))));
            if let Some(list) = placed.get_mut(to) {
                list.push(agent);
            }
        }
    }
    plan.balanced = spread(&placed) <= 1;
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nodes::NodeLoad;

    fn worker(id: &str, running_turns: u32) -> NodeRecord {
        let mut node = NodeRecord::new(id, vec!["worker".into()], "", vec![], "0");
        node.load = NodeLoad { running_turns, held_agents: 0 };
        node
    }

    fn input(rebalance: bool) -> PlanInput<'static> {
        PlanInput { rebalance, busy: None, first_epoch: 1 }
    }

    fn ids(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    fn on(pairs: &[(&str, &str, u64)]) -> BTreeMap<String, PlacementRecord> {
        pairs.iter().map(|(a, n, e)| (a.to_string(), PlacementRecord::assigned(*n, *e))).collect()
    }

    fn targets(plan: &Plan) -> Vec<(String, Option<String>)> {
        plan.writes.iter().map(|(a, r)| (a.clone(), r.node.clone())).collect()
    }

    #[test]
    fn a_new_agent_goes_to_the_worker_with_fewest_agents_then_fewest_turns() {
        let nodes = [worker("w1", 0), worker("w2", 4)];
        let plan = plan(&ids(&["a", "b", "c"]), &on(&[("a", "w1", 1)]), &nodes, input(false));
        assert_eq!(targets(&plan), [("b".into(), Some("w2".into())), ("c".into(), Some("w1".into()))]);
        assert!(plan.writes.iter().all(|(_, r)| r.epoch == 1));
    }

    #[test]
    fn with_no_worker_an_agent_is_unplaceable_once() {
        let control = NodeRecord::new("c1", vec!["control".into()], "", vec![], "0");
        let first = plan(&ids(&["a"]), &BTreeMap::new(), std::slice::from_ref(&control), input(false));
        assert_eq!(first.writes, [("a".into(), PlacementRecord::unplaceable(NO_WORKER, 1))]);
        let current: BTreeMap<_, _> = first.writes.into_iter().collect();
        assert!(plan(&ids(&["a"]), &current, &[control], input(false)).writes.is_empty());
    }

    #[test]
    fn an_orphan_moves_and_a_deleted_agent_loses_its_record() {
        let plan = plan(&ids(&["a"]), &on(&[("a", "gone", 3), ("old", "w1", 1)]), &[worker("w1", 0)], input(false));
        assert_eq!(plan.writes, [("a".into(), PlacementRecord::assigned("w1", 4))]);
        assert_eq!(plan.deletes, ["old"]);
    }

    #[test]
    fn nothing_moves_on_load_alone() {
        let current = on(&[("a", "w1", 1), ("b", "w1", 1), ("c", "w1", 1)]);
        let plan = plan(&ids(&["a", "b", "c"]), &current, &[worker("w1", 9), worker("w2", 0)], input(false));
        assert!(plan.writes.is_empty());
        assert!(!plan.balanced);
    }

    #[test]
    fn a_rebalance_moves_one_agent_per_look_until_balanced() {
        let agents = ids(&["a", "b", "c", "d"]);
        let nodes = [worker("w1", 0), worker("w2", 0)];
        let mut current = on(&[("a", "w1", 1), ("b", "w1", 1), ("c", "w1", 1), ("d", "w1", 1)]);
        let mut moves = 0;
        loop {
            let plan = plan(&agents, &current, &nodes, input(true));
            assert!(plan.writes.len() <= 1);
            moves += plan.writes.len();
            current.extend(plan.writes);
            if plan.balanced {
                break;
            }
        }
        assert_eq!(moves, 2);
        let on_w2 = current.values().filter(|r| r.is_on("w2")).count();
        assert_eq!(on_w2, 2);
    }

    #[test]
    fn a_rebalance_moves_idle_agents_before_busy_ones() {
        let agents = ids(&["a", "b", "c", "d"]);
        let nodes = [worker("w1", 2), worker("w2", 0)];
        let current = on(&[("a", "w1", 1), ("b", "w1", 1), ("c", "w1", 1), ("d", "w1", 1)]);
        let busy: BTreeSet<String> = ["c", "d"].iter().map(|s| s.to_string()).collect();
        let first = plan(&agents, &current, &nodes, PlanInput { rebalance: true, busy: Some(&busy), first_epoch: 1 });
        assert_eq!(targets(&first), [("b".into(), Some("w2".into()))]);

        let all_busy: BTreeSet<String> = agents.iter().cloned().collect();
        let second = plan(&agents, &current, &nodes, PlanInput { rebalance: true, busy: Some(&all_busy), first_epoch: 1 });
        assert_eq!(second.writes.len(), 1, "a busy agent still moves when no idle one is left");

        let still = plan(&agents, &current, &nodes, PlanInput { rebalance: false, busy: Some(&busy), first_epoch: 1 });
        assert!(still.writes.is_empty(), "nothing moves on load alone");
    }

    #[test]
    fn a_draining_worker_takes_nothing_and_its_agents_move() {
        let mut leaving = worker("w1", 0);
        leaving.draining = true;
        let current = on(&[("a", "w1", 4)]);
        let plan = plan(&ids(&["a", "b"]), &current, &[leaving, worker("w2", 5)], input(false));
        assert_eq!(
            plan.writes,
            [("a".into(), PlacementRecord::assigned("w2", 5)), ("b".into(), PlacementRecord::assigned("w2", 1))]
        );
    }

    #[test]
    fn a_first_record_starts_at_the_leaders_token() {
        let input = PlanInput { first_epoch: 1_765_000_000_000_000, ..input(false) };
        let plan = plan(&ids(&["a"]), &on(&[("b", "w1", 3)]), &[worker("w1", 0)], input);
        assert_eq!(plan.writes, [("a".into(), PlacementRecord::assigned("w1", 1_765_000_000_000_000))]);
    }

    #[test]
    fn keys_round_trip_an_id_with_dots() {
        assert_eq!(agent_of_key(&placement_key("a.b")).as_deref(), Some("a.b"));
        assert_eq!(agent_of_key("node.w1"), None);
    }
}
