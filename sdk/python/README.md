# eventindex-client

Typed, dependency-free Python client for the [EventIndex](https://github.com/esploro-group/eventindex)
terminal REST API, with optional DuckDB/Parquet export helpers.

```bash
pip install "./sdk/python[analytics]"   # from a checkout of esploro-group/eventindex
```

```python
from eventindex_client import EventIndexClient

client = EventIndexClient("http://127.0.0.1:8080")
summary = client.get_portfolio_summary("HEDGE-PHARMA-001")
print(summary.total_positions, summary.unhedged_value)
```

```python
from eventindex_client.export import to_duckdb, to_parquet

con = to_duckdb(client)            # surfaces, market_snapshots, positions, exposures
to_parquet(client, "export/")      # one Parquet file per table
```

Start a local server with `cargo run -p api-gateway --bin eventindex-api`.
If the server requires an API key, pass `token=...` or set
`EVENTINDEX_API_TOKEN`; the client sends it as `Authorization: Bearer <key>`.
See the [documentation](https://github.com/esploro-group/eventindex/blob/main/documentation/docs/integrations/python.md) for the full method list.

## Tests

```bash
cargo build -p api-gateway --bin eventindex-api   # from the repository root
uv run --extra dev pytest
```

Licensed under MIT.
