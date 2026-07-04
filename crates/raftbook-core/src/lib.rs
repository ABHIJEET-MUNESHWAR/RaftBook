//! # raftbook-core
//!
//! A deterministic, tick-driven implementation of the Raft consensus algorithm
//! (leader election, log replication, and commit) sitting over a pluggable,
//! deterministic [`StateMachine`]. The bundled [`MatchingMachine`] is a
//! price-time order book, making the cluster a **replicated matching engine**.
//!
//! The node performs no I/O and owns no timers: it is a pure state transition
//! function driven by [`RaftNode::tick`] and [`RaftNode::step`], which makes the
//! entire protocol reproducible and unit-testable. Transport and wall-clock
//! timing are the adapter layer's job (`raftbook-infra`).

#![forbid(unsafe_code)]

pub mod config;
pub mod error;
pub mod log;
pub mod machine;
pub mod message;
pub mod node;

pub use config::RaftConfig;
pub use error::NotLeader;
pub use log::RaftLog;
pub use machine::{Fill, MatchingMachine, StateMachine};
pub use message::{Message, Outgoing};
pub use node::RaftNode;
