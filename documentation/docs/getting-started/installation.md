# Installation

This guide covers the different ways to install and run EventIndex.

## Prerequisites

- **Linux or macOS** with a recent **stable Rust** toolchain (CI builds with
  `dtolnay/rust-toolchain@stable`), or
- **Docker**, to run the published container images.

The first source build compiles DuckDB and Lua from source; allow several
minutes and a few GB of disk for `target/`.

## Docker

CI (`.github/workflows/ci.yml`) is set up to publish two images to GitHub
Container Registry on pushes to `main` and `v*` tags:

| Image | Dockerfile target | Runs |
|---|---|---|
| `ghcr.io/esploro-group/eventindex` | `runtime` | `eventindex-api --host 0.0.0.0 --port 8080` with `EVENTINDEX_API_AUTH=static-token` (also contains `eventindex` and `eventindex-mcp`) |
| `ghcr.io/esploro-group/eventindex-mcp` | `mcp` | `eventindex-mcp` over stdio |

```bash
export EVENTINDEX_API_TOKEN=$(openssl rand -hex 32)
docker run --rm -p 127.0.0.1:8080:8080 -e EVENTINDEX_API_TOKEN \
  ghcr.io/esploro-group/eventindex:latest
curl -s -H "Authorization: Bearer $EVENTINDEX_API_TOKEN" \
  localhost:8080/api/v1/portfolio/HEDGE-PHARMA-001/summary
```

!!! note "Images are not public yet"
    The ghcr.io packages are still private, so `docker pull` from outside the
    project fails with `denied`. Until they are published, build the image
    from a clone instead: `docker build --target runtime -t eventindex .`
    and run `eventindex` in place of the `ghcr.io/...` name.

The image requires an API key: it will not start without `EVENTINDEX_API_TOKEN`
or a mounted token file named by `EVENTINDEX_API_TOKEN_FILE` (see
[Authentication](../api/authentication.md)). It serves an in-memory demo
dataset over plain HTTP, so the example still publishes the port on
`127.0.0.1` only. The image has a `HEALTHCHECK` that calls `GET /health`,
which needs no key.

To build the images locally:

```bash
docker build --target runtime -t eventindex .
docker build --target mcp -t eventindex-mcp .
```

See [Deployment](../operations/deployment.md) for more.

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
git clone https://github.com/esploro-group/eventindex.git
cd eventindex

# Build the three binaries
cargo build --release --bin eventindex --bin eventindex-api --bin eventindex-mcp

# Binaries: target/release/eventindex (orchestrator),
#           target/release/eventindex-api (terminal REST API),
#           target/release/eventindex-mcp (MCP server)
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

Pre-built release binaries are not published yet. Build from source as above,
or use the container images that CI publishes from `main`.

## Verify Installation

Start the terminal API (`./target/release/eventindex-api`, or the Docker command above) and check it responds:

```bash
# Check health endpoint
curl http://localhost:8080/health
```

Expected response:

```json
{
  "status": "healthy",
  "version": "0.1.0",
  "uptime_seconds": 0
}
```

`uptime_seconds` is not tracked yet and is always `0`.

## Next Steps

- [Quickstart Guide](quickstart.md) - Query a portfolio and connect an agent over MCP
- [Configuration Reference](configuration.md) - Flags, environment variables and `eventindex.toml`
- [Architecture Overview](../architecture/overview.md) - Understand the system
