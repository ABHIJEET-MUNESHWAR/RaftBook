//! Shared resolver context.

use std::sync::Arc;

use raftbook_ai::ClusterAdvisor;
use raftbook_infra::ClusterHandle;

/// Dependencies exposed to resolvers.
#[derive(Clone)]
pub struct ApiContext {
    /// The running cluster.
    pub cluster: ClusterHandle,
    /// The cluster-health advisor.
    pub advisor: Arc<dyn ClusterAdvisor>,
}

impl ApiContext {
    /// Assemble a context.
    #[must_use]
    pub fn new(cluster: ClusterHandle, advisor: Arc<dyn ClusterAdvisor>) -> Self {
        ApiContext { cluster, advisor }
    }
}
