# API Examples

Worked requests against a local `eventindex-api` and its demo dataset. Start
the server first:

```bash
cargo run -p api-gateway --bin eventindex-api -- --port 8080
```

Every path below is in
[`openapi/eventindex.openapi.yaml`](../integrations/openapi.md). See the
[REST API reference](rest-api.md) for field definitions.

## curl

These calls are for a local server started without a key. If the server
requires one (`EVENTINDEX_API_TOKEN` or `--token-file`, and always in the
container image), add the header to every call except `/health`:

```bash
alias curl='curl -H "Authorization: Bearer $EVENTINDEX_API_TOKEN"'
```

### Health and discovery

```bash
curl -s localhost:8080/health
curl -s localhost:8080/api/v1/hedgers
curl -s localhost:8080/api/v1/surfaces
```

### A hedger's book

```bash
H=HEDGE-PHARMA-001
curl -s localhost:8080/api/v1/portfolio/$H/summary
curl -s localhost:8080/api/v1/portfolio/$H/positions
curl -s localhost:8080/api/v1/portfolio/$H/exposures
curl -s localhost:8080/api/v1/portfolio/$H/crr
curl -s localhost:8080/api/v1/portfolio/$H/routing
curl -s localhost:8080/api/v1/portfolio/$H/timeline
```

### Market snapshot

```bash
curl -s localhost:8080/api/v1/surfaces/FDA-APPROVAL-XYZ/market
```

### Order ticket (compliance-checked, acknowledged, not routed)

```bash
curl -s -X POST localhost:8080/api/v1/portfolio/HEDGE-PHARMA-001/orders \
  -H 'Content-Type: application/json' \
  -d '{
        "surface_id": "CPI-PRINT-Q1",
        "side": "Buy",
        "order_type": "Limit",
        "quantity": 1000,
        "price": 0.57,
        "time_in_force": "GTC",
        "routing": {"SpecificVenue": {"venue_id": "sim-venue"}}
      }'
```

Returns `202 Accepted` with an `order_id` and the compliance check's result.
The same ticket on `FDA-APPROVAL-XYZ` returns `422`: the demo hedger already
holds the position limit there. Cancel with the `order_id` you got back; an id
the server did not accept returns `404`:

```bash
curl -s -X DELETE \
  localhost:8080/api/v1/portfolio/HEDGE-PHARMA-001/orders/<order_id>
```

### Analytics

The analytics store is seeded with simulated price history for
`FDA-DRUG-001` and `CPI-2024-Q1`.

```bash
curl -s localhost:8080/api/v1/analytics/stats
curl -s localhost:8080/api/v1/analytics/prices/FDA-DRUG-001/latest
curl -s "localhost:8080/api/v1/analytics/prices/FDA-DRUG-001/ohlcv?resolution=minute&lookback_hours=6"
curl -s "localhost:8080/api/v1/analytics/prices/FDA-DRUG-001/vwap?lookback_hours=24"
curl -s "localhost:8080/api/v1/analytics/correlation?surfaces=FDA-DRUG-001,CPI-2024-Q1"
curl -s "localhost:8080/api/v1/analytics/probability/FDA-DRUG-001?resolution_date=2027-06-30T00:00:00Z&surface_type=fda"
curl -s "localhost:8080/api/v1/analytics/heatmap/FDA-DRUG-001?resolution_date=2027-06-30T00:00:00Z&surface_type=fda"
```

## Python

Use the typed client in `sdk/python` rather than hand-rolled requests; see
[Python SDK & DuckDB](../integrations/python.md).

```python
from eventindex_client import EventIndexClient, EventIndexError

client = EventIndexClient("http://127.0.0.1:8080")

summary = client.get_portfolio_summary("HEDGE-PHARMA-001")
print(summary.total_positions, summary.unhedged_value)

for exposure in client.get_exposures("HEDGE-PHARMA-001"):
    print(exposure.exposure_id, exposure.priority, exposure.expected_impact)

try:
    client.get_portfolio_summary("NO-SUCH-HEDGER")
except EventIndexError as err:
    print(err.status, err.body)   # 404 and the error envelope
```

`examples/python/treasury_report.py` is a runnable end-to-end example that
lands the book in DuckDB.

## Other languages

Generate a client from the OpenAPI spec; see [OpenAPI](../integrations/openapi.md).
