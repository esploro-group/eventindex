# syntax=docker/dockerfile:1

# ---------------------------------------------------------------------------
# Build stage: compiles all three binaries
#   eventindex      - orchestrator / module loader
#   eventindex-api  - terminal REST API (demo dataset)
#   eventindex-mcp  - MCP server (stdio)
# ---------------------------------------------------------------------------
FROM rust:1-slim-bookworm AS builder

WORKDIR /app

RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config \
    libssl-dev \
    cmake \
    build-essential \
    && rm -rf /var/lib/apt/lists/*

COPY Cargo.toml Cargo.lock ./
COPY crates ./crates

RUN cargo build --release --locked \
    --bin eventindex --bin eventindex-api --bin eventindex-mcp

# ---------------------------------------------------------------------------
# MCP image: ghcr.io/esploro-group/eventindex-mcp
#   docker run -i --rm ghcr.io/esploro-group/eventindex-mcp:<tag>
# ---------------------------------------------------------------------------
FROM debian:bookworm-slim AS mcp

LABEL org.opencontainers.image.source="https://github.com/esploro-group/eventindex" \
      org.opencontainers.image.description="EventIndex MCP server (stdio)" \
      org.opencontainers.image.licenses="MIT" \
      io.modelcontextprotocol.server.name="io.github.esploro-group/eventindex"

RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -r -s /bin/false eventindex

COPY --from=builder /app/target/release/eventindex-mcp /usr/local/bin/eventindex-mcp

USER eventindex
ENV RUST_LOG=warn
ENTRYPOINT ["/usr/local/bin/eventindex-mcp"]

# ---------------------------------------------------------------------------
# Default image: ghcr.io/esploro-group/eventindex
#   docker run -p 8080:8080 -e EVENTINDEX_API_TOKEN=<key> ghcr.io/esploro-group/eventindex:<tag>
# Serves the terminal REST API with API-key authentication (every route but
# /health needs `Authorization: Bearer <key>`); it refuses to start without a
# key. The orchestrator is available as `eventindex`.
# ---------------------------------------------------------------------------
FROM debian:bookworm-slim AS runtime

LABEL org.opencontainers.image.source="https://github.com/esploro-group/eventindex" \
      org.opencontainers.image.description="EventIndex event-risk hedging platform" \
      org.opencontainers.image.licenses="MIT"

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -r -s /bin/false eventindex

WORKDIR /app

COPY --from=builder /app/target/release/eventindex /usr/local/bin/eventindex
COPY --from=builder /app/target/release/eventindex-api /usr/local/bin/eventindex-api
COPY --from=builder /app/target/release/eventindex-mcp /usr/local/bin/eventindex-mcp
COPY eventindex.toml /app/config/config.toml

RUN mkdir -p /app/data && chown -R eventindex:eventindex /app

USER eventindex

ENV RUST_LOG=info
# Require an API key: set EVENTINDEX_API_TOKEN (at least 32 characters) or
# mount a token file and set EVENTINDEX_API_TOKEN_FILE.
ENV EVENTINDEX_API_AUTH=static-token

# Terminal REST API
EXPOSE 8080

HEALTHCHECK --interval=30s --timeout=10s --start-period=5s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8080/health || exit 1

CMD ["eventindex-api", "--host", "0.0.0.0", "--port", "8080"]
