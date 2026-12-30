# Python SDK and DuckDB / Parquet export

`sdk/python` contains `eventindex-client`, a typed, dependency-free client for
the terminal REST API, plus optional helpers that land a hedger's book in
DuckDB or Parquet for analysts.

## Install

The package is not on PyPI yet; install it from the repository:

```bash
pip install "./sdk/python[analytics]"     # analytics extra pulls in duckdb
```

## Use

Start the API (`cargo run -p api-gateway --bin eventindex-api`), then:

```python
from eventindex_client import EventIndexClient

client = EventIndexClient("http://127.0.0.1:8080")
summary = client.get_portfolio_summary("HEDGE-PHARMA-001")
print(summary.total_positions, summary.unhedged_value)

for exposure in client.get_exposures("HEDGE-PHARMA-001"):
    print(exposure.exposure_id, exposure.priority, exposure.expected_impact)
```

| Method | Endpoint |
|---|---|
| `health()` | `GET /health` |
| `list_surfaces()` / `get_market(id)` | `GET /api/v1/surfaces`, `GET /api/v1/surfaces/{id}/market` |
| `list_hedgers()` | `GET /api/v1/hedgers` |
| `get_portfolio(h)` / `get_portfolio_summary(h)` / `get_crr(h)` | `GET /api/v1/portfolio/{h}[/summary|/crr]` |
| `get_positions(h)` / `get_exposures(h)` / `get_routing_controls(h)` / `get_timeline(h)` | `GET /api/v1/portfolio/{h}/...` |
| `submit_order(...)` / `cancel_order(h, id)` | `POST /api/v1/portfolio/{h}/orders`, `DELETE .../orders/{id}` |
| `analytics_stats()` / `price_history(id)` / `latest_price(id)` | `GET /api/v1/analytics/...` |

Errors raise `EventIndexError` with `.status` and `.body`.

If the server requires an API key, pass it as `token`, or set
`EVENTINDEX_API_TOKEN`, which the client reads when `token` is not given:

```python
client = EventIndexClient("http://127.0.0.1:8080", token=os.environ["EVENTINDEX_API_TOKEN"])
```

A missing or wrong key raises `EventIndexError` with status `401`; a key whose
role or hedger does not allow the call raises it with `403`. See
[Authentication](../api/authentication.md).

## DuckDB and Parquet

```python
from eventindex_client.export import to_duckdb, to_parquet

con = to_duckdb(client)                       # tables: surfaces, market_snapshots, positions, exposures
con.sql("SELECT priority, sum(estimated_impact * probability) FROM exposures GROUP BY 1").show()

to_parquet(client, "eventindex-export/")      # one .parquet file per table
```

A runnable version is in `examples/python/treasury_report.py`.

The Rust `data-engine` crate also has native Parquet export and DuckDB query
helpers (`crates/data-engine/src/analytics`) for server-side pipelines.

## Tests

```bash
cargo build -p api-gateway --bin eventindex-api
cd sdk/python && uv run --extra dev pytest
```

The test suite starts a real `eventindex-api` process on a free port.
