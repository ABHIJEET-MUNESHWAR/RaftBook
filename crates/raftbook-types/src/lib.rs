//! # raftbook-types
//!
//! Pure, dependency-light domain types shared across the RaftBook workspace:
//! identifiers, replicated commands, log entries, roles, and the Raft RPC
//! messages exchanged between peers. No I/O, no async, no framework types.

#![forbid(unsafe_code)]

pub mod command;
pub mod entry;
pub mod ids;
pub mod role;
pub mod rpc;
pub mod stats;

pub use command::{Command, InvalidCommand, Side};
pub use entry::LogEntry;
pub use ids::{ClientId, LogIndex, NodeId, Symbol, Term};
pub use role::Role;
pub use rpc::{AppendEntries, AppendEntriesReply, RequestVote, RequestVoteReply};
pub use stats::NodeStatus;
