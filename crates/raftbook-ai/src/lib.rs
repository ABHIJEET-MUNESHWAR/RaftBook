//! # raftbook-ai
//!
//! A generative-AI cluster-health advisor. [`HeuristicClusterAdvisor`] needs no
//! network and is always available; the optional `llm` feature adds an
//! LLM-backed advisor that falls back to the heuristic on any error.

#![forbid(unsafe_code)]

pub mod advisor;

#[cfg(feature = "llm")]
pub mod llm;

pub use advisor::{
    ClusterAdvice, ClusterAdvisor, ClusterSnapshot, HealthLevel, HeuristicClusterAdvisor,
};

#[cfg(feature = "llm")]
pub use llm::{LlmClusterAdvisor, LlmConfig};
