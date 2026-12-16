# Analytics

Market analytics for event-risk surfaces live in two crates:

- **`analytics`**: price storage behind the `AnalyticsStore` trait, OHLCV,
  TWAP/VWAP, volume profiles, cross-surface correlation, implied-probability
  curves and delta-of-delay heatmaps. The terminal API's
  `/api/v1/analytics/*` routes are served from this crate.
- **`data-engine`**: Parquet export and DuckDB queries over exported files,
  plus system-state snapshots, for server-side pipelines.

!!! note "Sample data"
    `eventindex-api` serves analytics from an in-memory `MemoryStore` seeded
    with 100 simulated price observations each for `FDA-DRUG-001` and
    `CPI-2024-Q1` (source `sim-venue`). These ids differ from the portfolio
    surfaces under `/api/v1/surfaces`. There is no live market feed.

## REST endpoints

All routes are `GET` and return the standard
`{ "success", "data" | "error", "timestamp" }` envelope. The authoritative
contract is
[`openapi/eventindex.openapi.yaml`](../integrations/openapi.md).

| Path | Returns | Query parameters |
|------|---------|------------------|
| `/api/v1/analytics/prices/{surface_id}` | Price history (`prices`, `from`, `to`, `count`) | `from`, `to`, `lookback_hours` |
| `/api/v1/analytics/prices/{surface_id}/latest` | Latest observation | none |
| `/api/v1/analytics/prices/{surface_id}/ohlcv` | OHLCV bars | time range, `resolution` |
| `/api/v1/analytics/prices/{surface_id}/twap` | TWAP as a number | time range |
| `/api/v1/analytics/prices/{surface_id}/vwap` | VWAP as a number | time range |
| `/api/v1/analytics/prices/{surface_id}/volume-profile` | Volume profile, 20 price buckets | time range |
| `/api/v1/analytics/probability/{surface_id}` | Implied probability curve | `resolution_date` (required), `surface_type` |
| `/api/v1/analytics/heatmap/{surface_id}` | Delta-of-delay heatmap | `resolution_date` (required), `surface_type` |
| `/api/v1/analytics/correlation` | Correlation matrix | `surfaces` (comma-separated, at least two), time range |
| `/api/v1/analytics/stats` | Store statistics | none |

Time range: `from` and `to` are RFC 3339 timestamps; `to` defaults to now
and, when `from` is absent, the window is the last `lookback_hours` hours
(default 24).

TWAP includes both endpoints of the requested time range. Each mid
is weighted by the time until the next observation. The final mid holds
until `to`. Averaging starts at the first observation in the window, so
earlier prices do not carry over. If all observations fall at `to`, the
last mid is returned. An empty range returns `AnalyticsError::NotFound`.

`resolution` for OHLCV is one of `second`, `minute` (default), `5min`,
`15min`, `hour`, `4hour`, `day`, `week`. `surface_type` is one of `fda`,
`clinical`, `earnings`, `economic`, `regulatory`; anything else uses a
generic model.

```bash
curl -s "localhost:8080/api/v1/analytics/prices/FDA-DRUG-001/ohlcv?resolution=5min"
curl -s "localhost:8080/api/v1/analytics/prices/FDA-DRUG-001/vwap?lookback_hours=6"
curl -s "localhost:8080/api/v1/analytics/correlation?surfaces=FDA-DRUG-001,CPI-2024-Q1"
curl -s "localhost:8080/api/v1/analytics/probability/FDA-DRUG-001?resolution_date=2026-06-30T00:00:00Z&surface_type=fda"
```

Handler errors (for example a bad `resolution`, an unparsable
`resolution_date`, fewer than two correlation surfaces, or no latest price)
return HTTP 404 with an error envelope.

## Probability curves

`ProbabilityCalculator` turns market prices into a `ProbabilityCurve`:
current `implied_probability`, a 95% confidence band
(`confidence_lower`/`confidence_upper`), `days_to_resolution`, and
`curve_points` projecting the probability forward. Methods
(`ProbabilityMethod`): `MarketPrice`, `VWAPAdjusted`, `Bayesian`, `Ensemble`,
exposed as `calculate_from_price`, `calculate_from_vwap`,
`calculate_bayesian`, `calculate_ensemble` and the store-backed
`calculate_from_store`.

```rust
use analytics::ProbabilityCalculator;
use chrono::{Duration, Utc};

let calc = ProbabilityCalculator::default();
let curve = calc.calculate_from_price("FDA-DRUG-001", 0.65, Utc::now() + Duration::days(30), Some(0.15));
println!("{:.1}%", curve.implied_probability * 100.0);
```

## Delta-of-delay heatmaps

`HeatmapGenerator` models how probability and dollar impact change if an
event's resolution slips. Each `HeatmapCell` has `delay_days`, `delta`
(change in probability), `dollar_impact` and `confidence`; the
`DeltaHeatmap` also reports `max_delta`, `min_delta` and `avg_delta`.
`HeatmapConfig` defaults to delays of up to 90 days in 7-day steps. The
`SurfaceType` (`FDAApproval`, `ClinicalTrial`, `Earnings`, `EconomicData`,
`Regulatory`, `Generic`) selects the delay model.

## Storage backends

| Backend | Notes |
|---------|-------|
| `MemoryStore` | Default (`memory-backend` feature); used by `eventindex-api` |
| `DuckDBStore` | Behind the `duckdb-backend` feature; `open(path)` or `in_memory()`, with `export_to_parquet(table, path)` |

`AnalyticsPipeline` / `StreamProcessor` process price streams into a store.

## Parquet and DuckDB (`data-engine`)

- `ParquetExporter` writes trades, orders and positions to Parquet
  (`export_trades`, `export_orders`, `export_positions`).
- `AnalyticsEngine` opens DuckDB over a Parquet directory
  (`register_parquet`, `register_parquet_glob`, `query_json`) and provides
  canned queries: `trade_volume_by_surface`, `trade_volume_by_hour`,
  `top_traders`, `order_fill_rates`, `order_latency_stats`,
  `position_summary`, `hedger_positions`, `risk_metrics`.
- `SnapshotManager` writes, lists, loads and verifies (`verify_snapshot`)
  rkyv-serialised system-state snapshots.

There is no HTTP endpoint for ad-hoc SQL or exports. To analyse the
terminal API's data in DuckDB or Parquet from Python, use the SDK helpers in
[Python SDK & DuckDB](../integrations/python.md).
