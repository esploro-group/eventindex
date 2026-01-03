# Market Engine

The Market Engine is the core order matching component of EventIndex, providing high-performance, fair, and deterministic trade execution.

## Overview

Key capabilities:

- **Sub-millisecond matching** - Lock-free order book design
- **Price-time priority** - Fair ordering of executions
- **Multiple order types** - Limit, market, IOC, FOK
- **Interval-based trading** - Trade probability ranges, not single points

## Order Types

### Limit Orders

Execute at specified price or better.

```json
{
  "order_type": "limit",
  "price": 0.46,
  "quantity": 50,
  "time_in_force": "gtc"
}
```

**Time-in-Force Options:**

| Value | Name | Behavior |
|-------|------|----------|
| `gtc` | Good-til-Cancelled | Remains until filled or cancelled |
| `ioc` | Immediate-or-Cancel | Fill immediately, cancel remainder |
| `fok` | Fill-or-Kill | Fill entirely or cancel completely |

### Market Orders

Execute immediately at best available price.

```json
{
  "order_type": "market",
  "quantity": 50
}
```

!!! warning "Slippage"
    Market orders may experience slippage in low-liquidity conditions. Consider using limit orders for large sizes.

## Order Book Structure

The order book maintains separate bid and ask queues for each interval:

```
Surface: temp-nyc-july
Interval: 25-30

BIDS (sorted high to low)     ASKS (sorted low to high)
┌─────────────────────┐       ┌─────────────────────┐
│ 0.46 x 100 (ord-1)  │       │ 0.48 x 75  (ord-4)  │
│ 0.46 x 50  (ord-2)  │       │ 0.49 x 100 (ord-5)  │
│ 0.45 x 200 (ord-3)  │       │ 0.50 x 150 (ord-6)  │
└─────────────────────┘       └─────────────────────┘
```

### Price Levels

Orders at the same price form a price level. Within a level, orders are sorted by time (FIFO).

### Matching Algorithm

```
1. Incoming order arrives
2. Check for crossing orders (bids >= asks)
3. Match against resting orders:
   a. Price priority (best price first)
   b. Time priority (earliest order first)
4. Execute matches, update quantities
5. If order has remaining quantity:
   - Limit: Add to book
   - Market/IOC: Cancel remainder
   - FOK: Already rejected if not fully filled
```

## Interval Trading

Unlike traditional markets with single-price instruments, EventIndex trades on probability surfaces divided into intervals.

### What is an Interval?

An interval represents a range of possible outcomes:

```
Surface: NYC Temperature on July 4, 2024

Intervals:
  [0, 20)    - Below 20°C
  [20, 25)   - 20-25°C
  [25, 30)   - 25-30°C
  [30, 100)  - Above 30°C
```

### Probability Constraint

Probabilities across all intervals must sum to 1.0:

```
P(0-20) + P(20-25) + P(25-30) + P(30-100) = 1.0
  0.05  +   0.20   +   0.45   +   0.30    = 1.0
```

### Trading Mechanics

When you buy an interval:

- **Win** if the outcome falls within the interval
- **Payout** = 1.0 per contract
- **Cost** = contract price (e.g., 0.45)
- **Profit** = 1.0 - 0.45 = 0.55

When you sell an interval:

- **Win** if the outcome falls outside the interval
- Equivalent to buying the complement

## Order Lifecycle

```mermaid
stateDiagram-v2
    [*] --> Pending: Submit
    Pending --> Open: Accepted
    Pending --> Rejected: Validation/Compliance Failed

    Open --> PartiallyFilled: Partial Match
    Open --> Filled: Full Match
    Open --> Cancelled: User/System Cancel

    PartiallyFilled --> Filled: Remaining Matched
    PartiallyFilled --> Cancelled: User Cancel

    Filled --> [*]
    Cancelled --> [*]
    Rejected --> [*]
```

### Order States

| State | Description |
|-------|-------------|
| `pending` | Submitted, awaiting validation |
| `open` | Validated, resting on book |
| `partially_filled` | Some quantity matched |
| `filled` | Fully executed |
| `cancelled` | Removed (user or system) |
| `rejected` | Failed validation |

## Trade Execution

When orders match, a trade is created:

```json
{
  "trade_id": "trd-123456",
  "surface_id": "temp-nyc-july",
  "interval": {"lower": 25, "upper": 30},
  "price": 0.46,
  "quantity": 50,
  "buyer_order_id": "ord-abc",
  "seller_order_id": "ord-xyz",
  "timestamp": "2024-07-01T12:00:00.123Z"
}
```

### Trade Confirmation

Both parties receive execution reports:

```json
{
  "type": "execution_report",
  "order_id": "ord-abc",
  "trade_id": "trd-123456",
  "status": "filled",
  "fill_price": 0.46,
  "fill_quantity": 50,
  "remaining_quantity": 0
}
```

## Performance

### Benchmarks

| Metric | Value |
|--------|-------|
| Order insert | < 1 μs |
| Order match | < 5 μs |
| Throughput | > 100k orders/sec |
| Latency p99 | < 100 μs |

### Lock-Free Design

The order book uses atomic operations instead of locks:

- **CAS (Compare-and-Swap)** for order insertion
- **Atomic counters** for sequence numbers
- **Wait-free reads** for market data

## Configuration

### Market Engine Settings

```bash
# Minimum price increment
MARKET_ENGINE_TICK_SIZE=0.01

# Order quantity limits
MARKET_ENGINE_MIN_ORDER_QTY=1
MARKET_ENGINE_MAX_ORDER_QTY=1000000

# Order expiry
MARKET_ENGINE_ORDER_TIMEOUT_SECS=86400

# Matching cycle frequency
MARKET_ENGINE_MATCHING_INTERVAL_MS=100
```

### Tick Size

The tick size determines valid price increments:

```
Tick size: 0.01

Valid prices: 0.01, 0.02, ..., 0.99
Invalid: 0.015, 0.001, 1.00
```

## Error Handling

### Order Rejection Reasons

| Reason | Description |
|--------|-------------|
| `INVALID_PRICE` | Price outside valid range (0.01-0.99) |
| `INVALID_QUANTITY` | Quantity outside limits |
| `INVALID_INTERVAL` | Interval not defined for surface |
| `SURFACE_CLOSED` | Trading halted or resolved |
| `SELF_TRADE` | Would match against own order |
| `COMPLIANCE_LIMIT` | Position/concentration limit exceeded |

### Self-Trade Prevention

Orders that would match against the same hedger's resting orders are:

1. **Rejected** (default) - New order fails
2. **Cancel oldest** - Resting order cancelled
3. **Cancel newest** - Incoming order cancelled

## Integration

### Submitting Orders

```python
order = {
    "surface_id": "temp-nyc-july",
    "side": "buy",
    "order_type": "limit",
    "price": 0.46,
    "quantity": 50,
    "interval": {"lower": 25, "upper": 30}
}

result = client.submit_order("hedger-001", order)
print(f"Order {result['order_id']}: {result['status']}")
```

### Monitoring Order Book

```python
# REST - snapshot
market = client.get_market_data("temp-nyc-july")

# WebSocket - real-time
ws.subscribe("book:temp-nyc-july", lambda update:
    print(f"Book update: {update}")
)
```
