//! Raft RPC messages exchanged between peers.

use serde::{Deserialize, Serialize};

use crate::entry::LogEntry;
use crate::ids::{LogIndex, NodeId, Term};

/// Leader → follower: replicate entries and/or heartbeat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppendEntries {
    /// Leader's current term.
    pub term: Term,
    /// So followers can redirect clients.
    pub leader_id: NodeId,
    /// Index of the entry immediately preceding the new ones.
    pub prev_log_index: LogIndex,
    /// Term of the `prev_log_index` entry.
    pub prev_log_term: Term,
    /// Entries to store (empty for heartbeat).
    pub entries: Vec<LogEntry>,
    /// Leader's `commit_index`.
    pub leader_commit: LogIndex,
}

/// Follower → leader: result of an [`AppendEntries`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppendEntriesReply {
    /// Responder's current term, for the leader to update itself.
    pub term: Term,
    /// True if the follower matched `prev_log_index`/`prev_log_term`.
    pub success: bool,
    /// The follower's last log index after applying (for `match_index`).
    pub match_index: LogIndex,
}

/// Candidate → peers: request a vote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestVote {
    /// Candidate's term.
    pub term: Term,
    /// Candidate requesting the vote.
    pub candidate_id: NodeId,
    /// Index of the candidate's last log entry.
    pub last_log_index: LogIndex,
    /// Term of the candidate's last log entry.
    pub last_log_term: Term,
}

/// Peer → candidate: vote result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestVoteReply {
    /// Responder's current term.
    pub term: Term,
    /// True if the candidate received the vote.
    pub vote_granted: bool,
}
