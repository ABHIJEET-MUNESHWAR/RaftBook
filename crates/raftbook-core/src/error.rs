//! Errors surfaced by the consensus core.

use raftbook_types::NodeId;
use thiserror::Error;

/// Returned when a write is attempted on a node that is not the leader.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("not leader; current leader is {leader:?}")]
pub struct NotLeader {
    /// The leader this node currently believes in, if any.
    pub leader: Option<NodeId>,
}

impl NotLeader {
    /// Construct with an optional known leader.
    #[must_use]
    pub const fn new(leader: Option<NodeId>) -> Self {
        NotLeader { leader }
    }
}
