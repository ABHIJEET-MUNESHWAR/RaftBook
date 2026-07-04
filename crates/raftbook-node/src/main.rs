//! Binary entry point.

use anyhow::Context as _;

use clap::Parser;

use raftbook_node::cli::{Cli, Command};
use raftbook_node::startup::{build_cluster, build_router, build_state, shutdown_signal};
use raftbook_node::{demo, telemetry};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    telemetry::init_tracing();
    let cli = Cli::parse();

    match cli.command {
        Command::Serve { addr, nodes } => {
            let metrics = telemetry::install_metrics()?;
            let cluster = build_cluster(nodes);
            let state = build_state(cluster, metrics);
            let app = build_router(state);

            tracing::info!(%addr, nodes, "raftbook listening");
            let listener = tokio::net::TcpListener::bind(addr)
                .await
                .with_context(|| format!("failed to bind {addr}"))?;
            axum::serve(listener, app)
                .with_graceful_shutdown(shutdown_signal())
                .await
                .context("server error")?;
        }
        Command::Demo { nodes, orders } => {
            let report = demo::run(nodes, orders);
            println!("--- RaftBook failover demo ---");
            println!("cluster size        : {}", report.nodes);
            println!("first leader        : n{}", report.first_leader);
            println!("committed (pre)     : {}", report.committed_before);
            println!("=> crashed n{} (leader)", report.first_leader);
            println!("re-elected leader   : n{}", report.second_leader);
            println!("committed (post)    : {}", report.committed_after);
            println!("replicated trades   : {}", report.trades);
            println!("messages delivered  : {}", report.messages);
            println!(
                "replicas consistent : {}",
                if report.replicas_consistent {
                    "YES (identical digests)"
                } else {
                    "NO"
                }
            );
        }
    }

    Ok(())
}
