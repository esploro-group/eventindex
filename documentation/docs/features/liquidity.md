# Liquidity Module

The `liquidity` crate supports market makers who quote event-risk surfaces:
sandboxed Lua quoting strategies, quote-band validation, inventory limits and
market-surveillance alerts.

!!! note "Current status"
    `liquidity` is a library. It is not loaded by the `eventindex`
    orchestrator and has no REST endpoints. Quotes it produces are not
    submitted to the market engine automatically. There is no WASM strategy
    runtime. Related market-maker programme tooling (rebates, spread credits,
    telemetry) lives in the separate `mm-capital` crate.

## Main types

| Type | Purpose |
|------|---------|
| `LiquidityModule` | Registry of market makers plus validator, inventory monitor and surveillance |
| `MarketMakerProgram` | A market maker: `maker_id`, `name`, `MMTier`, approved surfaces, `QuoteBands`, `InventoryLimits`, optional Lua strategy |
| `LuaMMEngine` | Sandboxed Lua 5.4 runtime that runs a strategy's `generate_quotes` function |
| `MakerQuoteRequest` / `MakerQuoteResponse` | Input to and output from a quoting round |
| `QuoteValidator`, `QuoteValidation`, `QuoteValidationError` | Quote-band checks |
| `InventoryMonitor`, `InventoryLimits`, `InventoryState` | Per-maker position limits |
| `MarketSurveillance`, `SurveillanceThresholds`, `SurveillanceAlert` | Spoofing, layering, wash-trade and excessive-quoting alerts |

## Flow

```rust
use liquidity::{LiquidityModule, MarketMakerProgram, MMTier};
use liquidity::scripting::strategies;

let mut module = LiquidityModule::new();
let mm = MarketMakerProgram::new("MM-001", "Example LP", MMTier::Primary)
    .with_surfaces(vec!["FED-RATE-MAR-2025".to_string()])
    .with_strategy(strategies::SIMPLE_MM.to_string());
module.register_market_maker(mm)?;

let response = module.request_quotes("MM-001", &request)?;   // runs the Lua strategy
let checks = module.validate_quotes(&response, &reference_prices);
```

`request_quotes` fails if the maker is unknown, inactive or not approved for
the request's surface. A maker without a strategy returns no quotes.
Responses are valid for 1,000 ms (`valid_for_ms`).

## Lua strategies

A strategy is a Lua script that defines a global `generate_quotes(request)`
function returning a list of quote tables.

The sandbox removes `os`, `io`, `loadfile`, `dofile` and `require`, and adds
these helpers:

| Helper | Description |
|--------|-------------|
| `clamp(value, min, max)` | Clamp a number |
| `round_to_tick(price, tick)` | Round to a tick size |
| `mid_price(bid, ask)` | Midpoint |
| `spread_pct(bid, ask)` | Spread as a percentage of mid |
| `ewma(old, new, alpha)` | Exponentially weighted moving average |
| `log(msg)` | Write a debug-level tracing log |

The `request` table passed to the strategy:

```lua
request = {
    request_id = "...",
    surface_id = "FED-RATE-MAR-2025",
    market = {
        implied_probability = 0.42,   -- optional
        volatility = 0.15,            -- optional
        daily_volume = 1200,
        open_interest = 5400,
        best_bids = { ["25_50"] = 0.40 },   -- keyed "lower_upper"
        best_asks = { ["25_50"] = 0.44 },
    },
    inventory = {
        total_notional = 0, net_delta = 0, unrealized_pnl = 0,
        positions = { ["25_50"] = 0 },
    },
    intervals = { { lower = 25, upper = 50 }, ... },
}
```

Each returned quote needs `interval_lower` and `interval_upper` (integers);
`bid_price`, `bid_quantity`, `ask_price` and `ask_quantity` are optional.

```lua
function generate_quotes(request)
    local quotes = {}
    local fair = request.market.implied_probability or 0.5
    for _, interval in ipairs(request.intervals) do
        table.insert(quotes, {
            interval_lower = interval.lower,
            interval_upper = interval.upper,
            bid_price = clamp(round_to_tick(fair - 0.01, 0.01), 0.01, 0.99),
            ask_price = clamp(round_to_tick(fair + 0.01, 0.01), 0.01, 0.99),
            bid_quantity = 100,
            ask_quantity = 100,
        })
    end
    return quotes
end
```

Three templates ship in `liquidity::scripting::strategies`: `SIMPLE_MM`,
`VOLATILITY_MM` and `AGGRESSIVE_LP`.

## Quote validation

`QuoteValidator::validate_quote(&quote, reference_price)` reports
`QuoteValidationError`s:

| Error | Meaning |
|-------|---------|
| `SpreadTooNarrow` / `SpreadTooWide` | Spread outside `min_spread_pct` / `max_spread_pct` |
| `QuantityTooSmall` | Below `min_quantity` |
| `InvalidPrice` | Price outside the valid range |
| `NotTwoSided` | One-sided quote when two-sided quotes are required (default) |
| `CrossedMarket` | Bid ≥ ask |
| `PriceTooFarFromMarket` | Deviation from the reference price above the maximum (default 20%) |
| `ExceedsInventoryLimits` | Would breach an inventory limit |

`QuoteBands` defaults: 0.5% minimum spread, 10% maximum spread, minimum
quantity 1, tick size 0.01.

## Inventory limits

`InventoryMonitor::check_trade` checks a prospective trade against the
maker's `InventoryLimits` (`max_total_position`, `max_notional`, `max_delta`,
`max_per_surface`, `max_per_interval`); `makers_near_limits(threshold_pct)`
lists makers close to a limit. `LiquidityModule` exposes these as
`update_inventory`, `check_trade_limits` and `get_limit_warnings`.

## Surveillance

`MarketSurveillance` records quotes, cancellations and trades
(`record_quote`, `record_cancellation`, `record_trade`) and raises
`SurveillanceAlert`s of type `SpoofingDetected`, `LayeringDetected`,
`WashTradeDetected`, `ExcessiveQuoting` or `UnusualPattern` according to
`SurveillanceThresholds`. Read them with `LiquidityModule::get_alerts`.

## Tests

`crates/integration-tests/src/liquidity_load.rs` and `mm_simulation.rs`
exercise quoting, validation and surveillance under simulated load.
