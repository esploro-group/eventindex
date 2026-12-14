# Market Engine

The `market-engine` crate contains an in-memory order book and a
price-time priority matching engine for event-risk surfaces, plus a
Sled-backed store for orders, trades and positions.

!!! note "Current status"
    The matching engine is a library component. It is not wired into the
    terminal REST API: `POST /api/v1/portfolio/{hedger_id}/orders` on
    `eventindex-api` acknowledges a ticket but does not submit it to
    `MatchingEngine` or route it to any venue. Venue connectivity is
    simulated.

## Main types

| Type | Purpose |
|------|---------|
| `MatchingEngine` | Holds one `OrderBook` per surface, the resting orders and per-hedger positions; matches incoming orders |
| `OrderResult` | Result of `MatchingEngine::add_order`: `order_id`, `trades`, `remaining_quantity`, `status` |
| `OrderBook` | Per-surface book: bids and asks keyed by price, each price level a FIFO queue of orders |
| `MarketKey` | Segments a surface's book into `Standard`, `IntervalClaim { .. }` and `EdgeStrike { .. }` markets, derived from the order type |
| `MarketOrderBook`, `HalfBook`, `PriceLevel` | Per-market book, one side of a book, and the orders resting at one price |
| `OrderBookSummary` | Summary returned by `OrderBook::summary()` |
| `MarketStorage` | Sled trees for orders, trades, positions, order books and metadata (`open`, `open_temporary`, `store_order`, `store_trade`, `store_position`, query helpers, sequence numbers) |
| `MarketEngineModule`, `MarketEngineConfig` | Module wrapper the orchestrator loads when built with the `market-engine` feature |

Order, trade and position types (`Order`, `OrderType`, `OrderSide`,
`OrderStatus`, `Trade`, `Position`) live in the `eventindex-shared` crate.

## Order types

`eventindex_shared::OrderType` has four variants:

| Variant | Meaning |
|---------|---------|
| `Limit` | Order with a limit price (`Order.price = Some(p)`) |
| `Market` | Order without a price (`Order.price = None`); matches at any resting price |
| `IntervalClaim { range: IntervalRange }` | Claim on an outcome falling in `[lower_bound, upper_bound]` |
| `EdgeStrike { strike: EdgeStrike }` | Claim on an outcome crossing `threshold` in a `StrikeDirection` (`Above` / `Below`) |

Prices are integers (`u64`). There is no time-in-force handling (GTC, IOC,
FOK) in the matching engine.

## Matching

`MatchingEngine::add_order(order)`:

1. Looks up the surface's book. A buy walks the asks from the lowest price
   up; a sell walks the bids from the highest price down. For an order with a
   limit price, the walk stops at the first level that does not cross.
2. Within a price level, resting orders fill in arrival order (FIFO). Each
   fill produces a `Trade` at the resting order's price.
3. Fully filled resting orders and empty price levels are removed.
4. Any unfilled remainder of the incoming order rests on the book.
5. Positions for both sides are updated: the buyer's quantity increases, the
   seller's decreases (positions are signed), with a running average price.

The resulting status is `Filled`, `PartiallyFilled { filled_quantity }` or,
if nothing matched, `Pending`. `cancel_order(surface_id, order_id)` removes a
resting order and marks it `Cancelled`.

Read helpers: `get_order`, `get_order_book`, `get_position`,
`get_best_bid`, `get_best_ask`, `get_mid_price`, `get_spread`.

!!! warning "Known limitations"
    - Matching runs against the flat per-surface bid/ask book; it does not
      separate interval-claim and edge-strike markets when crossing orders,
      even though `OrderBook` also tracks them per `MarketKey`.
    - `[modules.market_engine]` settings (`tick_size`, `min_order_quantity`,
      `max_order_quantity`, `order_timeout_secs`, `matching_interval_ms`) are
      loaded into `MarketEngineConfig` but not yet enforced by the matching
      engine.
    - There is no self-trade prevention and no pre-trade compliance check
      inside the engine; compliance is a separate step (see
      [Compliance](compliance.md)).

## Example

```rust
use chrono::Utc;
use eventindex_shared::types::{Order, OrderSide, OrderStatus, OrderType};
use market_engine::MatchingEngine;
use uuid::Uuid;

fn limit(hedger: &str, side: OrderSide, quantity: u64, price: u64) -> Order {
    Order {
        id: Uuid::new_v4(),
        surface_id: "FDA-APPROVAL-XYZ-2025".to_string(),
        hedger_id: hedger.to_string(),
        side,
        order_type: OrderType::Limit,
        quantity,
        price: Some(price),
        timestamp: Utc::now(),
        status: OrderStatus::Pending,
    }
}

let mut engine = MatchingEngine::new();
engine.add_order(limit("MM-001", OrderSide::Sell, 100, 48));

let result = engine.add_order(limit("HEDGE-PHARMA-001", OrderSide::Buy, 60, 50));
assert_eq!(result.trades.len(), 1);        // 60 filled at the resting price, 48
assert_eq!(result.remaining_quantity, 0);
assert_eq!(engine.get_best_ask(&"FDA-APPROVAL-XYZ-2025".to_string()), Some(48)); // 40 left
```

The unit tests in `crates/market-engine/src/matching.rs` cover price
priority, time priority, partial fills, market orders and cancellation.

## Configuration

The orchestrator builds `MarketEngineConfig` from `[modules.market_engine]`
in `eventindex.toml`; see [Configuration](../getting-started/configuration.md).
