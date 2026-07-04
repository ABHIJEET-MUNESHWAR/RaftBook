//! A shareable handle around [`SimCluster`] plus an async driver.

use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;

use raftbook_core::NotLeader;
use raftbook_types::{Command, LogIndex, NodeId, NodeStatus};

use crate::cluster::SimCluster;

/// A cloneable, thread-safe handle to a running cluster.
#[derive(Clone)]
pub struct ClusterHandle {
    inner: Arc<Mutex<SimCluster>>,
}

impl ClusterHandle {
    /// Build a handle owning a fresh `n`-node cluster.
    #[must_use]
    pub fn new(n: u64) -> Self {
        ClusterHandle {
            inner: Arc::new(Mutex::new(SimCluster::new(n))),
        }
    }

    /// Number of nodes.
    #[must_use]
    pub fn size(&self) -> usize {
        self.inner.lock().size()
    }

    /// Submit a command to the current leader.
    ///
    /// # Errors
    /// Returns [`NotLeader`] if no live leader exists.
    pub fn submit(&self, command: Command) -> Result<LogIndex, NotLeader> {
        self.inner.lock().submit(command)
    }

    /// The current leader, if any.
    #[must_use]
    pub fn leader(&self) -> Option<NodeId> {
        self.inner.lock().leader()
    }

    /// Status of one node.
    #[must_use]
    pub fn status(&self, id: NodeId) -> Option<NodeStatus> {
        self.inner.lock().status(id)
    }

    /// Statuses of all live nodes.
    #[must_use]
    pub fn live_statuses(&self) -> Vec<NodeStatus> {
        self.inner.lock().live_statuses()
    }

    /// Crash a node.
    pub fn crash(&self, id: NodeId) {
        self.inner.lock().crash(id);
    }

    /// Restart a node.
    pub fn restart(&self, id: NodeId) {
        self.inner.lock().restart(id);
    }

    /// State-machine digest of a node.
    #[must_use]
    pub fn digest(&self, id: NodeId) -> Option<u64> {
        self.inner.lock().digest(id)
    }

    /// Advance the cluster `count` ticks synchronously (tests/demos).
    pub fn run(&self, count: u64) {
        self.inner.lock().run(count);
    }
}

/// Spawn a task that ticks the cluster every `interval`. The returned handle
/// runs until aborted.
#[must_use]
pub fn spawn_driver(handle: ClusterHandle, interval: Duration) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            handle.inner.lock().tick();
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn driver_elects_a_leader() {
        let handle = ClusterHandle::new(3);
        let driver = spawn_driver(handle.clone(), Duration::from_millis(5));
        // Advance virtual time so the driver ticks many times.
        for _ in 0..200 {
            tokio::time::advance(Duration::from_millis(5)).await;
        }
        driver.abort();
        assert!(handle.leader().is_some());
    }
}
