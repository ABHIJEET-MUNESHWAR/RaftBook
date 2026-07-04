//! Node roles in the Raft state machine.

use serde::{Deserialize, Serialize};

/// The three Raft roles. A node is exactly one at any moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    /// Passive: replicates the leader's log and votes.
    Follower,
    /// Actively soliciting votes for a new term.
    Candidate,
    /// Sole writer: accepts commands and replicates them.
    Leader,
}

impl Role {
    /// A stable label.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Role::Follower => "follower",
            Role::Candidate => "candidate",
            Role::Leader => "leader",
        }
    }

    /// Whether this role is the leader.
    #[must_use]
    pub const fn is_leader(self) -> bool {
        matches!(self, Role::Leader)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_leader_is_leader() {
        assert!(Role::Leader.is_leader());
        assert!(!Role::Follower.is_leader());
        assert!(!Role::Candidate.is_leader());
        assert_eq!(Role::Candidate.name(), "candidate");
    }
}
