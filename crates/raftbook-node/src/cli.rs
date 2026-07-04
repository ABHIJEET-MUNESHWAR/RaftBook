//! Command-line interface.

use std::net::SocketAddr;

use clap::{Parser, Subcommand};

/// RaftBook - a Raft-replicated, fault-tolerant matching engine.
#[derive(Debug, Parser)]
#[command(name = "raftbook-node", version, about)]
pub struct Cli {
    /// The subcommand to run.
    #[command(subcommand)]
    pub command: Command,
}

/// Available subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run the GraphQL server over a live cluster.
    Serve {
        /// Address to bind, e.g. `0.0.0.0:8082`.
        #[arg(long, env = "RAFTBOOK_ADDR", default_value = "0.0.0.0:8082")]
        addr: SocketAddr,
        /// Number of nodes in the cluster.
        #[arg(long, default_value_t = 5)]
        nodes: u64,
    },
    /// Run a deterministic failover demo (elect, replicate, crash, re-elect).
    Demo {
        /// Number of nodes in the cluster.
        #[arg(long, default_value_t = 5)]
        nodes: u64,
        /// Orders to replicate before and after the failover.
        #[arg(long, default_value_t = 200)]
        orders: u64,
    },
}
