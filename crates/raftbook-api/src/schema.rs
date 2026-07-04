//! GraphQL schema roots.

use async_graphql::{Context, EmptySubscription, Object, Result, Schema};

use raftbook_ai::ClusterSnapshot;
use raftbook_types::NodeId;

use crate::context::ApiContext;
use crate::model::{AdviceDto, NodeStatusDto, OrderInput, SubmitDto};

/// The concrete schema type.
pub type RaftSchema = Schema<Query, Mutation, EmptySubscription>;

fn ctx(context: &Context<'_>) -> Result<ApiContext> {
    context
        .data::<ApiContext>()
        .cloned()
        .map_err(|_| async_graphql::Error::new("missing ApiContext"))
}

/// Read-side queries.
pub struct Query;

#[Object]
impl Query {
    /// The API version string.
    async fn api_version(&self) -> &'static str {
        env!("CARGO_PKG_VERSION")
    }

    /// The current leader node id, if any.
    async fn leader(&self, context: &Context<'_>) -> Result<Option<u64>> {
        Ok(ctx(context)?.cluster.leader().map(NodeId::value))
    }

    /// Status of every live node.
    async fn nodes(&self, context: &Context<'_>) -> Result<Vec<NodeStatusDto>> {
        Ok(ctx(context)?
            .cluster
            .live_statuses()
            .into_iter()
            .map(Into::into)
            .collect())
    }

    /// Status of a single node by id.
    async fn node_status(
        &self,
        context: &Context<'_>,
        node_id: u64,
    ) -> Result<Option<NodeStatusDto>> {
        Ok(ctx(context)?
            .cluster
            .status(NodeId(node_id))
            .map(Into::into))
    }

    /// The deterministic state-machine digest of a node (for replication checks).
    async fn machine_digest(&self, context: &Context<'_>, node_id: u64) -> Result<Option<String>> {
        Ok(ctx(context)?
            .cluster
            .digest(NodeId(node_id))
            .map(|d| d.to_string()))
    }

    /// A generative-AI read of cluster health and the recommended action.
    async fn cluster_health(&self, context: &Context<'_>) -> Result<AdviceDto> {
        let ctx = ctx(context)?;
        let statuses = ctx.cluster.live_statuses();
        let snapshot = ClusterSnapshot::from_statuses(ctx.cluster.size(), &statuses);
        Ok(ctx.advisor.advise(snapshot).await.into())
    }
}

/// Write-side mutations.
pub struct Mutation;

#[Object]
impl Mutation {
    /// Submit an order to the current leader for replication.
    async fn submit_order(&self, context: &Context<'_>, order: OrderInput) -> Result<SubmitDto> {
        let ctx = ctx(context)?;
        let command = order.into_command().map_err(async_graphql::Error::new)?;
        command
            .validate()
            .map_err(|e| async_graphql::Error::new(e.code()))?;
        match ctx.cluster.submit(command) {
            Ok(index) => Ok(SubmitDto {
                accepted: true,
                log_index: Some(index.value()),
                error: None,
            }),
            Err(err) => Ok(SubmitDto {
                accepted: false,
                log_index: None,
                error: Some(err.to_string()),
            }),
        }
    }

    /// Crash a node to exercise failover.
    async fn crash_node(&self, context: &Context<'_>, node_id: u64) -> Result<bool> {
        ctx(context)?.cluster.crash(NodeId(node_id));
        Ok(true)
    }

    /// Restart a crashed node.
    async fn restart_node(&self, context: &Context<'_>, node_id: u64) -> Result<bool> {
        ctx(context)?.cluster.restart(NodeId(node_id));
        Ok(true)
    }
}

/// Build the schema with depth and complexity limits.
#[must_use]
pub fn build_schema(context: ApiContext) -> RaftSchema {
    Schema::build(Query, Mutation, EmptySubscription)
        .limit_depth(12)
        .limit_complexity(512)
        .data(context)
        .finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use raftbook_ai::HeuristicClusterAdvisor;
    use raftbook_infra::ClusterHandle;

    fn test_context() -> ApiContext {
        let cluster = ClusterHandle::new(3);
        cluster.run(100); // let a leader emerge
        ApiContext::new(cluster, Arc::new(HeuristicClusterAdvisor::new()))
    }

    #[tokio::test]
    async fn queries_leader_and_submits() {
        let schema = build_schema(test_context());
        let leader = schema
            .execute("{ leader nodes { id role term } apiVersion }")
            .await;
        assert!(leader.errors.is_empty(), "errors: {:?}", leader.errors);

        let submit = schema
            .execute(
                r#"mutation { submitOrder(order: {
                    client: "acct-1", symbol: "SOL-USDC", side: BUY,
                    price: 1000, quantity: 5 }) { accepted logIndex error } }"#,
            )
            .await;
        assert!(submit.errors.is_empty(), "errors: {:?}", submit.errors);

        let health = schema
            .execute("{ clusterHealth { summary level action } }")
            .await;
        assert!(health.errors.is_empty(), "errors: {:?}", health.errors);
    }
}
