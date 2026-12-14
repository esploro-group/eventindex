# Glossary

Terms used in EventIndex and in this documentation.

## Hedging

### Bona fide hedger

A business transferring event-timing risk that already sits in its budget or
plan, such as a treasury or risk team protecting against a delayed regulatory
decision. EventIndex is built for bona fide hedgers. In the compliance
policy these are hedgers with tier `Tier1`.

### Hedger

An account whose portfolio EventIndex tracks, identified by a `hedger_id`
(for example `HEDGE-PHARMA-001` in the demo dataset). A hedger has a type
(`Enterprise`, `MarketMaker`, `Institution`) and a tier (`Tier1` bona fide
hedgers, `Tier2` liquidity providers, `Tier3` read-only observers).

### Surface

An event-risk contract on a dated event: a regulatory decision, a macro
release or an infrastructure event. Examples from the demo dataset:
`FDA-APPROVAL-XYZ-2025`, `FED-RATE-MAR-2025`, `CPI-PRINT-Q1-2025`. Surface
categories are `Regulatory`, `Macro`, `Infrastructure`, `Commodity`,
`Corporate` and `Technology`.

### Interval claim

An order or position on a range of outcomes for a surface (`IntervalRange`
with `lower_bound` and `upper_bound`).

### Edge strike

An order or position on whether an outcome lands above or below a threshold
(`EdgeStrike` with `threshold` and `direction` `Above` or `Below`).

### Unhedged exposure

A budget risk the hedger has identified but not yet covered: an estimated
impact, a probability, a risk date, a priority and optionally a recommended
surface to hedge it with.

### CRR (calendar-risk reduction)

The share of event-timing risk a hedger's positions remove, shown on the CRR
dashboard (`GET /api/v1/portfolio/{hedger_id}/crr`) alongside hedged versus
unhedged exposure and hedge cost.

### Hedge ratio

For a position, the percentage of the related exposure that is hedged.

### Routing controls

Per-hedger limits and preferences for order routing: whether venue routing is
enabled, maximum order and daily notional, approved venues and auto-hedge
settings. Venue connectivity is simulated.

## Markets

### Order book

Resting buy and sell orders for a market, grouped by price level.

### Price-time priority

Matching rule used by `market-engine`: better prices match first; at the same
price, earlier orders match first.

### Limit order / market order

A limit order trades at its price or better and rests on the book if
unmatched. A market order trades against the best available prices.

### Time in force

How long an order stays active. The REST API accepts `GTC` (good till
cancelled), `Day`, `IOC` (immediate or cancel) and `FOK` (fill or kill) on
order tickets; the reference server acknowledges tickets without executing
them.

### Implied probability

The market-implied likelihood of an outcome, derived from prices.
`analytics::ProbabilityCalculator` produces implied probability curves over
time.

### Delta-of-delay heatmap

A grid showing how implied probability and dollar impact change if an event
resolves some number of days later than expected
(`analytics::HeatmapGenerator`).

### OHLCV, TWAP, VWAP, volume profile

Open/high/low/close/volume bars; time-weighted and volume-weighted average
price; distribution of volume across price buckets.

## Liquidity

### Market maker

A participant that quotes both sides of a market to provide liquidity.

### Quote band

Rules a market maker's quotes must satisfy (for example maximum spread and
minimum size), enforced by `QuoteValidator`.

### Inventory

A market maker's net position, monitored against limits by `InventoryMonitor`.

## Compliance and governance

### Taxonomy

A surface's subject classification. Some taxonomies are blocked outright; the
default policy blocks `sports`, `entertainment`, `gaming`, `elections` and
`celebrity`.

### Jurisdiction rule

Per-country policy (ISO 3166-1 alpha-2 code, for example `US` or `GB`):
whether retail and institutional participation is allowed, required
disclosures and a multiplier on position limits.

### MNPI

Material non-public information. Covered roles (by default `executive`,
`insider`, `board_member`) must attest that they are not trading on MNPI.

### EQC (Event Qualification Committee)

The committee workflow in the `eqc` crate that reviews and approves surfaces
before they can be traded.

### Pre-trade check

`ComplianceChecker::check`: validation of an order against the compliance
policy before it is accepted.

### Audit ledger

The `audit` crate's hash-chained, Ed25519-signed event log.

## Resolution

### Oracle

The component that collects outcome data from feeds, aggregates it with a
confidence score and proposes a resolution.

### Dispute ladder

The stages a disputed resolution moves through: automated, panel, then
arbitrator. By default an automated resolution can be disputed for 24 hours
and a panel resolution for 48 hours; arbitrator decisions are final.

## Technical

| Term | Meaning |
|---|---|
| Crate | A Rust package; EventIndex is a workspace of 21 crates. |
| Module | A crate the orchestrator can start, implementing the `Module` lifecycle trait. |
| Orchestrator | The `eventindex` binary that starts and health-checks modules. |
| MCP | Model Context Protocol; `eventindex-mcp` exposes EventIndex tools to AI clients over stdio. |
| Sled | Embedded key-value store used by several crates for local persistence. |
| DuckDB | Embedded analytical database used by `analytics` and `data-engine`. |
| Parquet | Columnar file format used for exports. |
| NNG | Nanomsg-next-gen messaging library wrapped by the `messaging` crate. |
| Ed25519 | Signature scheme used for oracle feeds, audit events and key management. |

## Abbreviations

| Abbr | Full form |
|---|---|
| CRR | Calendar-risk reduction |
| EQC | Event Qualification Committee |
| FOK | Fill or kill |
| FP&A | Financial planning and analysis |
| GTC | Good till cancelled |
| IOC | Immediate or cancel |
| MCP | Model Context Protocol |
| MM | Market maker |
| MNPI | Material non-public information |
| OHLCV | Open, high, low, close, volume |
| P&L | Profit and loss |
| TWAP | Time-weighted average price |
| VWAP | Volume-weighted average price |
