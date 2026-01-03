# Installation

This guide covers the different ways to install and run EventIndex.

## Prerequisites

Before installing EventIndex, ensure you have:

- **Linux** (Ubuntu 20.04+ or Debian 11+ recommended)
- **4 GB RAM** minimum (16 GB recommended for production)
- **10 GB disk space** minimum
- **Docker** (for containerized deployment) or **Rust 1.82+** (for building from source)

## Docker Installation (Recommended)

The fastest way to get started is using Docker:

```bash
# Pull the latest image
docker pull ghcr.io/skelf-research/eventindex:latest

# Run with default configuration
docker run -d \
  --name eventindex \
  -p 8080:8080 \
  -p 9090:9090 \
  -v eventindex-data:/app/data \
  ghcr.io/skelf-research/eventindex:latest
```

### Docker Compose

For production deployments, use Docker Compose:

```yaml
version: '3.8'

services:
  eventindex:
    image: ghcr.io/skelf-research/eventindex:latest
    container_name: eventindex
    ports:
      - "8080:8080"   # API Gateway
      - "9090:9090"   # Metrics
    volumes:
      - eventindex-data:/app/data
      - ./config:/app/config:ro
    environment:
      - RUST_LOG=info
      - EVENTINDEX_NODE_ID=00000000-0000-0000-0000-000000000001
    restart: unless-stopped
    healthcheck:
      test: ["CMD", "curl", "-f", "http://localhost:8080/health"]
      interval: 30s
      timeout: 10s
      retries: 3

volumes:
  eventindex-data:
```

Save as `docker-compose.yml` and run:

```bash
docker compose up -d
```

## Building from Source

### Install Rust

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source ~/.cargo/env
rustup default stable
```

### Clone and Build

```bash
# Clone the repository
git clone https://github.com/Skelf-Research/eventindex.git
cd eventindex

# Build release binary
cargo build --release

# The binary is at target/release/eventindex
```

### Install System Dependencies

On Ubuntu/Debian:

```bash
sudo apt-get update
sudo apt-get install -y \
  pkg-config \
  libssl-dev \
  cmake \
  build-essential
```

## Binary Installation

Download pre-built binaries from the [releases page](https://github.com/Skelf-Research/eventindex/releases):

```bash
# Download the latest release
curl -LO https://github.com/Skelf-Research/eventindex/releases/latest/download/eventindex-linux-amd64.tar.gz

# Extract
tar -xzf eventindex-linux-amd64.tar.gz

# Move to PATH
sudo mv eventindex /usr/local/bin/

# Verify installation
eventindex --version
```

## Verify Installation

After installation, verify EventIndex is running correctly:

```bash
# Check health endpoint
curl http://localhost:8080/health
```

Expected response:

```json
{
  "status": "healthy",
  "version": "0.1.0",
  "uptime_secs": 42
}
```

## Next Steps

- [Quickstart Guide](quickstart.md) - Run your first trade
- [Configuration Reference](configuration.md) - Customize your deployment
- [Architecture Overview](../architecture/overview.md) - Understand the system
