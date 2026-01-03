# Liquidity Module

The Liquidity module enables market makers to provide liquidity through automated quoting with Lua scripting and WASM support.

## Overview

Key capabilities:

- **Lua scripting** - Custom quoting logic in Lua 5.4
- **WASM modules** - High-performance strategies
- **Quote bands** - Validation rules for pricing
- **Inventory monitoring** - Real-time position tracking
- **Risk controls** - Automatic hedging and limits

## Market Maker Integration

### Registration

Market makers register with the system:

```json
{
  "maker_id": "mm-alpha",
  "name": "Alpha Market Making",
  "surfaces": ["temp-nyc-july", "rain-sf-august"],
  "strategy": "lua",
  "script_path": "/strategies/alpha.lua",
  "config": {
    "max_position": 10000,
    "max_notional": 100000,
    "quote_refresh_ms": 100
  }
}
```

### Quote Flow

```mermaid
sequenceDiagram
    participant S as System
    participant L as Liquidity Module
    participant MM as Maker Script
    participant OB as Order Book

    S->>L: Market Data Update
    L->>MM: Request Quote
    MM->>MM: Calculate Pricing
    MM-->>L: Quote Response
    L->>L: Validate Quote
    L->>OB: Submit Orders
    OB-->>L: Order IDs
    L-->>S: Quote Active
```

## Lua Scripting

### Script Structure

```lua
-- alpha.lua - Example market making strategy

-- Called once when script loads
function init(config)
    state = {
        position = 0,
        mid_price = 0.5,
        spread = 0.02
    }
    log("Strategy initialized with spread: " .. config.spread)
end

-- Called on each quote request
function generate_quote(request)
    -- Update mid price from market
    if request.best_bid and request.best_ask then
        state.mid_price = (request.best_bid + request.best_ask) / 2
    end

    -- Adjust spread based on position
    local position_skew = state.position / 1000  -- skew per 1000 contracts
    local adjusted_spread = state.spread * (1 + math.abs(position_skew) * 0.1)

    -- Calculate quote prices
    local bid_price = state.mid_price - adjusted_spread / 2
    local ask_price = state.mid_price + adjusted_spread / 2

    -- Skew prices based on inventory
    bid_price = bid_price - position_skew * 0.01
    ask_price = ask_price - position_skew * 0.01

    -- Size quotes (reduce when inventory is high)
    local base_size = 100
    local bid_size = base_size * math.max(0.1, 1 - position_skew)
    local ask_size = base_size * math.max(0.1, 1 + position_skew)

    return {
        bid_price = math.max(0.01, math.min(0.99, bid_price)),
        ask_price = math.max(0.01, math.min(0.99, ask_price)),
        bid_quantity = math.floor(bid_size),
        ask_quantity = math.floor(ask_size)
    }
end

-- Called when a fill occurs
function on_fill(fill)
    if fill.side == "buy" then
        state.position = state.position + fill.quantity
    else
        state.position = state.position - fill.quantity
    end
    log("Position updated: " .. state.position)
end

-- Called on inventory update
function on_inventory(inventory)
    state.position = inventory.net_position
end
```

### Available Functions

| Function | Description |
|----------|-------------|
| `log(msg)` | Log a message |
| `warn(msg)` | Log a warning |
| `error(msg)` | Log an error |
| `get_time()` | Current timestamp (ms) |
| `random()` | Random number [0, 1) |
| `sleep(ms)` | Pause execution |

### Request Object

```lua
request = {
    surface_id = "temp-nyc-july",
    interval = {lower = 25, upper = 30},
    best_bid = 0.45,
    best_ask = 0.48,
    last_trade = 0.46,
    volume_24h = 5000,
    timestamp = 1704067200000
}
```

### Quote Response

```lua
return {
    bid_price = 0.46,      -- Required
    ask_price = 0.48,      -- Required
    bid_quantity = 100,    -- Required
    ask_quantity = 100,    -- Required
    ttl_ms = 1000          -- Optional, default 5000
}
```

## Quote Bands

Quote bands define valid pricing ranges:

### Band Configuration

```json
{
  "surface_id": "temp-nyc-july",
  "bands": {
    "min_spread": 0.01,
    "max_spread": 0.10,
    "min_price": 0.01,
    "max_price": 0.99,
    "max_price_move": 0.05,
    "min_quantity": 10,
    "max_quantity": 1000
  }
}
```

### Validation Rules

| Rule | Description |
|------|-------------|
| `min_spread` | Minimum bid-ask spread |
| `max_spread` | Maximum bid-ask spread |
| `min_price` / `max_price` | Price bounds |
| `max_price_move` | Max change from last quote |
| `min_quantity` / `max_quantity` | Size limits |

### Validation Errors

```json
{
  "valid": false,
  "errors": [
    {
      "code": "SPREAD_TOO_NARROW",
      "message": "Spread 0.005 is below minimum 0.01",
      "field": "spread"
    }
  ]
}
```

## Inventory Management

### Position Tracking

```json
{
  "maker_id": "mm-alpha",
  "inventory": {
    "temp-nyc-july": {
      "intervals": {
        "[25,30)": {"position": 500, "avg_price": 0.46},
        "[30,100)": {"position": -200, "avg_price": 0.30}
      },
      "net_position": 300,
      "net_delta": 0.15,
      "unrealized_pnl": 125.00
    }
  },
  "total_notional": 23000.00,
  "cash_balance": 50000.00
}
```

### Inventory Limits

```bash
# Per-surface limits
LIQUIDITY_MAX_POSITION_PER_SURFACE=10000
LIQUIDITY_MAX_NOTIONAL_PER_SURFACE=100000

# Total limits
LIQUIDITY_MAX_TOTAL_POSITION=50000
LIQUIDITY_MAX_TOTAL_NOTIONAL=500000
```

### Automatic Hedging

When inventory exceeds thresholds, automatic actions trigger:

1. **Quote adjustment** - Skew prices to encourage offsetting trades
2. **Quote withdrawal** - Stop quoting on one side
3. **Hedge orders** - Submit orders to reduce position

## WASM Modules

For performance-critical strategies, use WASM:

### Module Interface

```rust
// strategy.rs - Compile to WASM

#[no_mangle]
pub extern "C" fn generate_quote(request_ptr: *const u8, len: usize) -> *const u8 {
    let request: QuoteRequest = deserialize(request_ptr, len);

    let quote = Quote {
        bid_price: request.mid_price - 0.01,
        ask_price: request.mid_price + 0.01,
        bid_quantity: 100,
        ask_quantity: 100,
    };

    serialize(&quote)
}

#[no_mangle]
pub extern "C" fn on_fill(fill_ptr: *const u8, len: usize) {
    let fill: Fill = deserialize(fill_ptr, len);
    // Update internal state
}
```

### Compilation

```bash
cargo build --target wasm32-wasi --release
```

### Registration

```json
{
  "maker_id": "mm-beta",
  "strategy": "wasm",
  "wasm_path": "/strategies/beta.wasm",
  "memory_limit_mb": 64
}
```

## Monitoring

### Maker Metrics

| Metric | Description |
|--------|-------------|
| `liquidity_quotes_generated` | Total quotes generated |
| `liquidity_quotes_rejected` | Quotes failing validation |
| `liquidity_fills_total` | Total fills received |
| `liquidity_position` | Current net position |
| `liquidity_pnl` | Realized + unrealized P&L |

### Dashboard

```http
GET /api/v1/liquidity/makers/mm-alpha/status
```

Response:

```json
{
  "maker_id": "mm-alpha",
  "status": "active",
  "uptime_secs": 3600,
  "quotes_generated": 12500,
  "quotes_rejected": 23,
  "fills": 340,
  "current_position": 500,
  "unrealized_pnl": 125.00,
  "realized_pnl": 890.00
}
```

## Error Handling

### Script Errors

```lua
-- Errors in scripts are caught and logged
function generate_quote(request)
    -- This error will be caught
    if not request.best_bid then
        error("Missing best_bid in request")
    end
    -- ...
end
```

### Recovery

If a script fails repeatedly:

1. **Retry** - Attempt again after delay
2. **Fallback** - Use last valid quote
3. **Disable** - Stop quoting until manual intervention

### Logs

```
[WARN] mm-alpha: Script error in generate_quote: Missing best_bid
[INFO] mm-alpha: Using fallback quote (age: 1500ms)
[ERROR] mm-alpha: Fallback expired, pausing quotes
```

## Configuration

### Liquidity Settings

```bash
# Script execution
LIQUIDITY_SCRIPT_TIMEOUT_MS=100
LIQUIDITY_SCRIPT_MEMORY_MB=32

# Quote refresh
LIQUIDITY_QUOTE_REFRESH_MS=100
LIQUIDITY_QUOTE_TTL_MS=5000

# Validation
LIQUIDITY_MIN_SPREAD=0.01
LIQUIDITY_MAX_SPREAD=0.10
```

## Best Practices

1. **Start simple** - Begin with basic spread strategy, add complexity later
2. **Test thoroughly** - Use simulation before live trading
3. **Monitor inventory** - Set up alerts for position limits
4. **Handle edge cases** - Missing market data, extreme volatility
5. **Log strategically** - Balance detail vs. performance
