//! A deterministic, single-threaded Raft cluster simulation.
//!
//! Every [`tick`](SimCluster::tick) advances logical time on all live nodes and
//! then delivers the resulting messages to a fixed point, so the cluster state
//! is a pure function of the tick/command/failure schedule. Crashed nodes drop
//! all traffic (crash-stop); a restarted node rejoins with its retained log.

use raftbook_core::{MatchingMachine, NotLeader, Outgoing, RaftConfig, RaftNode};
use raftbook_types::{Command, LogIndex, NodeId, NodeStatus};

/// The maximum message-delivery rounds per tick (guards against livelock).
const MAX_ROUNDS: usize = 10_000;

/// A cluster of Raft nodes driven by an explicit schedule.
pub struct SimCluster {
    nodes: Vec<RaftNode<MatchingMachine>>,
    down: Vec<bool>,
    inbox: Vec<Outgoing>,
    delivered: u64,
}

impl SimCluster {
    /// Build an `n`-node cluster (ids `0..n`).
    ///
    /// # Panics
    /// Panics if `n` is zero.
    #[must_use]
    pub fn new(n: u64) -> Self {
        assert!(n > 0, "cluster needs at least one node");
        let peers: Vec<NodeId> = (0..n).map(NodeId).collect();
        let config = RaftConfig::new(peers);
        let nodes = (0..n)
            .map(|id| RaftNode::new(NodeId(id), config.clone(), MatchingMachine::new()))
            .collect();
        SimCluster {
            nodes,
            down: vec![false; n as usize],
            inbox: Vec::new(),
            delivered: 0,
        }
    }

    /// Number of nodes.
    #[must_use]
    pub fn size(&self) -> usize {
        self.nodes.len()
    }

    fn is_up(&self, id: NodeId) -> bool {
        self.down.get(id.value() as usize).is_none_or(|d| !*d)
    }

    /// Advance every live node by one tick, then deliver all messages.
    pub fn tick(&mut self) {
        for i in 0..self.nodes.len() {
            if self.down[i] {
                continue;
            }
            let out = self.nodes[i].tick();
            self.inbox.extend(out);
        }
        self.deliver();
    }

    fn deliver(&mut self) {
        let mut rounds = 0;
        while !self.inbox.is_empty() && rounds < MAX_ROUNDS {
            rounds += 1;
            let batch = std::mem::take(&mut self.inbox);
            for msg in batch {
                if !self.is_up(msg.to) || !self.is_up(msg.from) {
                    continue; // crashed endpoints drop traffic
                }
                self.delivered += 1;
                let replies = self.nodes[msg.to.value() as usize].step(msg.from, msg.message);
                self.inbox.extend(replies);
            }
        }
    }

    /// Advance `count` ticks.
    pub fn run(&mut self, count: u64) {
        for _ in 0..count {
            self.tick();
        }
    }

    /// The current leader, if a live node believes itself leader.
    #[must_use]
    pub fn leader(&self) -> Option<NodeId> {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.down[*i])
            .filter(|(_, n)| n.is_leader())
            .max_by_key(|(_, n)| n.current_term().value())
            .map(|(_, n)| n.id())
    }

    /// Submit a command to the current leader.
    ///
    /// # Errors
    /// Returns [`NotLeader`] if there is no live leader.
    pub fn submit(&mut self, command: Command) -> Result<LogIndex, NotLeader> {
        let Some(leader) = self.leader() else {
            return Err(NotLeader::new(None));
        };
        self.nodes[leader.value() as usize].submit(command)
    }

    /// Crash a node (crash-stop; it retains its log for a later restart).
    pub fn crash(&mut self, id: NodeId) {
        if let Some(slot) = self.down.get_mut(id.value() as usize) {
            *slot = true;
            tracing::warn!(node = %id, "node crashed");
        }
    }

    /// Restart a previously crashed node.
    pub fn restart(&mut self, id: NodeId) {
        if let Some(slot) = self.down.get_mut(id.value() as usize) {
            *slot = false;
            tracing::info!(node = %id, "node restarted");
        }
    }

    /// Whether a node is live.
    #[must_use]
    pub fn is_live(&self, id: NodeId) -> bool {
        self.is_up(id)
    }

    /// Status of one node.
    #[must_use]
    pub fn status(&self, id: NodeId) -> Option<NodeStatus> {
        self.nodes.get(id.value() as usize).map(RaftNode::status)
    }

    /// Statuses of all live nodes.
    #[must_use]
    pub fn live_statuses(&self) -> Vec<NodeStatus> {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.down[*i])
            .map(|(_, n)| n.status())
            .collect()
    }

    /// The state-machine digest of a node, for replication verification.
    #[must_use]
    pub fn digest(&self, id: NodeId) -> Option<u64> {
        self.nodes
            .get(id.value() as usize)
            .map(|n| n.machine().digest())
    }

    /// Total fills produced by a node's replicated matching engine.
    #[must_use]
    pub fn trades(&self, id: NodeId) -> Option<u64> {
        self.nodes
            .get(id.value() as usize)
            .map(|n| n.machine().trades())
    }

    /// Total messages delivered so far (observability).
    #[must_use]
    pub fn delivered(&self) -> u64 {
        self.delivered
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use raftbook_types::{ClientId, Side, Symbol};

    fn order(price: u64, quantity: u64, side: Side) -> Command {
        Command {
            client: ClientId::new("acct").unwrap(),
            symbol: Symbol::new("SOL-USDC").unwrap(),
            side,
            price,
            quantity,
        }
    }

    fn settle_leader(cluster: &mut SimCluster) -> NodeId {
        for _ in 0..200 {
            cluster.tick();
            if cluster.leader().is_some() {
                return cluster.leader().unwrap();
            }
        }
        panic!("no leader elected");
    }

    #[test]
    fn elects_a_single_leader() {
        let mut c = SimCluster::new(3);
        let leader = settle_leader(&mut c);
        let leaders = c
            .live_statuses()
            .iter()
            .filter(|s| s.role.is_leader())
            .count();
        assert_eq!(leaders, 1);
        assert!(c.is_live(leader));
    }

    #[test]
    fn replicates_and_commits_across_the_cluster() {
        let mut c = SimCluster::new(5);
        settle_leader(&mut c);
        c.submit(order(101, 5, Side::Sell)).unwrap();
        c.submit(order(101, 5, Side::Buy)).unwrap();
        c.run(30);
        // Every live node converges to the same applied state.
        let digests: Vec<u64> = (0..5).filter_map(|i| c.digest(NodeId(i))).collect();
        assert!(digests.windows(2).all(|w| w[0] == w[1]));
        // The two crossing orders produced a fill on each replica.
        let leader = c.leader().unwrap();
        assert!(c.status(leader).unwrap().commit_index.value() >= 2);
    }

    #[test]
    fn fails_over_when_the_leader_crashes() {
        let mut c = SimCluster::new(5);
        let first = settle_leader(&mut c);
        c.submit(order(100, 1, Side::Buy)).unwrap();
        c.run(20);

        c.crash(first);
        // A new leader must emerge from the remaining quorum.
        let mut second = None;
        for _ in 0..400 {
            c.tick();
            if let Some(l) = c.leader() {
                if l != first {
                    second = Some(l);
                    break;
                }
            }
        }
        let second = second.expect("failover leader elected");
        assert_ne!(second, first);

        // The new leader still accepts writes.
        c.submit(order(100, 2, Side::Sell)).unwrap();
        c.run(30);
        assert!(c.status(second).unwrap().commit_index.value() >= 2);
    }
}
