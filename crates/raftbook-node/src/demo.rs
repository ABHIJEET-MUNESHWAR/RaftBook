//! A deterministic failover demonstration.
//!
//! Elects a leader, replicates a batch of orders, crashes the leader, waits for
//! automatic re-election, replicates more orders, and finally verifies that
//! every surviving replica converged to the identical state-machine digest.

use raftbook_infra::SimCluster;
use raftbook_types::{ClientId, Command, NodeId, Side, Symbol};

/// The outcome of a demo run, for printing.
#[derive(Debug)]
pub struct DemoReport {
    /// Cluster size.
    pub nodes: u64,
    /// Leader elected first.
    pub first_leader: u64,
    /// Commit index reached before the crash.
    pub committed_before: u64,
    /// Leader elected after the crash.
    pub second_leader: u64,
    /// Commit index reached after failover.
    pub committed_after: u64,
    /// Total fills produced by the replicated matching engine.
    pub trades: u64,
    /// Whether every surviving replica has an identical digest.
    pub replicas_consistent: bool,
    /// Total protocol messages delivered.
    pub messages: u64,
}

/// Deterministic linear-congruential generator (no external RNG).
struct Lcg(u64);

impl Lcg {
    const fn new(seed: u64) -> Self {
        Lcg(seed)
    }
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        self.0 >> 16
    }
}

fn order(rng: &mut Lcg) -> Command {
    let r = rng.next();
    let side = if r & 1 == 0 { Side::Buy } else { Side::Sell };
    // Keep prices in a tight band so orders actually cross and produce fills.
    let price = 100 + (r % 5);
    Command {
        client: ClientId::new(format!("acct-{}", r % 8)).expect("non-empty"),
        symbol: Symbol::new("SOL-USDC").expect("non-empty"),
        side,
        price,
        quantity: 1 + (r % 4),
    }
}

fn await_leader(cluster: &mut SimCluster, exclude: Option<NodeId>) -> NodeId {
    for _ in 0..1_000 {
        cluster.tick();
        if let Some(leader) = cluster.leader() {
            if Some(leader) != exclude {
                return leader;
            }
        }
    }
    panic!("no leader elected within budget");
}

/// Run the failover demo and return a report.
///
/// # Panics
/// Panics only if the cluster fails to elect a leader within a large budget,
/// which would indicate a protocol bug.
#[must_use]
pub fn run(nodes: u64, orders: u64) -> DemoReport {
    let mut cluster = SimCluster::new(nodes);
    let mut rng = Lcg::new(0x51ED_2701);

    // 1. Elect an initial leader.
    let first_leader = await_leader(&mut cluster, None);

    // 2. Replicate the first half of the workload.
    let half = orders / 2;
    for _ in 0..half {
        let _ = cluster.submit(order(&mut rng));
        cluster.run(2);
    }
    cluster.run(20);
    let committed_before = cluster
        .status(first_leader)
        .map_or(0, |s| s.commit_index.value());

    // 3. Crash the leader and force a failover.
    cluster.crash(first_leader);
    let second_leader = await_leader(&mut cluster, Some(first_leader));

    // 4. Replicate the second half under the new leader.
    for _ in 0..(orders - half) {
        let _ = cluster.submit(order(&mut rng));
        cluster.run(2);
    }
    cluster.run(30);
    let committed_after = cluster
        .status(second_leader)
        .map_or(0, |s| s.commit_index.value());

    // 5. Verify every surviving replica converged.
    let digests: Vec<u64> = (0..nodes)
        .filter(|&i| cluster.is_live(NodeId(i)))
        .filter_map(|i| cluster.digest(NodeId(i)))
        .collect();
    let replicas_consistent = digests.windows(2).all(|w| w[0] == w[1]);
    let trades = cluster.trades(second_leader).unwrap_or(0);

    DemoReport {
        nodes,
        first_leader: first_leader.value(),
        committed_before,
        second_leader: second_leader.value(),
        committed_after,
        trades,
        replicas_consistent,
        messages: cluster.delivered(),
    }
}
