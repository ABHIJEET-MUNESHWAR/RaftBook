# syntax=docker/dockerfile:1

# ---- Build stage ----
FROM rust:1.89-slim AS builder
WORKDIR /app

# Cache dependencies first.
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release --bin raftbook-node

# ---- Runtime stage ----
FROM debian:bookworm-slim AS runtime
RUN groupadd --gid 10001 raftbook \
    && useradd --uid 10001 --gid 10001 --no-create-home --shell /usr/sbin/nologin raftbook
COPY --from=builder /app/target/release/raftbook-node /usr/local/bin/raftbook-node
USER 10001:10001
EXPOSE 8082
ENV RAFTBOOK_ADDR=0.0.0.0:8082
ENTRYPOINT ["/usr/local/bin/raftbook-node"]
CMD ["serve"]
