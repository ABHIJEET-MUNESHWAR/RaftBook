//! # raftbook-node
//!
//! The composition root: assembles a replicated cluster, the traffic advisor,
//! and the GraphQL schema into a runnable [`axum`] application, and hosts the
//! CLI (`serve` and `demo`).

#![forbid(unsafe_code)]

pub mod cli;
pub mod demo;
pub mod startup;
pub mod telemetry;

pub use cli::{Cli, Command};
pub use startup::{build_router, build_state, AppState};
