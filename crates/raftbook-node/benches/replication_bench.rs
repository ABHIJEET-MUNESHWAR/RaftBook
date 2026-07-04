//! Criterion benchmark for the replication + apply hot path.

use criterion::{criterion_group, criterion_main, Criterion};

use raftbook_infra::SimCluster;
use raftbook_types::{ClientId, Command, Side, Symbol};

fn command(i: u64) -> Command {
    Command {
        client: ClientId::new(format!("acct-{}", i % 8)).expect("non-empty"),
        symbol: Symbol::new("SOL-USDC").expect("non-empty"),
        side: if i & 1 == 0 { Side::Buy } else { Side::Sell },
        price: 100 + (i % 5),
        quantity: 1 + (i % 4),
    }
}

fn bench_replication(c: &mut Criterion) {
    c.bench_function("replicate_and_commit_5node", |b| {
        b.iter_batched(
            || {
                let mut cluster = SimCluster::new(5);
                // Warm up to elect a leader.
                for _ in 0..200 {
                    cluster.tick();
                    if cluster.leader().is_some() {
                        break;
                    }
                }
                cluster
            },
            |mut cluster| {
                for i in 0..64 {
                    let _ = cluster.submit(command(i));
                    cluster.run(2);
                }
                cluster.run(20);
            },
            criterion::BatchSize::SmallInput,
        );
    });
}

criterion_group!(benches, bench_replication);
criterion_main!(benches);
