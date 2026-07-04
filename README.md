# RaftBook

[![CI](https://img.shields.io/badge/CI-fmt%20%2B%20clippy%20%2B%20test-brightgreen)](.github/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/rust-1.89%2B-orange)](rust-toolchain.toml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](Cargo.toml)
[![Unsafe](https://img.shields.io/badge/unsafe-forbidden-success)](#)
[![Tests](https://img.shields.io/badge/tests-45%20passing-brightgreen)](#test-results)

A **Raft-replicated, fault-tolerant matching engine**. RaftBook implements the
Raft consensus algorithm — leader election, log replication, and commit — over a
pluggable, deterministic state machine. The bundled machine is a price-time order
book, so the cluster behaves as a **single matching engine that survives node
failures** without losing a trade or diverging.

> Third in a series with [MatchCore](../MatchCore) (the deterministic CLOB spine)
> and [OrderGateway](../OrderGateway) (the resilient edge). RaftBook makes the
> core itself highly available.

## Table of Contents

- [Why](#why)
- [Architecture](#architecture)
- [How consensus works here](#how-consensus-works-here)
- [Leader failover](#leader-failover)
- [Determinism & safety](#determinism--safety)
- [Complexity](#complexity)
- [Quickstart](#quickstart)
- [GraphQL API](#graphql-api)
- [Failover demo](#failover-demo)
- [Test results](#test-results)
- [Observability](#observability)
- [Project layout](#project-layout)

## Why

A single matching engine is a single point of failure. Replicating it naively
(active-active) causes divergence: two nodes can accept conflicting orders.
Raft solves this by electing **one leader** that orders all writes into a
replicated log; followers apply the *same* log in the *same* order, so every
replica reaches byte-identical state. If the leader dies, the survivors elect a
new one and continue — no trade is lost, no order is double-matched.

## Architecture

Seven-crate hexagonal workspace; the consensus core is pure and I/O-free.

```mermaid
flowchart TD
    Client[Trading client] -->|GraphQL| API[raftbook-api]
    API --> Infra[raftbook-infra: cluster driver]
    Infra --> Core[raftbook-core: RaftNode + log + consensus]
    Core -->|StateMachine port| Machine[MatchingMachine: price-time book]
    API --> AI[raftbook-ai: cluster-health advisor]
    Types[raftbook-types] --- Core
    Types --- Infra
    Resil[raftbook-resilience] --- AI
    Node[raftbook-node: composition root] --> API
    Node --> Infra
```

The consensus core is a **pure state-transition function**: it owns no timers and
does no I/O. It is driven by `tick()` (logical time) and `step(msg)` (an inbound
message), each returning the messages to send. That makes elections, replication,
and failover fully reproducible in tests.

## How consensus works here

```mermaid
sequenceDiagram
    participant L as Leader
    participant F1 as Follower 1
    participant F2 as Follower 2
    Note over L,F2: client submits an order to the leader
    L->>L: append to local log (uncommitted)
    L->>F1: AppendEntries(entry, prevLogIndex/Term)
    L->>F2: AppendEntries(entry, prevLogIndex/Term)
    F1-->>L: ack(matchIndex)
    F2-->>L: ack(matchIndex)
    Note over L: majority acked -> commit
    L->>L: apply(entry) to matching machine
    L->>F1: AppendEntries(leaderCommit)
    F1->>F1: apply(entry) to matching machine
```

A committed entry is one replicated to a **majority (quorum)**. Only then does the
leader apply it to the state machine and produce fills. Followers apply once the
leader advertises the new commit index.

## Leader failover

```mermaid
stateDiagram-v2
    [*] --> Follower
    Follower --> Candidate: election timeout
    Candidate --> Leader: wins quorum of votes
    Candidate --> Follower: sees higher term
    Leader --> Follower: sees higher term
    Candidate --> Candidate: split vote, retry next term
```

Election timeouts are **staggered by node id** (no RNG required) to make split
votes unlikely. When the leader crashes, followers stop hearing heartbeats, time
out, and one wins the next term — automatically.

## Determinism & safety

- **Deterministic state machine.** `MatchingMachine` uses `BTreeMap` price levels
  and `VecDeque` FIFO queues; iteration order is fixed, so applying the same log
  yields the same fills on every node.
- **Digest verification.** Each node exposes an FNV digest of its book + counters.
  The demo and tests assert all surviving replicas share one digest.
- **Raft safety rules** implemented: election restriction (up-to-date log wins the
  vote), commit only current-term entries by majority, log-conflict truncation.

## Complexity

| Operation | Time | Space | Notes |
|---|---|---|---|
| `submit` (leader append) | O(1) | O(1) | push to log tail |
| `AppendEntries` apply | O(k) | O(k) | k = entries in the batch |
| `advance_commit` | O(n) | O(1) | n = cluster size (match-index scan) |
| `machine.apply` (order) | O(log P + m) | O(1) | P = price levels, m = fills produced |
| leader election | O(n) msgs | O(1) | one round-trip to a quorum |

## Quickstart

```bash
# Build and test (includes election, replication, and failover simulations)
cargo test --workspace --all-features

# Run the deterministic failover demo
cargo run --release -p raftbook-node -- demo --nodes 5 --orders 200

# Run the GraphQL server over a live 5-node cluster (:8082)
cargo run -p raftbook-node -- serve --nodes 5
```

## GraphQL API

`async-graphql` 7, depth 12 / complexity 512 limits.

Queries: `apiVersion`, `leader`, `nodes`, `nodeStatus(nodeId)`, `machineDigest(nodeId)`, `clusterHealth`.

Mutations: `submitOrder(order)`, `crashNode(nodeId)`, `restartNode(nodeId)`.

```graphql
query { leader nodes { id role term commitIndex } }

mutation {
  submitOrder(order: {
    client: "acct-1", symbol: "SOL-USDC", side: BUY, price: 1000, quantity: 5
  }) { accepted logIndex error }
}

# Trigger a failover, then watch a new leader emerge
mutation { crashNode(nodeId: 0) }
query { clusterHealth { summary level action } }
```

## Failover demo

Real output — a 5-node cluster elects a leader, replicates 100 orders, loses its
leader, re-elects, replicates 100 more, and verifies convergence:

```text
--- RaftBook failover demo ---
cluster size        : 5
first leader        : n0
committed (pre)     : 100
=> crashed n0 (leader)
re-elected leader   : n1
committed (post)    : 200
replicated trades   : 121
messages delivered  : 1068
replicas consistent : YES (identical digests)
```

The leader crashed mid-workload; the cluster **re-elected `n1`, kept committing,
and every surviving replica ended with an identical state-machine digest** — no
lost or divergent trades.

## Test results

```text
cargo test --workspace --all-features
  raftbook-types         10 passed
  raftbook-resilience     8 passed
  raftbook-core          17 passed   (log, machine, node transitions, config)
  raftbook-ai             5 passed
  raftbook-infra          4 passed   (election, replication, failover sims)
  raftbook-api            1 passed
  --------------------------------------
  total                  45 passed; 0 failed
```

## Observability

- Structured JSON logs via `tracing` (leader changes, crashes, restarts).
- Prometheus metrics at `/metrics`; liveness at `/health`.
- `docker compose --profile monitoring up` starts Prometheus scraping the node.

## Project layout

```text
crates/
  raftbook-types       # ids, terms, log entries, commands, RPC messages (no I/O)
  raftbook-resilience  # clock, timeout, retry, rate limiter, breaker
  raftbook-core        # RaftNode consensus + log + deterministic matching machine
  raftbook-ai          # heuristic + optional LLM cluster-health advisor
  raftbook-infra       # deterministic cluster simulator + async driver (failover)
  raftbook-api         # async-graphql schema
  raftbook-node        # composition root: axum server, CLI, failover demo, bench
```

## License

Apache-2.0. Author: Abhijeet Ashok Muneshwar.
