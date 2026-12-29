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
terrorism, assassination, war and gaming surfaces (the categories in
17 CFR 40.11(a)(1)) and sports, entertainment, elections and celebrity
surfaces (a product choice) are blocked by the default compliance policy.

## Quick Links

<div class="grid cards" markdown>

-   :material-rocket-launch:{ .lg .middle } **Getting Started**

    ---

    Run the terminal API and connect an agent over MCP

    [:octicons-arrow-right-24: Quickstart](getting-started/quickstart.md)

-   :material-api:{ .lg .middle } **API Reference**

    ---

    Terminal REST API routes, request and response shapes

    [:octicons-arrow-right-24: API Docs](api/rest-api.md)

-   :material-chart-timeline:{ .lg .middle } **Analytics**

    ---

    Probability curves, heatmaps, and market insights

    [:octicons-arrow-right-24: Analytics](features/analytics.md)

-   :material-cog:{ .lg .middle } **Operations**

    ---

    Run the container images, health checks and logging

    [:octicons-arrow-right-24: Deployment](operations/deployment.md)

</div>

## Core Features

### Market Engine

Order book and matching for event-risk surfaces (`market-engine`):

- Price-time priority matching
- Market and limit orders on interval claims and edge strikes
- Sled-backed storage for orders, trades and positions

### Oracle System

Event resolution with a dispute process (`oracle`):

- Multi-source feed aggregation with confidence scoring
- Staged dispute ladder (automated, panel, arbitrator)
- Ed25519-signed oracle feeds

### Liquidity Tooling

Market-maker support for surface liquidity (`liquidity`):

- Lua scripting for quoting strategies
- Quote bands and quote validation
- Inventory limits and monitoring

### Analytics & Reporting

- Implied probability curves and delta-of-delay heatmaps (`analytics`)
- OHLCV bars, TWAP/VWAP, volume profiles and cross-surface correlation
- DuckDB and in-memory analytics stores; Parquet export (`analytics`, `data-engine`)

## Architecture Overview

```
  REST clients        MCP clients (Claude, Cursor, agents)
       │                        │ stdio
       ▼                        ▼
┌────────────────┐     ┌────────────────┐     ┌──────────────────────┐
│ eventindex-api │     │ eventindex-mcp │     │ eventindex           │
│ (api-gateway)  │     │ (mcp-server)   │     │ (orchestrator, loads │
└───────┬────────┘     └───────┬────────┘     │  feature-flagged     │
        │                      │              │  modules)            │
        ▼                      ▼              └──────────┬───────────┘
  demo portfolio,       demo portfolio,                  ▼
  analytics store       compliance-router,     market-engine, compliance-router,
                        fpa Monte Carlo        oracle, data-engine, audit, reporting
```

The three binaries run independently; `eventindex-api` and `eventindex-mcp`
do not talk to the orchestrator. See [Architecture](architecture/overview.md).

## Requirements

- Linux or macOS with a recent stable Rust toolchain, or Docker.
- Building from source compiles DuckDB and Lua, which takes several minutes
  and a few GB of disk.

## License

EventIndex is released under the MIT License. See the [repository](https://github.com/esploro-group/eventindex) for details.

EventIndex is maintained by [Esploro](https://www.esploro.group). Contact:
[hello@esploro.group](mailto:hello@esploro.group).
