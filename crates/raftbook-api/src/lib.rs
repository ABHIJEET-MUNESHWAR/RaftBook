//! # raftbook-api
//!
//! The GraphQL surface over a running cluster. [`build_schema`] wires queries
//! and mutations to an [`ApiContext`].

#![forbid(unsafe_code)]

pub mod context;
pub mod model;
pub mod schema;

pub use context::ApiContext;
pub use schema::{build_schema, Mutation, Query, RaftSchema};
