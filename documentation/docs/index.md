# EventIndex

A high-performance event contract trading platform for prediction markets and event-driven derivatives.

---

## What is EventIndex?

EventIndex is a modular, production-grade trading platform designed for event contracts - financial instruments that settle based on the outcome of real-world events. Built in Rust for maximum performance and reliability, it provides:

- **Sub-millisecond order matching** with a lock-free order book
- **Oracle-based resolution** with dispute mechanisms
- **Market maker integration** via Lua/WASM scripting
- **Comprehensive analytics** including probability surfaces and heatmaps
- **Enterprise compliance** with position limits and audit trails

## Quick Links

<div class="grid cards" markdown>

-   :material-rocket-launch:{ .lg .middle } **Getting Started**

    ---

    Install EventIndex and run your first trade in under 5 minutes

    [:octicons-arrow-right-24: Installation](getting-started/installation.md)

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

Decentralized resolution with built-in dispute mechanisms:

- Multi-source data aggregation with confidence scoring
- Dispute windows with escalation to panel review
- Cryptographic attestation of outcomes
- Configurable resolution thresholds

### Liquidity Management

Market maker tools for professional trading:

- Lua scripting for custom quoting logic
- WASM module support for high-performance strategies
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

EventIndex is released under the MIT License. See the [repository](https://github.com/Skelf-Research/eventindex) for details.
