//! # raftbook-infra
//!
//! The adapter layer. [`SimCluster`] is a fully deterministic, single-threaded
//! simulation of a Raft cluster — messages settle synchronously each tick, and
//! nodes can be crashed and restarted to exercise **leader failover**.
//! [`ClusterHandle`] wraps it behind a shared lock and an async driver so a
//! live server can query and command a running cluster.

#![forbid(unsafe_code)]

pub mod cluster;
pub mod handle;

pub use cluster::SimCluster;
pub use handle::{spawn_driver, ClusterHandle};
