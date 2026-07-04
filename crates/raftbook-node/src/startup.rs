//! Wiring of the axum application.

use std::sync::Arc;
use std::time::Duration;

use async_graphql::http::{playground_source, GraphQLPlaygroundConfig};
use async_graphql_axum::{GraphQLRequest, GraphQLResponse};
use axum::extract::State;
use axum::response::{Html, IntoResponse};
use axum::routing::get;
use axum::Router;
use metrics_exporter_prometheus::PrometheusHandle;
use tower_http::trace::TraceLayer;

use raftbook_ai::HeuristicClusterAdvisor;
use raftbook_api::{build_schema, ApiContext, RaftSchema};
use raftbook_infra::{spawn_driver, ClusterHandle};

/// Shared axum state.
#[derive(Clone)]
pub struct AppState {
    /// The GraphQL schema.
    pub schema: RaftSchema,
    /// The Prometheus render handle.
    pub metrics: Arc<PrometheusHandle>,
}

/// The wall-clock duration of one logical Raft tick.
const TICK: Duration = Duration::from_millis(20);

/// Build a cluster and start its async driver.
#[must_use]
pub fn build_cluster(nodes: u64) -> ClusterHandle {
    let cluster = ClusterHandle::new(nodes);
    let _driver = spawn_driver(cluster.clone(), TICK);
    cluster
}

/// Assemble the shared state.
#[must_use]
pub fn build_state(cluster: ClusterHandle, metrics: PrometheusHandle) -> AppState {
    let context = ApiContext::new(cluster, Arc::new(HeuristicClusterAdvisor::new()));
    AppState {
        schema: build_schema(context),
        metrics: Arc::new(metrics),
    }
}

/// Build the axum router: GraphQL endpoint, playground, health, and metrics.
pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/graphql", get(playground).post(graphql_handler))
        .route("/health", get(health))
        .route("/metrics", get(metrics_handler))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn graphql_handler(State(state): State<AppState>, req: GraphQLRequest) -> GraphQLResponse {
    state.schema.execute(req.into_inner()).await.into()
}

async fn playground() -> impl IntoResponse {
    Html(playground_source(GraphQLPlaygroundConfig::new("/graphql")))
}

async fn health() -> impl IntoResponse {
    "ok"
}

async fn metrics_handler(State(state): State<AppState>) -> impl IntoResponse {
    state.metrics.render()
}

/// Resolve once SIGINT (Ctrl-C) or SIGTERM is received.
pub async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }

    tracing::info!("shutdown signal received");
}
