# Quickstart

Get up and running with EventIndex in 5 minutes.

## Step 1: Start the Server

=== "Docker"

    ```bash
    docker run -d --name eventindex -p 8080:8080 ghcr.io/skelf-research/eventindex:latest
    ```

=== "Binary"

    ```bash
    eventindex --config config.toml
    ```

=== "From Source"

    ```bash
    cargo run --release -- --config config.toml
    ```

Verify it's running:

```bash
curl http://localhost:8080/health
```

## Step 2: List Available Surfaces

A **surface** represents a tradeable event contract (e.g., "Will temperature exceed 30C on July 4th?").

```bash
curl http://localhost:8080/api/v1/surfaces
```

Response:

```json
{
  "surfaces": [
    {
      "id": "temp-nyc-july",
      "name": "NYC Temperature July 2024",
      "status": "active",
      "intervals": [
        {"lower": 0, "upper": 20},
        {"lower": 20, "upper": 25},
        {"lower": 25, "upper": 30},
        {"lower": 30, "upper": 100}
      ]
    }
  ]
}
```

## Step 3: View Market Data

Get the current order book for a surface:

```bash
curl http://localhost:8080/api/v1/surfaces/temp-nyc-july/market
```

Response:

```json
{
  "surface_id": "temp-nyc-july",
  "timestamp": "2024-07-01T12:00:00Z",
  "intervals": [
    {
      "lower": 25,
      "upper": 30,
      "best_bid": 0.45,
      "best_ask": 0.48,
      "bid_quantity": 100,
      "ask_quantity": 150
    }
  ]
}
```

## Step 4: Submit an Order

Place a limit order to buy contracts for the 25-30 interval:

```bash
curl -X POST http://localhost:8080/api/v1/portfolio/hedger-001/orders \
  -H "Content-Type: application/json" \
  -d '{
    "surface_id": "temp-nyc-july",
    "side": "buy",
    "order_type": "limit",
    "price": 0.46,
    "quantity": 50,
    "interval": {"lower": 25, "upper": 30},
    "time_in_force": "gtc"
  }'
```

Response:

```json
{
  "order_id": "ord-abc123",
  "status": "open",
  "filled_quantity": 0,
  "remaining_quantity": 50,
  "created_at": "2024-07-01T12:00:01Z"
}
```

## Step 5: Check Your Position

View your current positions:

```bash
curl http://localhost:8080/api/v1/portfolio/hedger-001/positions
```

Response:

```json
{
  "hedger_id": "hedger-001",
  "positions": [
    {
      "surface_id": "temp-nyc-july",
      "interval": {"lower": 25, "upper": 30},
      "quantity": 50,
      "avg_entry_price": 0.46,
      "current_price": 0.47,
      "unrealized_pnl": 0.50
    }
  ]
}
```

## Step 6: Cancel an Order

Cancel an open order:

```bash
curl -X DELETE http://localhost:8080/api/v1/portfolio/hedger-001/orders/ord-abc123
```

## What's Next?

You've just completed your first EventIndex trading session! Here's what to explore next:

| Topic | Description |
|-------|-------------|
| [Configuration](configuration.md) | Customize environment variables and settings |
| [REST API](../api/rest-api.md) | Complete API reference |
| [Market Engine](../features/market-engine.md) | Understand order matching mechanics |
| [Analytics](../features/analytics.md) | Explore probability surfaces and heatmaps |

## Common Operations

### View Order History

```bash
curl http://localhost:8080/api/v1/portfolio/hedger-001/orders
```

### Get Portfolio Summary

```bash
curl http://localhost:8080/api/v1/portfolio/hedger-001/summary
```

### View Risk Metrics (CRR)

```bash
curl http://localhost:8080/api/v1/portfolio/hedger-001/crr
```

### Get Analytics

```bash
# Probability curve
curl http://localhost:8080/api/v1/analytics/probability/temp-nyc-july

# Trading heatmap
curl http://localhost:8080/api/v1/analytics/heatmap/temp-nyc-july

# VWAP
curl http://localhost:8080/api/v1/analytics/prices/temp-nyc-july/vwap
```
