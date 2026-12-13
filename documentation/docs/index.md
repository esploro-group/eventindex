# EventIndex

Event-risk hedging infrastructure for treasury and risk teams, in Rust.

---

## What is EventIndex?

EventIndex helps a CFO or CRO measure and hedge event-driven budget risk:
dated regulatory decisions, macro prints and infrastructure outages that can
move the plan. It is a Cargo workspace of focused crates plus three binaries:

- **`eventindex-api`**: the terminal REST API (portfolio, CRR dashboard,
  unhedged exposures, routing controls, analytics).
- **`eventindex-mcp`**: an MCP server so AI agents can query portfolios, run
  pre-trade compliance checks and simulate hedges.
- **`eventindex`**: the orchestrator that loads feature-flagged modules.

Capabilities include an order book with price-time matching, a compliance
router (blocked taxonomies, jurisdiction and retail rules, position limits,
MNPI attestation), an Event Qualification Committee workflow, oracle
resolution with a dispute ladder, an Ed25519-signed audit ledger, FP&A Monte
Carlo, and Parquet/DuckDB analytics.

!!! warning "Status: pre-1.0"
    The terminal API and MCP server run on an in-memory demo dataset. Venue
    connectivity is simulated. Nothing here sends orders to a real venue or
    has been reviewed by a regulator.

EventIndex is built for bona fide hedgers transferring timing risk that
already sits in their budget. It is not a betting or prediction product;
sports, entertainment, gaming, elections and celebrity surfaces are blocked
by the default compliance policy.

## Quick Links

<div class="grid cards" markdown>

-   :material-rocket-launch:{ .lg .middle } **Getting Started**

    ---

    Run the terminal API and connect an agent over MCP

    [:octicons-arrow-right-24: Quickstart](getting-started/quickstart.md)

-   :material-api:{ .lg .middle } **API Reference**

    ---

    Complete REST and WebSocket API documentation

    [:octicons-arrow-right-24: API Docs](api/rest-api.md)

-   :material-chart-timeline:{ .lg .middle } **Analytics**

    ---

    Probability curves, heatmaps, and market insights

    [:octicons-arrow-right-24: Analytics](features/analytics.md)

-   :material-cog:{ .lg .middle } **Operations**

    ---

    Deploy, monitor, and scale your EventIndex instance

    [:octicons-arrow-right-24: Deployment](operations/deployment.md)

</div>

## Core Features

### Market Engine

High-performance order matching with support for:

- Limit orders with time-in-force options
- IOC (Immediate-or-Cancel) and FOK (Fill-or-Kill) semantics
- Price-time priority matching
- Interval-based trading on probability surfaces

### Oracle System

Oracle resolution with built-in dispute mechanisms:

- Multi-source data aggregation with confidence scoring
- Dispute windows with escalation to panel review
- Cryptographic attestation of outcomes
- Configurable resolution thresholds

### Liquidity Management

Market-maker tooling for venue liquidity:

- Lua scripting for custom quoting logic
- Quote bands and validation rules
- Real-time inventory monitoring

### Analytics & Reporting

Comprehensive market analytics:

- Probability surfaces across time intervals
- Trading activity heatmaps
- OHLCV data with TWAP/VWAP calculations
- Parquet export for data science workflows

## Architecture Overview

```
┌─────────────────────────────────────────────────────────────────┐
│                        API Gateway                               │
│                    (REST + WebSocket)                            │
└─────────────────┬───────────────────────────────────────────────┘
                  │
     ┌────────────┼────────────┬───────────────┐
     ▼            ▼            ▼               ▼
┌─────────┐ ┌──────────┐ ┌──────────┐ ┌──────────────┐
│ Market  │ │  Oracle  │ │ Liquidity│ │  Analytics   │
│ Engine  │ │  System  │ │  Module  │ │    Engine    │
└────┬────┘ └────┬─────┘ └────┬─────┘ └──────┬───────┘
     │           │            │              │
     └───────────┴────────────┴──────────────┘
                        │
              ┌─────────┴─────────┐
              ▼                   ▼
         ┌────────┐         ┌──────────┐
         │  Sled  │         │ DuckDB + │
         │ (Hot)  │         │ Parquet  │
         └────────┘         └──────────┘
```

## System Requirements

| Component | Minimum | Recommended |
|-----------|---------|-------------|
| CPU       | 2 cores | 8+ cores    |
| RAM       | 4 GB    | 16+ GB      |
| Disk      | 10 GB SSD | 100+ GB NVMe |
| OS        | Linux (kernel 5.4+) | Ubuntu 22.04 LTS |

## License

EventIndex is released under the MIT License. See the [repository](https://github.com/esploro-group/eventindex) for details.
