-- RaftBook persistent log (optional durability adapter).
--
-- The reference cluster keeps its replicated log in memory; this schema backs
-- an optional Postgres-backed log for durable, restart-safe replication. The
-- log is partitioned by term so that compaction and archival of old terms stay
-- index-friendly and never lock the active tail.

CREATE TABLE IF NOT EXISTS raft_log (
    node_id    BIGINT   NOT NULL,
    term       BIGINT   NOT NULL,
    log_index  BIGINT   NOT NULL,
    -- Serialized command payload (client, symbol, side, price, quantity).
    command    JSONB    NOT NULL,
    committed  BOOLEAN  NOT NULL DEFAULT false,
    PRIMARY KEY (node_id, log_index, term)
) PARTITION BY RANGE (term);

-- Default catch-all partition; create per-term partitions in production.
CREATE TABLE IF NOT EXISTS raft_log_default
    PARTITION OF raft_log DEFAULT;

CREATE INDEX IF NOT EXISTS idx_raft_log_commit
    ON raft_log (node_id, log_index)
    WHERE committed = false;

-- Durable per-node persistent state (currentTerm, votedFor) required by Raft
-- to survive restarts without violating the election-safety property.
CREATE TABLE IF NOT EXISTS raft_state (
    node_id       BIGINT NOT NULL PRIMARY KEY,
    current_term  BIGINT NOT NULL DEFAULT 0,
    voted_for     BIGINT
);
