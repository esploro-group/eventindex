# Examples

## Events file (`events.json`, `events.csv`)

The same three sample events in both formats that `--events` reads. The dates and sources are placeholders:

```bash
cargo run -p api-gateway --bin eventindex-api -- --events examples/events.json
curl -s localhost:8080/api/v1/surfaces
```

## Python

### Treasury report (`python/treasury_report.py`)

The Python examples send `EVENTINDEX_API_TOKEN` as the API key when it is set, so they work against a server started with a key (for example the container image).

Pulls a hedger's portfolio from `eventindex-api`, summarizes unhedged exposures in DuckDB, and writes Parquet files:

```bash
cargo run -p api-gateway --bin eventindex-api &
uv run --with ./sdk/python --with duckdb examples/python/treasury_report.py
```

### Governed hedge order (`python/governed_hedge.py`)

Asks [closegate](https://github.com/esploro-group/closegate)'s tool-call gate (`POST /gate/tool-call`) before calling `EventIndexClient.submit_order`. Orders above the configured notional threshold are held for human sign-off (exit `2`, printing the `request_id` and `closegate-engine toolgate approve` command); denials or gate errors fail closed (exit `1`) without submitting anything.

```bash
export CLOSEGATE_TOOL_GATE_MAP=$PWD/examples/python/closegate-tool-gate.yaml
closegate-engine toolgate check "$CLOSEGATE_TOOL_GATE_MAP"
closegate-engine mcp serve --transport http --port 8001 &
cargo run --locked --bin eventindex-api &
CLOSEGATE_GATE_URL=http://127.0.0.1:8001 python examples/python/governed_hedge.py
```
