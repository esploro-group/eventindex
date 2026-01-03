# REST API Reference

The EventIndex REST API provides endpoints for trading, portfolio management, and analytics.

**Base URL:** `http://localhost:8080`

## Health & Status

### Health Check

Check if the service is running.

```http
GET /health
```

**Response:**

```json
{
  "status": "healthy",
  "version": "0.1.0",
  "uptime_secs": 3600
}
```

## Portfolio Endpoints

All portfolio endpoints require a `hedger_id` parameter identifying the trading account.

### List Hedgers

Get all registered hedger accounts.

```http
GET /api/v1/hedgers
```

**Response:**

```json
{
  "hedgers": [
    {
      "id": "hedger-001",
      "name": "Alpha Fund",
      "status": "active",
      "created_at": "2024-01-01T00:00:00Z"
    }
  ]
}
```

### Get Portfolio

Get complete portfolio state for a hedger.

```http
GET /api/v1/portfolio/:hedger_id
```

**Response:**

```json
{
  "hedger_id": "hedger-001",
  "cash_balance": 100000.00,
  "margin_used": 15000.00,
  "margin_available": 85000.00,
  "unrealized_pnl": 2500.00,
  "positions": [...],
  "open_orders": [...]
}
```

### Get Portfolio Summary

Get a summarized view of the portfolio.

```http
GET /api/v1/portfolio/:hedger_id/summary
```

**Response:**

```json
{
  "hedger_id": "hedger-001",
  "total_value": 102500.00,
  "day_pnl": 1250.00,
  "day_pnl_pct": 1.25,
  "position_count": 5,
  "open_order_count": 3
}
```

### Get CRR Metrics

Get Calendar-Risk Reduction metrics.

```http
GET /api/v1/portfolio/:hedger_id/crr
```

**Response:**

```json
{
  "hedger_id": "hedger-001",
  "crr_score": 0.85,
  "risk_by_interval": [
    {"interval": {"lower": 25, "upper": 30}, "risk": 0.15},
    {"interval": {"lower": 30, "upper": 35}, "risk": 0.10}
  ],
  "recommendations": [
    "Consider reducing exposure to 25-30 interval"
  ]
}
```

### Get Positions

Get all positions for a hedger.

```http
GET /api/v1/portfolio/:hedger_id/positions
```

**Query Parameters:**

| Parameter | Type | Description |
|-----------|------|-------------|
| `surface_id` | string | Filter by surface |
| `status` | string | Filter by status: `open`, `closed` |

**Response:**

```json
{
  "hedger_id": "hedger-001",
  "positions": [
    {
      "position_id": "pos-123",
      "surface_id": "temp-nyc-july",
      "interval": {"lower": 25, "upper": 30},
      "side": "long",
      "quantity": 100,
      "avg_entry_price": 0.45,
      "current_price": 0.48,
      "unrealized_pnl": 3.00,
      "created_at": "2024-07-01T10:00:00Z"
    }
  ]
}
```

### Get Exposures

Get risk exposures across surfaces.

```http
GET /api/v1/portfolio/:hedger_id/exposures
```

**Response:**

```json
{
  "hedger_id": "hedger-001",
  "total_exposure": 25000.00,
  "exposures": [
    {
      "surface_id": "temp-nyc-july",
      "notional": 15000.00,
      "delta": 0.65,
      "gamma": 0.02
    }
  ]
}
```

### Get Routing Controls

Get order routing configuration.

```http
GET /api/v1/portfolio/:hedger_id/routing
```

**Response:**

```json
{
  "hedger_id": "hedger-001",
  "default_venue": "internal",
  "smart_routing": true,
  "venue_preferences": [
    {"venue": "internal", "priority": 1},
    {"venue": "kalshi", "priority": 2}
  ]
}
```

### Get Timeline

Get historical activity timeline.

```http
GET /api/v1/portfolio/:hedger_id/timeline
```

**Query Parameters:**

| Parameter | Type | Default | Description |
|-----------|------|---------|-------------|
| `from` | datetime | 24h ago | Start time |
| `to` | datetime | now | End time |
| `limit` | integer | 100 | Max events |

**Response:**

```json
{
  "events": [
    {
      "type": "order_filled",
      "timestamp": "2024-07-01T12:00:00Z",
      "details": {
        "order_id": "ord-123",
        "price": 0.46,
        "quantity": 50
      }
    }
  ]
}
```

## Order Endpoints

### Submit Order

Place a new order.

```http
POST /api/v1/portfolio/:hedger_id/orders
Content-Type: application/json
```

**Request Body:**

```json
{
  "surface_id": "temp-nyc-july",
  "side": "buy",
  "order_type": "limit",
  "price": 0.46,
  "quantity": 50,
  "interval": {"lower": 25, "upper": 30},
  "time_in_force": "gtc"
}
```

**Fields:**

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `surface_id` | string | Yes | Target surface |
| `side` | string | Yes | `buy` or `sell` |
| `order_type` | string | Yes | `limit`, `market` |
| `price` | number | For limit | Order price (0.01-0.99) |
| `quantity` | integer | Yes | Number of contracts |
| `interval` | object | Yes | Target interval `{lower, upper}` |
| `time_in_force` | string | No | `gtc`, `ioc`, `fok` (default: `gtc`) |

**Response:**

```json
{
  "order_id": "ord-abc123",
  "status": "open",
  "filled_quantity": 0,
  "remaining_quantity": 50,
  "avg_fill_price": null,
  "created_at": "2024-07-01T12:00:00Z"
}
```

**Status Codes:**

| Code | Description |
|------|-------------|
| 201 | Order created |
| 400 | Invalid request |
| 403 | Compliance rejection |
| 422 | Validation failed |

### Get Order History

Get order history for a hedger.

```http
GET /api/v1/portfolio/:hedger_id/orders
```

**Query Parameters:**

| Parameter | Type | Description |
|-----------|------|-------------|
| `status` | string | Filter: `open`, `filled`, `cancelled`, `rejected` |
| `surface_id` | string | Filter by surface |
| `from` | datetime | Start time |
| `to` | datetime | End time |
| `limit` | integer | Max results (default: 100) |

**Response:**

```json
{
  "orders": [
    {
      "order_id": "ord-abc123",
      "surface_id": "temp-nyc-july",
      "side": "buy",
      "order_type": "limit",
      "price": 0.46,
      "quantity": 50,
      "filled_quantity": 50,
      "status": "filled",
      "created_at": "2024-07-01T12:00:00Z",
      "updated_at": "2024-07-01T12:00:01Z"
    }
  ]
}
```

### Cancel Order

Cancel an open order.

```http
DELETE /api/v1/portfolio/:hedger_id/orders/:order_id
```

**Response:**

```json
{
  "order_id": "ord-abc123",
  "status": "cancelled",
  "cancelled_at": "2024-07-01T12:05:00Z"
}
```

**Status Codes:**

| Code | Description |
|------|-------------|
| 200 | Order cancelled |
| 404 | Order not found |
| 409 | Order already filled/cancelled |

## Surface Endpoints

### List Surfaces

Get all available trading surfaces.

```http
GET /api/v1/surfaces
```

**Query Parameters:**

| Parameter | Type | Description |
|-----------|------|-------------|
| `status` | string | Filter: `active`, `resolved`, `pending` |

**Response:**

```json
{
  "surfaces": [
    {
      "id": "temp-nyc-july",
      "name": "NYC Temperature July 2024",
      "description": "Maximum temperature in NYC on July 4, 2024",
      "status": "active",
      "resolution_date": "2024-07-04T23:59:59Z",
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

### Get Market Data

Get current market data for a surface.

```http
GET /api/v1/surfaces/:surface_id/market
```

**Response:**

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
      "ask_quantity": 150,
      "last_trade": 0.46,
      "volume_24h": 5000
    }
  ]
}
```

## Analytics Endpoints

### Get Price History

```http
GET /api/v1/analytics/prices/:surface_id
```

**Query Parameters:**

| Parameter | Type | Default | Description |
|-----------|------|---------|-------------|
| `interval` | string | `1h` | `1m`, `5m`, `15m`, `1h`, `1d` |
| `from` | datetime | 24h ago | Start time |
| `to` | datetime | now | End time |

### Get Latest Price

```http
GET /api/v1/analytics/prices/:surface_id/latest
```

### Get OHLCV

```http
GET /api/v1/analytics/prices/:surface_id/ohlcv
```

### Get TWAP

Time-weighted average price.

```http
GET /api/v1/analytics/prices/:surface_id/twap
```

### Get VWAP

Volume-weighted average price.

```http
GET /api/v1/analytics/prices/:surface_id/vwap
```

### Get Volume Profile

```http
GET /api/v1/analytics/prices/:surface_id/volume-profile
```

### Get Probability Curve

```http
GET /api/v1/analytics/probability/:surface_id
```

### Get Heatmap

```http
GET /api/v1/analytics/heatmap/:surface_id
```

### Get Correlation

```http
GET /api/v1/analytics/correlation
```

### Get Analytics Stats

```http
GET /api/v1/analytics/stats
```

## Error Responses

All errors follow this format:

```json
{
  "error": {
    "code": "VALIDATION_ERROR",
    "message": "Invalid order price",
    "details": {
      "field": "price",
      "constraint": "must be between 0.01 and 0.99"
    }
  }
}
```

**Common Error Codes:**

| Code | HTTP Status | Description |
|------|-------------|-------------|
| `VALIDATION_ERROR` | 400 | Invalid request parameters |
| `UNAUTHORIZED` | 401 | Missing or invalid authentication |
| `FORBIDDEN` | 403 | Insufficient permissions |
| `NOT_FOUND` | 404 | Resource not found |
| `COMPLIANCE_REJECTED` | 403 | Order rejected by compliance |
| `RATE_LIMITED` | 429 | Too many requests |
| `INTERNAL_ERROR` | 500 | Server error |
