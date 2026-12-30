# Quickstart

Run the terminal API and the MCP server locally, against the bundled demo
dataset.

!!! note "Demo dataset"
    `eventindex-api` and `eventindex-mcp` start with one hedger
    (`HEDGE-PHARMA-001`), five surfaces and three market snapshots held in
    memory. Order endpoints acknowledge tickets but do not route them to any
    venue; venue connectivity in EventIndex is simulated.

## 1. Build

```bash
git clone https://github.com/esploro-group/eventindex
cd eventindex
cargo build --bin eventindex-api --bin eventindex-mcp
```

The first build compiles DuckDB and Lua from source and takes several minutes.

## 2. Start the terminal API

```bash
./target/debug/eventindex-api --port 8080
```

```bash
curl -s localhost:8080/health
# {"status":"healthy","version":"0.1.0","uptime_seconds":0}
```

## 3. Query a hedger's book

```bash
curl -s localhost:8080/api/v1/portfolio/HEDGE-PHARMA-001/summary
curl -s localhost:8080/api/v1/portfolio/HEDGE-PHARMA-001/exposures
curl -s localhost:8080/api/v1/surfaces
curl -s localhost:8080/api/v1/surfaces/FDA-APPROVAL-XYZ/market
```

The full route list is in [REST API](../api/rest-api.md) and
[`openapi/eventindex.openapi.yaml`](../integrations/openapi.md).

## 4. Connect an agent over MCP

```bash
claude mcp add eventindex -- "$PWD/target/debug/eventindex-mcp"
```

Then ask, for example: *"Which of HEDGE-PHARMA-001's unhedged exposures has the
largest probability-weighted impact, and would a US tier-1 buy of 1,000
contracts on FDA-APPROVAL-XYZ pass pre-trade compliance?"*

Other clients (Claude Desktop, Cursor, VS Code) are covered in
[MCP server](../integrations/mcp.md).

## 5. Pull the book into DuckDB (optional)

```bash
uv run --with ./sdk/python --with duckdb examples/python/treasury_report.py
```

## Docker

```bash
export EVENTINDEX_API_TOKEN=$(openssl rand -hex 32)
docker run --rm -p 127.0.0.1:8080:8080 -e EVENTINDEX_API_TOKEN \
  ghcr.io/esploro-group/eventindex:latest
curl -s -H "Authorization: Bearer $EVENTINDEX_API_TOKEN" \
  localhost:8080/api/v1/portfolio/HEDGE-PHARMA-001/summary
```

The image requires an API key; every route except `/health` needs it. The
Python SDK and examples read the same `EVENTINDEX_API_TOKEN` variable. See
[Authentication](../api/authentication.md).

!!! note "Images are not public yet"
    The ghcr.io packages are still private, so `docker pull` from outside the
    project fails with `denied`. Until they are published, build the image
    from a clone instead: `docker build --target runtime -t eventindex .`
    and run `eventindex` in place of the `ghcr.io/...` name.

See [Installation](installation.md) for the published images.
