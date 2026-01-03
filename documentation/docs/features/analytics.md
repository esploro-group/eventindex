# Analytics

The Analytics module provides comprehensive market analysis, probability calculations, and data export capabilities.

## Overview

Key capabilities:

- **Probability surfaces** - Real-time probability curves
- **Trading heatmaps** - Activity visualization
- **OHLCV data** - Standard market aggregations
- **TWAP/VWAP** - Time and volume-weighted prices
- **DuckDB queries** - Fast analytical queries
- **Parquet export** - Data science workflows

## Probability Surfaces

### What is a Probability Surface?

A probability surface shows the implied probability of each interval based on market prices:

```
Surface: temp-nyc-july

Interval     Price    Implied Probability
[0, 20)      0.05     5%
[20, 25)     0.20     20%
[25, 30)     0.45     45%
[30, 100)    0.30     30%
─────────────────────────────────
Total                 100%
```

### API Access

```http
GET /api/v1/analytics/probability/temp-nyc-july
```

Response:

```json
{
  "surface_id": "temp-nyc-july",
  "timestamp": "2024-07-01T12:00:00Z",
  "probabilities": [
    {"interval": {"lower": 0, "upper": 20}, "probability": 0.05},
    {"interval": {"lower": 20, "upper": 25}, "probability": 0.20},
    {"interval": {"lower": 25, "upper": 30}, "probability": 0.45},
    {"interval": {"lower": 30, "upper": 100}, "probability": 0.30}
  ],
  "expected_value": 26.5,
  "variance": 25.3
}
```

### Historical Probability

```http
GET /api/v1/analytics/probability/temp-nyc-july/history?from=2024-06-01&interval=1d
```

## Trading Heatmaps

### Activity Heatmap

Visualize trading activity by interval and time:

```http
GET /api/v1/analytics/heatmap/temp-nyc-july
```

Response:

```json
{
  "surface_id": "temp-nyc-july",
  "period": "24h",
  "heatmap": [
    {
      "interval": {"lower": 25, "upper": 30},
      "time_bucket": "2024-07-01T00:00:00Z",
      "volume": 5000,
      "trades": 120,
      "intensity": 0.85
    },
    {
      "interval": {"lower": 25, "upper": 30},
      "time_bucket": "2024-07-01T01:00:00Z",
      "volume": 3200,
      "trades": 85,
      "intensity": 0.62
    }
  ]
}
```

### Price Movement Heatmap

Shows price changes across intervals:

```http
GET /api/v1/analytics/heatmap/temp-nyc-july?type=price_change
```

## OHLCV Data

Standard market data aggregations:

### Query

```http
GET /api/v1/analytics/prices/temp-nyc-july/ohlcv?interval=1h&from=2024-07-01
```

Response:

```json
{
  "surface_id": "temp-nyc-july",
  "interval_spec": {"lower": 25, "upper": 30},
  "candles": [
    {
      "timestamp": "2024-07-01T12:00:00Z",
      "open": 0.45,
      "high": 0.48,
      "low": 0.44,
      "close": 0.47,
      "volume": 1500
    },
    {
      "timestamp": "2024-07-01T13:00:00Z",
      "open": 0.47,
      "high": 0.49,
      "low": 0.46,
      "close": 0.48,
      "volume": 1200
    }
  ]
}
```

### Intervals

| Interval | Description |
|----------|-------------|
| `1m` | 1 minute |
| `5m` | 5 minutes |
| `15m` | 15 minutes |
| `1h` | 1 hour |
| `4h` | 4 hours |
| `1d` | 1 day |

## TWAP / VWAP

### Time-Weighted Average Price

```http
GET /api/v1/analytics/prices/temp-nyc-july/twap?from=2024-07-01T00:00:00Z&to=2024-07-01T12:00:00Z
```

Response:

```json
{
  "surface_id": "temp-nyc-july",
  "interval": {"lower": 25, "upper": 30},
  "from": "2024-07-01T00:00:00Z",
  "to": "2024-07-01T12:00:00Z",
  "twap": 0.465,
  "sample_count": 720
}
```

### Volume-Weighted Average Price

```http
GET /api/v1/analytics/prices/temp-nyc-july/vwap?from=2024-07-01T00:00:00Z
```

Response:

```json
{
  "surface_id": "temp-nyc-july",
  "interval": {"lower": 25, "upper": 30},
  "from": "2024-07-01T00:00:00Z",
  "to": "2024-07-01T12:00:00Z",
  "vwap": 0.468,
  "total_volume": 15000
}
```

## Volume Profile

Distribution of volume across price levels:

```http
GET /api/v1/analytics/prices/temp-nyc-july/volume-profile
```

Response:

```json
{
  "surface_id": "temp-nyc-july",
  "interval": {"lower": 25, "upper": 30},
  "period": "24h",
  "profile": [
    {"price": 0.44, "volume": 1200, "pct": 0.08},
    {"price": 0.45, "volume": 2500, "pct": 0.17},
    {"price": 0.46, "volume": 4000, "pct": 0.27},
    {"price": 0.47, "volume": 3500, "pct": 0.23},
    {"price": 0.48, "volume": 2800, "pct": 0.19},
    {"price": 0.49, "volume": 1000, "pct": 0.06}
  ],
  "poc": 0.46,
  "value_area_high": 0.48,
  "value_area_low": 0.45
}
```

## Correlation Analysis

Cross-surface correlation:

```http
GET /api/v1/analytics/correlation?surfaces=temp-nyc-july,rain-nyc-july&period=30d
```

Response:

```json
{
  "period": "30d",
  "correlations": [
    {
      "surface_a": "temp-nyc-july",
      "surface_b": "rain-nyc-july",
      "correlation": -0.65,
      "p_value": 0.001
    }
  ]
}
```

## DuckDB Queries

### Query Interface

For advanced analytics, use SQL queries:

```http
POST /api/v1/analytics/query
Content-Type: application/json

{
  "sql": "SELECT date_trunc('hour', timestamp) as hour, avg(price) as avg_price, sum(volume) as total_volume FROM trades WHERE surface_id = 'temp-nyc-july' AND timestamp > '2024-07-01' GROUP BY 1 ORDER BY 1"
}
```

Response:

```json
{
  "columns": ["hour", "avg_price", "total_volume"],
  "rows": [
    ["2024-07-01T00:00:00Z", 0.45, 1500],
    ["2024-07-01T01:00:00Z", 0.46, 1200]
  ],
  "row_count": 24
}
```

### Available Tables

| Table | Description |
|-------|-------------|
| `trades` | All executed trades |
| `quotes` | Quote snapshots |
| `positions` | Position snapshots |
| `resolutions` | Event resolutions |
| `ohlcv_1m` | 1-minute candles |
| `ohlcv_1h` | 1-hour candles |
| `ohlcv_1d` | 1-day candles |

### Query Limits

| Limit | Value |
|-------|-------|
| Max rows returned | 10,000 |
| Query timeout | 30 seconds |
| Concurrent queries | 10 |

## Parquet Export

### Export Data

Export data for external analysis:

```http
POST /api/v1/analytics/export
Content-Type: application/json

{
  "surface_id": "temp-nyc-july",
  "data_type": "trades",
  "from": "2024-06-01",
  "to": "2024-07-01",
  "format": "parquet"
}
```

Response:

```json
{
  "export_id": "exp-123456",
  "status": "processing",
  "estimated_size_mb": 150
}
```

### Download Export

```http
GET /api/v1/analytics/export/exp-123456/download
```

### Scheduled Exports

Configure automatic exports:

```json
{
  "schedule": "0 0 * * *",
  "export_config": {
    "data_types": ["trades", "ohlcv_1h"],
    "surfaces": ["*"],
    "format": "parquet",
    "destination": "s3://bucket/exports/"
  }
}
```

## Real-Time Analytics

### WebSocket Subscription

```javascript
ws.subscribe('analytics:temp-nyc-july', (update) => {
  console.log('Probability update:', update.probabilities);
  console.log('VWAP:', update.vwap);
});
```

### Update Types

| Type | Frequency | Content |
|------|-----------|---------|
| `probability` | Every trade | Updated probabilities |
| `vwap` | Every trade | Running VWAP |
| `volume` | 1 second | Volume counters |
| `heatmap` | 1 minute | Activity intensity |

## Python Integration

### Using Pandas

```python
import pandas as pd
import requests

# Fetch OHLCV data
response = requests.get(
    'http://localhost:8080/api/v1/analytics/prices/temp-nyc-july/ohlcv',
    params={'interval': '1h', 'from': '2024-07-01'}
)
data = response.json()

# Convert to DataFrame
df = pd.DataFrame(data['candles'])
df['timestamp'] = pd.to_datetime(df['timestamp'])
df.set_index('timestamp', inplace=True)

# Calculate indicators
df['sma_20'] = df['close'].rolling(20).mean()
df['volatility'] = df['close'].pct_change().rolling(20).std()
```

### Reading Parquet

```python
import pyarrow.parquet as pq

# Read exported data
table = pq.read_table('/exports/temp-nyc-july-trades.parquet')
df = table.to_pandas()

# Analyze
print(f"Total trades: {len(df)}")
print(f"Total volume: {df['volume'].sum()}")
print(f"Average price: {df['price'].mean():.4f}")
```

## Configuration

### Analytics Settings

```bash
# Storage paths
PARQUET_EXPORT_PATH=./data/parquet

# DuckDB
DUCKDB_PATH=./data/analytics.db
DUCKDB_MEMORY_LIMIT_GB=4

# Retention
ANALYTICS_RETENTION_DAYS=365
OHLCV_RETENTION_DAYS=730
```

## Metrics

| Metric | Description |
|--------|-------------|
| `analytics_queries_total` | Total queries executed |
| `analytics_query_latency_ms` | Query execution time |
| `analytics_export_size_bytes` | Export file sizes |
| `analytics_probability_updates` | Probability recalculations |
