//! The Raft node: a pure, deterministic state-transition function.
//!
//! A node is driven entirely by [`RaftNode::tick`] (logical time) and
//! [`RaftNode::step`] (an inbound message), plus [`RaftNode::submit`] on the
//! leader. It performs no I/O; every transition returns the [`Outgoing`]
//! messages the adapter layer must deliver. This makes the whole protocol —
//! elections, replication, commit, and failover — reproducible in tests.

use std::collections::BTreeMap;

use raftbook_types::{
    AppendEntries, AppendEntriesReply, Command, LogEntry, LogIndex, NodeId, NodeStatus,
    RequestVote, RequestVoteReply, Role, Term,
};

use crate::config::RaftConfig;
use crate::error::NotLeader;
use crate::log::RaftLog;
use crate::machine::StateMachine;
use crate::message::{Message, Outgoing};

/// The term carried by any inbound message, used to detect stale leaders.
fn message_term(message: &Message) -> Term {
    match message {
        Message::AppendEntries(m) => m.term,
        Message::AppendEntriesReply(m) => m.term,
        Message::RequestVote(m) => m.term,
        Message::RequestVoteReply(m) => m.term,
    }
}

/// A single Raft participant parameterized over its deterministic state machine.
pub struct RaftNode<M: StateMachine> {
    id: NodeId,
    config: RaftConfig,
    role: Role,
    current_term: Term,
    voted_for: Option<NodeId>,
    leader: Option<NodeId>,
    log: RaftLog,
    commit_index: LogIndex,
    last_applied: LogIndex,
    machine: M,
    votes_from: Vec<NodeId>,
    next_index: BTreeMap<NodeId, LogIndex>,
    match_index: BTreeMap<NodeId, LogIndex>,
    election_elapsed: u64,
    heartbeat_elapsed: u64,
}

impl<M: StateMachine> RaftNode<M> {
    /// Create a follower at term 0 with an empty log.
    #[must_use]
    pub fn new(id: NodeId, config: RaftConfig, machine: M) -> Self {
        RaftNode {
            id,
            config,
            role: Role::Follower,
            current_term: Term(0),
            voted_for: None,
            leader: None,
            log: RaftLog::new(),
            commit_index: LogIndex(0),
            last_applied: LogIndex(0),
            machine,
            votes_from: Vec::new(),
            next_index: BTreeMap::new(),
            match_index: BTreeMap::new(),
            election_elapsed: 0,
            heartbeat_elapsed: 0,
        }
    }

    /// This node's id.
    #[must_use]
    pub const fn id(&self) -> NodeId {
        self.id
    }

    /// Current role.
    #[must_use]
    pub const fn role(&self) -> Role {
        self.role
    }

    /// Current term.
    #[must_use]
    pub const fn current_term(&self) -> Term {
        self.current_term
    }

    /// The leader this node believes in, if any.
    #[must_use]
    pub const fn leader(&self) -> Option<NodeId> {
        self.leader
    }

    /// Highest committed index.
    #[must_use]
    pub const fn commit_index(&self) -> LogIndex {
        self.commit_index
    }

    /// Highest applied index.
    #[must_use]
    pub const fn last_applied(&self) -> LogIndex {
        self.last_applied
    }

    /// Borrow the state machine (for reads / observability).
    #[must_use]
    pub const fn machine(&self) -> &M {
        &self.machine
    }

    /// Is this node the current leader?
    #[must_use]
    pub const fn is_leader(&self) -> bool {
        self.role.is_leader()
    }

    /// A status snapshot.
    #[must_use]
    pub fn status(&self) -> NodeStatus {
        NodeStatus {
            id: self.id,
            role: self.role,
            term: self.current_term,
            voted_for: self.voted_for,
            last_log_index: self.log.last_index(),
            commit_index: self.commit_index,
            last_applied: self.last_applied,
            leader: self.leader,
        }
    }

    /// Advance logical time by one tick, possibly starting an election
    /// (followers/candidates) or emitting heartbeats (leader).
    pub fn tick(&mut self) -> Vec<Outgoing> {
        if self.role.is_leader() {
            self.heartbeat_elapsed += 1;
            if self.heartbeat_elapsed >= self.config.heartbeat_interval {
                return self.broadcast_append();
            }
            return Vec::new();
        }

        self.election_elapsed += 1;
        if self.election_elapsed >= self.config.election_timeout_for(self.id) {
            return self.begin_election();
        }
        Vec::new()
    }

    /// Handle one inbound message, returning any responses to deliver.
    pub fn step(&mut self, from: NodeId, message: Message) -> Vec<Outgoing> {
        // Any message from a higher term forces us back to a follower.
        if message_term(&message) > self.current_term {
            self.become_follower(message_term(&message));
        }

        match message {
            Message::RequestVote(req) => {
                let reply = self.handle_request_vote(&req);
                vec![Outgoing::new(
                    self.id,
                    from,
                    Message::RequestVoteReply(reply),
                )]
            }
            Message::RequestVoteReply(reply) => self.handle_request_vote_reply(from, reply),
            Message::AppendEntries(req) => {
                let reply = self.handle_append_entries(&req);
                vec![Outgoing::new(
                    self.id,
                    from,
                    Message::AppendEntriesReply(reply),
                )]
            }
            Message::AppendEntriesReply(reply) => self.handle_append_entries_reply(from, reply),
        }
    }

    /// Append a client command. Only the leader accepts writes.
    ///
    /// # Errors
    /// Returns [`NotLeader`] with the believed leader when called on a
    /// follower or candidate.
    pub fn submit(&mut self, command: Command) -> Result<LogIndex, NotLeader> {
        if !self.role.is_leader() {
            return Err(NotLeader::new(self.leader));
        }
        let index = self.log.last_index().next();
        self.log
            .push(LogEntry::new(self.current_term, index, command));
        // A single-node cluster commits immediately.
        self.advance_commit_leader();
        Ok(index)
    }

    // --- role transitions -------------------------------------------------

    fn become_follower(&mut self, term: Term) {
        self.role = Role::Follower;
        self.current_term = term;
        self.voted_for = None;
        self.leader = None;
        self.votes_from.clear();
        self.election_elapsed = 0;
    }

    fn begin_election(&mut self) -> Vec<Outgoing> {
        self.role = Role::Candidate;
        self.current_term = self.current_term.next();
        self.voted_for = Some(self.id);
        self.leader = None;
        self.votes_from = vec![self.id];
        self.election_elapsed = 0;

        // A single-node cluster wins instantly.
        if self.votes_from.len() >= self.config.quorum() {
            return self.become_leader();
        }

        let req = RequestVote {
            term: self.current_term,
            candidate_id: self.id,
            last_log_index: self.log.last_index(),
            last_log_term: self.log.last_term(),
        };
        self.config
            .others(self.id)
            .into_iter()
            .map(|peer| Outgoing::new(self.id, peer, Message::RequestVote(req)))
            .collect()
    }

    fn become_leader(&mut self) -> Vec<Outgoing> {
        self.role = Role::Leader;
        self.leader = Some(self.id);
        self.heartbeat_elapsed = 0;
        let next = self.log.last_index().next();
        self.next_index.clear();
        self.match_index.clear();
        for peer in self.config.others(self.id) {
            self.next_index.insert(peer, next);
            self.match_index.insert(peer, LogIndex(0));
        }
        tracing::info!(node = %self.id, term = %self.current_term, "became leader");
        self.broadcast_append()
    }

    // --- replication ------------------------------------------------------

    fn broadcast_append(&mut self) -> Vec<Outgoing> {
        self.heartbeat_elapsed = 0;
        self.config
            .others(self.id)
            .into_iter()
            .map(|peer| Outgoing::new(self.id, peer, Message::AppendEntries(self.append_for(peer))))
            .collect()
    }

    fn append_for(&self, peer: NodeId) -> AppendEntries {
        let next = self.next_index.get(&peer).copied().unwrap_or(LogIndex(1));
        let prev_index = LogIndex(next.value().saturating_sub(1));
        let prev_term = self.log.term_at(prev_index).unwrap_or(Term(0));
        AppendEntries {
            term: self.current_term,
            leader_id: self.id,
            prev_log_index: prev_index,
            prev_log_term: prev_term,
            entries: self.log.entries_after(prev_index),
            leader_commit: self.commit_index,
        }
    }

    fn handle_request_vote(&mut self, req: &RequestVote) -> RequestVoteReply {
        if req.term < self.current_term {
            return RequestVoteReply {
                term: self.current_term,
                vote_granted: false,
            };
        }
        let log_ok = (req.last_log_term, req.last_log_index)
            >= (self.log.last_term(), self.log.last_index());
        let can_vote = self.voted_for.is_none() || self.voted_for == Some(req.candidate_id);
        if can_vote && log_ok {
            self.voted_for = Some(req.candidate_id);
            self.election_elapsed = 0;
            RequestVoteReply {
                term: self.current_term,
                vote_granted: true,
            }
        } else {
            RequestVoteReply {
                term: self.current_term,
                vote_granted: false,
            }
        }
    }

    fn handle_request_vote_reply(
        &mut self,
        from: NodeId,
        reply: RequestVoteReply,
    ) -> Vec<Outgoing> {
        if self.role != Role::Candidate || reply.term != self.current_term {
            return Vec::new();
        }
        if reply.vote_granted && !self.votes_from.contains(&from) {
            self.votes_from.push(from);
            if self.votes_from.len() >= self.config.quorum() {
                return self.become_leader();
            }
        }
        Vec::new()
    }

    fn handle_append_entries(&mut self, req: &AppendEntries) -> AppendEntriesReply {
        if req.term < self.current_term {
            return AppendEntriesReply {
                term: self.current_term,
                success: false,
                match_index: LogIndex(0),
            };
        }

        // Valid leader for this term: (re)assert follower status.
        self.role = Role::Follower;
        self.current_term = req.term;
        self.leader = Some(req.leader_id);
        self.election_elapsed = 0;

        if !self.log.matches(req.prev_log_index, req.prev_log_term) {
            return AppendEntriesReply {
                term: self.current_term,
                success: false,
                match_index: LogIndex(0),
            };
        }

        // Append new entries, truncating on the first conflict.
        for entry in &req.entries {
            match self.log.term_at(entry.index) {
                Some(existing) if entry.index.value() <= self.log.last_index().value() => {
                    if existing != entry.term {
                        self.log.truncate_after(LogIndex(entry.index.value() - 1));
                        self.log.push(entry.clone());
                    }
                }
                _ => self.log.push(entry.clone()),
            }
        }

        let match_index = LogIndex(req.prev_log_index.value() + req.entries.len() as u64);

        if req.leader_commit > self.commit_index {
            self.commit_index = req.leader_commit.min(match_index);
            self.apply_committed();
        }

        AppendEntriesReply {
            term: self.current_term,
            success: true,
            match_index,
        }
    }

    fn handle_append_entries_reply(
        &mut self,
        from: NodeId,
        reply: AppendEntriesReply,
    ) -> Vec<Outgoing> {
        if !self.role.is_leader() || reply.term != self.current_term {
            return Vec::new();
        }
        if reply.success {
            self.match_index.insert(from, reply.match_index);
            self.next_index.insert(from, reply.match_index.next());
            self.advance_commit_leader();
            Vec::new()
        } else {
            // Log inconsistency: back off and retry.
            let next = self.next_index.get(&from).copied().unwrap_or(LogIndex(1));
            let backed = LogIndex(next.value().saturating_sub(1).max(1));
            self.next_index.insert(from, backed);
            vec![Outgoing::new(
                self.id,
                from,
                Message::AppendEntries(self.append_for(from)),
            )]
        }
    }

    fn advance_commit_leader(&mut self) {
        let last = self.log.last_index().value();
        let mut n = last;
        while n > self.commit_index.value() {
            let idx = LogIndex(n);
            // Only commit entries from the current term (Raft safety rule).
            if self.log.term_at(idx) == Some(self.current_term) {
                let mut replicas = 1; // the leader itself
                for &mi in self.match_index.values() {
                    if mi.value() >= n {
                        replicas += 1;
                    }
                }
                if replicas >= self.config.quorum() {
                    self.commit_index = idx;
                    self.apply_committed();
                    return;
                }
            }
            n -= 1;
        }
    }

    fn apply_committed(&mut self) {
        while self.last_applied < self.commit_index {
            self.last_applied = self.last_applied.next();
            if let Some(entry) = self.log.get(self.last_applied) {
                let command = entry.command.clone();
                self.machine.apply(&command);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::MatchingMachine;
    use raftbook_types::{ClientId, Side, Symbol};

    fn config(n: u64) -> RaftConfig {
        RaftConfig::new((0..n).map(NodeId).collect())
    }

    fn node(id: u64, n: u64) -> RaftNode<MatchingMachine> {
        RaftNode::new(NodeId(id), config(n), MatchingMachine::new())
    }

    fn order() -> Command {
        Command {
            client: ClientId::new("acct").unwrap(),
            symbol: Symbol::new("SOL-USDC").unwrap(),
            side: Side::Buy,
            price: 100,
            quantity: 1,
        }
    }

    #[test]
    fn single_node_elects_itself_and_commits() {
        let mut n = node(0, 1);
        for _ in 0..20 {
            n.tick();
        }
        assert!(n.is_leader());
        let idx = n.submit(order()).unwrap();
        assert_eq!(idx, LogIndex(1));
        assert_eq!(n.commit_index(), LogIndex(1));
        assert_eq!(n.last_applied(), LogIndex(1));
    }

    #[test]
    fn follower_rejects_write() {
        let mut n = node(1, 3);
        assert_eq!(n.submit(order()), Err(NotLeader::new(None)));
    }

    #[test]
    fn candidate_steps_down_on_higher_term_append() {
        let mut n = node(1, 3);
        // Force it to become a candidate.
        for _ in 0..40 {
            n.tick();
        }
        assert_eq!(n.role(), Role::Candidate);
        let ae = AppendEntries {
            term: n.current_term().next(),
            leader_id: NodeId(0),
            prev_log_index: LogIndex(0),
            prev_log_term: Term(0),
            entries: vec![],
            leader_commit: LogIndex(0),
        };
        n.step(NodeId(0), Message::AppendEntries(ae));
        assert_eq!(n.role(), Role::Follower);
        assert_eq!(n.leader(), Some(NodeId(0)));
    }

    #[test]
    fn grants_vote_once_per_term() {
        let mut n = node(2, 3);
        let req = RequestVote {
            term: Term(1),
            candidate_id: NodeId(0),
            last_log_index: LogIndex(0),
            last_log_term: Term(0),
        };
        let out = n.step(NodeId(0), Message::RequestVote(req));
        match &out[0].message {
            Message::RequestVoteReply(r) => assert!(r.vote_granted),
            _ => panic!("expected vote reply"),
        }
        // A different candidate in the same term is refused.
        let req2 = RequestVote {
            term: Term(1),
            candidate_id: NodeId(1),
            last_log_index: LogIndex(0),
            last_log_term: Term(0),
        };
        let out2 = n.step(NodeId(1), Message::RequestVote(req2));
        match &out2[0].message {
            Message::RequestVoteReply(r) => assert!(!r.vote_granted),
            _ => panic!("expected vote reply"),
        }
    }

    #[test]
    fn append_entries_replicates_and_commits() {
        // Leader (0) with a 3-node cluster; drive replication by hand.
        let mut leader = node(0, 3);
        for _ in 0..10 {
            leader.tick();
        }
        // Not leader yet (needs votes); simulate winning.
        let rv_reply = RequestVoteReply {
            term: leader.current_term(),
            vote_granted: true,
        };
        leader.step(NodeId(1), Message::RequestVoteReply(rv_reply));
        assert!(leader.is_leader());

        leader.submit(order()).unwrap();
        assert_eq!(leader.commit_index(), LogIndex(0)); // no acks yet

        let ae = leader.append_for(NodeId(1));
        let mut follower = node(1, 3);
        let reply = follower.handle_append_entries(&ae);
        assert!(reply.success);
        assert_eq!(follower.log.last_index(), LogIndex(1));

        // One follower ack = majority in a 3-node cluster -> commit.
        leader.step(NodeId(1), Message::AppendEntriesReply(reply));
        assert_eq!(leader.commit_index(), LogIndex(1));
    }
}
