# Glossary

Key terms and concepts used in EventIndex.

## Trading Terms

### Interval

A range of possible outcomes for an event contract. For example, in a temperature event, intervals might be `[0, 20)`, `[20, 25)`, `[25, 30)`, `[30, 100)`.

**Properties:**
- Intervals are non-overlapping
- Cover the entire outcome space
- Probabilities must sum to 1.0

### Surface

A tradeable event contract representing a single event with multiple possible outcomes (intervals). Named because probabilities across intervals form a "probability surface."

**Example:** "NYC Temperature on July 4, 2024" is a surface with temperature range intervals.

### Order Book

A record of all open buy and sell orders for a specific interval, organized by price level. Each interval on a surface has its own order book.

### Bid

An order to buy contracts. The buyer profits if the outcome falls within the purchased interval.

### Ask (Offer)

An order to sell contracts. The seller profits if the outcome falls outside the sold interval.

### Spread

The difference between the best ask (lowest sell price) and best bid (highest buy price). A tighter spread indicates more liquidity.

```
Best Bid: 0.45
Best Ask: 0.48
Spread: 0.03 (3 cents)
```

### Fill

When an order matches and a trade executes. An order can be:
- **Fully filled**: Complete quantity matched
- **Partially filled**: Some quantity matched, remainder open

## Order Types

### Limit Order

An order to buy or sell at a specific price or better. Rests on the order book if not immediately matched.

### Market Order

An order to buy or sell immediately at the best available price. May experience slippage in low-liquidity conditions.

### IOC (Immediate-or-Cancel)

Fill as much as possible immediately, cancel any unfilled portion.

### FOK (Fill-or-Kill)

Fill the entire order immediately or cancel completely. No partial fills allowed.

### GTC (Good-til-Cancelled)

Order remains active until filled or explicitly cancelled.

## Position Terms

### Long Position

Owning contracts for an interval. You profit if the outcome falls within that interval.

### Short Position

Having sold contracts for an interval. You profit if the outcome falls outside that interval.

### Net Position

The total contracts held, calculated as:
```
Net Position = Long Contracts - Short Contracts
```

### Notional Value

The total economic value of a position:
```
Notional = Quantity × Price
```

### Unrealized P&L

Profit or loss on open positions based on current market prices. Not yet realized until position is closed.

### Realized P&L

Profit or loss from closed trades. Locked in when position is closed.

## Risk Terms

### Position Limit

Maximum number of contracts a participant can hold for a single surface.

### Concentration Limit

Maximum percentage of a portfolio that can be exposed to a single surface.

### Margin

Capital required to hold positions:
- **Initial Margin**: Required to open a position
- **Maintenance Margin**: Minimum to maintain a position

### Margin Call

When equity falls below maintenance margin, requiring additional capital or position reduction.

## Resolution Terms

### Oracle

The system responsible for determining event outcomes and triggering settlement.

### Resolution

The process of determining the winning interval based on the actual outcome of the event.

### Dispute

A challenge to a proposed resolution, requiring review and potential correction.

### Dispute Window

A time period after resolution proposal during which participants can file disputes.

### Settlement

The process of calculating and distributing payouts after resolution:
- Winning positions receive $1.00 per contract
- Losing positions receive $0.00 per contract

## Market Making Terms

### Market Maker

A participant who provides liquidity by continuously quoting bid and ask prices.

### Quote

A two-sided price (bid and ask) submitted by a market maker.

### Quote Band

Validation rules defining acceptable quote prices and sizes.

### Inventory

A market maker's current position, which they manage by adjusting quotes.

### Skew

Adjusting bid/ask prices based on inventory to encourage offsetting trades.

## Analytics Terms

### Probability Curve

The implied probability distribution across all intervals, derived from market prices.

### Heatmap

A visualization showing trading activity intensity across intervals and time periods.

### OHLCV

Open, High, Low, Close, Volume - standard market data aggregation format.

### TWAP

Time-Weighted Average Price - average price over a time period, weighted equally by time.

### VWAP

Volume-Weighted Average Price - average price weighted by trade volume. More representative of actual execution prices.

### Volume Profile

Distribution of trading volume across price levels.

## Technical Terms

### Sled

An embedded key-value database used for hot (frequently accessed) storage.

### DuckDB

An embedded analytical database used for OLAP (analytical) queries.

### Parquet

A columnar file format used for archiving data and data science workflows.

### NNG

Nanomsg-next-gen, a high-performance messaging library used for internal module communication.

### Ed25519

An elliptic curve digital signature algorithm used for cryptographic signing.

### WASM

WebAssembly, a portable binary format used for high-performance market maker strategies.

## Compliance Terms

### Pre-Trade Check

Validation performed before order submission to ensure compliance with limits.

### Audit Trail

A complete, immutable record of all trading activity for regulatory compliance.

### Halt

A suspension of trading activity, either for a specific participant or the entire surface.

### Liquidation

Forced closing of positions when a participant fails to meet margin requirements.

## API Terms

### REST

Representational State Transfer - the HTTP-based API for synchronous operations.

### WebSocket

A persistent connection protocol for real-time updates and streaming data.

### Bearer Token

An authentication credential included in request headers.

### Rate Limiting

Restricting the number of API requests per time period to prevent abuse.

## Module Terms

### Crate

A Rust package. EventIndex consists of multiple crates in a workspace.

### Module

A functional component of EventIndex (e.g., Market Engine, Oracle, Compliance Router).

### Orchestrator

The central coordinator that manages module lifecycle and communication.

### Gateway

A component that handles external communication (API Gateway, Venue Gateway).

## Abbreviations

| Abbr | Full Form |
|------|-----------|
| API | Application Programming Interface |
| CRR | Calendar-Risk Reduction |
| DB | Database |
| FOK | Fill-or-Kill |
| GTC | Good-til-Cancelled |
| IOC | Immediate-or-Cancel |
| MM | Market Maker |
| OHLCV | Open-High-Low-Close-Volume |
| OLAP | Online Analytical Processing |
| P&L | Profit and Loss |
| REST | Representational State Transfer |
| RPC | Remote Procedure Call |
| SDK | Software Development Kit |
| TLS | Transport Layer Security |
| TWAP | Time-Weighted Average Price |
| UUID | Universally Unique Identifier |
| VWAP | Volume-Weighted Average Price |
| WS | WebSocket |
