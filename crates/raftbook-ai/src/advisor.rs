//! Cluster-health reasoning.

use async_trait::async_trait;

use raftbook_types::NodeStatus;

/// A compact, side-effect-free view of cluster health.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClusterSnapshot {
    /// Total configured nodes.
    pub size: usize,
    /// Nodes currently reachable / reporting.
    pub reachable: usize,
    /// Whether exactly one leader is present.
    pub has_leader: bool,
    /// Largest gap between any node's commit index and the max commit index.
    pub max_commit_lag: u64,
}

impl ClusterSnapshot {
    /// Derive a snapshot from per-node statuses.
    #[must_use]
    pub fn from_statuses(size: usize, statuses: &[NodeStatus]) -> Self {
        let reachable = statuses.len();
        let leaders = statuses.iter().filter(|s| s.role.is_leader()).count();
        let max_commit = statuses
            .iter()
            .map(|s| s.commit_index.value())
            .max()
            .unwrap_or(0);
        let max_commit_lag = statuses
            .iter()
            .map(|s| max_commit.saturating_sub(s.commit_index.value()))
            .max()
            .unwrap_or(0);
        ClusterSnapshot {
            size,
            reachable,
            has_leader: leaders == 1,
            max_commit_lag,
        }
    }

    /// Whether a quorum of nodes is reachable.
    #[must_use]
    pub const fn has_quorum(&self) -> bool {
        self.reachable * 2 > self.size
    }
}

/// Cluster health classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealthLevel {
    /// Leader present, quorum healthy, low lag.
    Healthy,
    /// Quorum present but degraded (lag or missing leader).
    Degraded,
    /// Quorum lost — cluster cannot make progress.
    Critical,
}

impl HealthLevel {
    /// A stable label.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            HealthLevel::Healthy => "healthy",
            HealthLevel::Degraded => "degraded",
            HealthLevel::Critical => "critical",
        }
    }
}

/// A recommendation produced by an advisor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterAdvice {
    /// One-line human summary.
    pub summary: String,
    /// Severity.
    pub level: HealthLevel,
    /// Recommended operator action.
    pub action: String,
}

/// An advisor turns a [`ClusterSnapshot`] into [`ClusterAdvice`].
#[async_trait]
pub trait ClusterAdvisor: Send + Sync {
    /// Produce advice for the given snapshot.
    async fn advise(&self, snapshot: ClusterSnapshot) -> ClusterAdvice;
}

/// A deterministic, dependency-free advisor.
#[derive(Debug, Default, Clone, Copy)]
pub struct HeuristicClusterAdvisor;

impl HeuristicClusterAdvisor {
    /// Construct the advisor.
    #[must_use]
    pub const fn new() -> Self {
        HeuristicClusterAdvisor
    }

    /// The pure classification used by [`ClusterAdvisor::advise`].
    #[must_use]
    pub fn evaluate(&self, snapshot: ClusterSnapshot) -> ClusterAdvice {
        if !snapshot.has_quorum() {
            return ClusterAdvice {
                summary: format!(
                    "quorum lost: {}/{} nodes reachable",
                    snapshot.reachable, snapshot.size
                ),
                level: HealthLevel::Critical,
                action: "restore failed nodes; cluster cannot commit until quorum returns"
                    .to_string(),
            };
        }
        if !snapshot.has_leader || snapshot.max_commit_lag > 5 {
            return ClusterAdvice {
                summary: format!(
                    "degraded: leader={}, max commit lag={}",
                    snapshot.has_leader, snapshot.max_commit_lag
                ),
                level: HealthLevel::Degraded,
                action: "allow election to settle; throttle writes until lag drains".to_string(),
            };
        }
        ClusterAdvice {
            summary: format!(
                "healthy: {}/{} reachable, leader present",
                snapshot.reachable, snapshot.size
            ),
            level: HealthLevel::Healthy,
            action: "no action required".to_string(),
        }
    }
}

#[async_trait]
impl ClusterAdvisor for HeuristicClusterAdvisor {
    async fn advise(&self, snapshot: ClusterSnapshot) -> ClusterAdvice {
        self.evaluate(snapshot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn healthy_when_leader_and_low_lag() {
        let s = ClusterSnapshot {
            size: 3,
            reachable: 3,
            has_leader: true,
            max_commit_lag: 0,
        };
        assert_eq!(
            HeuristicClusterAdvisor::new().advise(s).await.level,
            HealthLevel::Healthy
        );
    }

    #[tokio::test]
    async fn critical_when_quorum_lost() {
        let s = ClusterSnapshot {
            size: 5,
            reachable: 2,
            has_leader: false,
            max_commit_lag: 0,
        };
        assert_eq!(
            HeuristicClusterAdvisor::new().advise(s).await.level,
            HealthLevel::Critical
        );
    }

    #[tokio::test]
    async fn degraded_when_lagging() {
        let s = ClusterSnapshot {
            size: 3,
            reachable: 3,
            has_leader: true,
            max_commit_lag: 9,
        };
        assert_eq!(
            HeuristicClusterAdvisor::new().advise(s).await.level,
            HealthLevel::Degraded
        );
    }
}
