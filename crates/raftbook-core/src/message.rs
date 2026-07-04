//! Envelopes for peer-to-peer Raft traffic.

use raftbook_types::{AppendEntries, AppendEntriesReply, NodeId, RequestVote, RequestVoteReply};

/// A Raft protocol message. All peer traffic is one of these four variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// Leader → follower replication / heartbeat.
    AppendEntries(AppendEntries),
    /// Follower → leader append result.
    AppendEntriesReply(AppendEntriesReply),
    /// Candidate → peer vote request.
    RequestVote(RequestVote),
    /// Peer → candidate vote result.
    RequestVoteReply(RequestVoteReply),
}

/// A message addressed to a peer, produced by a node's state transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outgoing {
    /// Sender.
    pub from: NodeId,
    /// Recipient.
    pub to: NodeId,
    /// Payload.
    pub message: Message,
}

impl Outgoing {
    /// Construct an envelope.
    #[must_use]
    pub const fn new(from: NodeId, to: NodeId, message: Message) -> Self {
        Outgoing { from, to, message }
    }
}
