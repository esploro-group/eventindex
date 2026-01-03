# Build stage
FROM rust:1.82-slim-bullseye AS builder

WORKDIR /app

# Install build dependencies
RUN apt-get update && apt-get install -y \
    pkg-config \
    libssl-dev \
    cmake \
    build-essential \
    && rm -rf /var/lib/apt/lists/*

# Copy workspace files
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates

# Build release binary
RUN cargo build --release --bin eventindex

# Runtime stage
FROM debian:bullseye-slim

WORKDIR /app

# Install runtime dependencies
RUN apt-get update && apt-get install -y \
    ca-certificates \
    libssl1.1 \
    && rm -rf /var/lib/apt/lists/*

# Create non-root user
RUN useradd -r -s /bin/false eventindex

# Copy binary from builder
COPY --from=builder /app/target/release/eventindex /usr/local/bin/eventindex

# Create data directories
RUN mkdir -p /app/data /app/config && \
    chown -R eventindex:eventindex /app

USER eventindex

# Environment configuration
ENV RUST_LOG=info
ENV EVENTINDEX_CONFIG=/app/config/config.toml

# Expose ports
# API Gateway
EXPOSE 8080
# Metrics
EXPOSE 9090
# Internal messaging
EXPOSE 16000-16010

# Health check
HEALTHCHECK --interval=30s --timeout=10s --start-period=5s --retries=3 \
    CMD curl -f http://localhost:8080/health || exit 1

# Default command
ENTRYPOINT ["/usr/local/bin/eventindex"]
CMD ["--config", "/app/config/config.toml"]
