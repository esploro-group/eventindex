# Deployment

EventIndex is pre-1.0. What ships today is suitable for local evaluation,
demos and development, not for production use.

!!! warning "Read before exposing anything"
    - `eventindex-api` serves an **in-memory demo dataset** and has **no
      authentication**. Anyone who can reach the port can read every portfolio
      and submit order tickets.
    - Order endpoints acknowledge tickets but do not route them anywhere.
      Venue connectivity is simulated.
    - Keep the API bound to `127.0.0.1` (the default), or put it behind your
      own authenticating reverse proxy if it must be reachable from elsewhere.

## Container images

CI builds two images from the repository `Dockerfile` on every push to `main`
and on `v*` tags (see `.github/workflows/ci.yml`):

| Image | Dockerfile target | Runs |
|---|---|---|
| `ghcr.io/esploro-group/eventindex` | `runtime` | `eventindex-api --host 0.0.0.0 --port 8080` (also contains `eventindex` and `eventindex-mcp`) |
| `ghcr.io/esploro-group/eventindex-mcp` | `mcp` | `eventindex-mcp` over stdio |

!!! note "Images are not public yet"
    The ghcr.io packages are still private, so `docker pull` from outside the
    project fails with `denied`. Until they are published, build the image
    from a clone instead: `docker build --target runtime -t eventindex .`
    and run `eventindex` in place of the `ghcr.io/...` name.

Tags follow `docker/metadata-action`: `sha-<short>`, the branch name, the
semver version for tags, and `latest` on the default branch.

### Terminal API

```bash
docker run --rm -p 127.0.0.1:8080:8080 ghcr.io/esploro-group/eventindex:latest
curl -s localhost:8080/health
```

Details of the `runtime` image:

- Runs as the unprivileged user `eventindex`, working directory `/app`.
- `EXPOSE 8080`; `RUST_LOG=info` by default.
- `HEALTHCHECK` runs `curl -fsS http://127.0.0.1:8080/health` every 30 s.
- The repository's `eventindex.toml` is copied to `/app/config/config.toml`.
  `eventindex-api` does not read it; it is there for the orchestrator:

```bash
docker run --rm ghcr.io/esploro-group/eventindex:latest \
  eventindex --config /app/config/config.toml
```

### MCP server

```bash
docker run -i --rm ghcr.io/esploro-group/eventindex-mcp:latest
```

The MCP image has no network listener; it speaks MCP on stdin/stdout and logs
to stderr (`RUST_LOG=warn`). See [MCP server](../integrations/mcp.md) for
client configuration.

### Building locally

```bash
docker build --target runtime -t eventindex .
docker build --target mcp -t eventindex-mcp .
```

## Running from source

```bash
cargo build --release --bin eventindex --bin eventindex-api --bin eventindex-mcp

./target/release/eventindex-api                 # 127.0.0.1:8080
./target/release/eventindex-api --host 0.0.0.0 --port 9000
./target/release/eventindex --config eventindex.toml
```

`eventindex-api` reads `--host`/`API_HOST` and `--port`/`API_PORT`. The
orchestrator reads `eventindex.toml`; if the file does not exist it writes a
default one. All settings are described in
[Configuration](../getting-started/configuration.md).

## State on disk

`eventindex-api` and `eventindex-mcp` keep everything in memory; restarting
them resets the demo dataset.

When the orchestrator loads `eventindex.toml` it creates the directories named
in `[storage]` (`sled_path`, `parquet_export_path`), `[crypto].keystore_path`
and `[modules.reporting].output_path` if they are missing. Back these up like
any other application data if you use them.
