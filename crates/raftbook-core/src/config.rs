//! Consensus timing, expressed in logical ticks so the protocol is
//! deterministic and independent of wall-clock time.

use raftbook_types::NodeId;

/// Tunable Raft timing and cluster membership.
///
/// Timeouts are measured in **ticks**. The adapter layer chooses how long a
/// tick is in real time (e.g. 20 ms). Election timeouts are staggered per node
/// to make split votes unlikely without a random number generator.
#[derive(Debug, Clone)]
pub struct RaftConfig {
    /// All node ids in the cluster, including this node.
    pub peers: Vec<NodeId>,
    /// Base election timeout in ticks.
    pub election_timeout: u64,
    /// Extra ticks added per unit of node id, to stagger elections.
    pub election_stagger: u64,
    /// Heartbeat interval in ticks (leader only). Must be < `election_timeout`.
    pub heartbeat_interval: u64,
}

impl RaftConfig {
    /// Build a config for the given cluster.
    #[must_use]
    pub fn new(peers: Vec<NodeId>) -> Self {
        RaftConfig {
            peers,
            election_timeout: 10,
            election_stagger: 2,
            heartbeat_interval: 3,
        }
    }

    /// Number of nodes in the cluster.
    #[must_use]
    pub fn cluster_size(&self) -> usize {
        self.peers.len()
    }

    /// Votes required to win an election (strict majority).
    #[must_use]
    pub fn quorum(&self) -> usize {
        self.peers.len() / 2 + 1
    }

    /// The deterministic election timeout for a specific node.
    #[must_use]
    pub fn election_timeout_for(&self, node: NodeId) -> u64 {
        self.election_timeout + node.value() * self.election_stagger
    }

    /// Peers other than `me`.
    #[must_use]
    pub fn others(&self, me: NodeId) -> Vec<NodeId> {
        self.peers.iter().copied().filter(|&p| p != me).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(n: u64) -> RaftConfig {
        RaftConfig::new((0..n).map(NodeId).collect())
    }

    #[test]
    fn quorum_is_strict_majority() {
        assert_eq!(cfg(3).quorum(), 2);
        assert_eq!(cfg(5).quorum(), 3);
        assert_eq!(cfg(1).quorum(), 1);
    }

    #[test]
    fn election_timeout_is_staggered() {
        let c = cfg(3);
        assert!(c.election_timeout_for(NodeId(2)) > c.election_timeout_for(NodeId(0)));
    }

    #[test]
    fn others_excludes_self() {
        let c = cfg(3);
        assert_eq!(c.others(NodeId(1)), vec![NodeId(0), NodeId(2)]);
    }
}
