//! Observable node status snapshot.

use serde::{Deserialize, Serialize};

use crate::ids::{LogIndex, NodeId, Term};
use crate::role::Role;

/// A point-in-time view of one node, for dashboards and the API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeStatus {
    /// Which node this describes.
    pub id: NodeId,
    /// Current role.
    pub role: Role,
    /// Current term.
    pub term: Term,
    /// Who this node voted for in the current term, if anyone.
    pub voted_for: Option<NodeId>,
    /// Last index present in the log.
    pub last_log_index: LogIndex,
    /// Highest index known committed.
    pub commit_index: LogIndex,
    /// Highest index applied to the state machine.
    pub last_applied: LogIndex,
    /// The leader this node currently believes in, if any.
    pub leader: Option<NodeId>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_round_trips() {
        let s = NodeStatus {
            id: NodeId(1),
            role: Role::Leader,
            term: Term(4),
            voted_for: Some(NodeId(1)),
            last_log_index: LogIndex(10),
            commit_index: LogIndex(9),
            last_applied: LogIndex(9),
            leader: Some(NodeId(1)),
        };
        let json = serde_json::to_string(&s).unwrap();
        let back: NodeStatus = serde_json::from_str(&json).unwrap();
        assert_eq!(s, back);
    }
}
