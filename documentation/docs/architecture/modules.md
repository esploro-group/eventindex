# Modules

EventIndex consists of 20 crates organized into functional layers.

## Core Infrastructure

### eventindex-core

The system orchestrator responsible for:

- Module lifecycle management (start, stop, health checks)
- Configuration loading and validation
- System-wide coordination
- Graceful shutdown handling

```rust
// Example: Starting the orchestrator
let mut orchestrator = Orchestrator::new(config)?;
orchestrator.start().await?;
```

### shared

Common types and traits used across all modules:

- `Module` trait for lifecycle management
- `HealthStatus` for health checking
- Common error types
- Utility functions

### messaging

Internal message bus built on NNG (nanomsg-next-gen):

- Request/Reply patterns
- Pub/Sub for broadcasts
- Reliable delivery with retries
- Zero-copy message passing

**Supported Patterns:**

| Pattern | Use Case |
|---------|----------|
| REQ/REP | Synchronous queries |
| PUB/SUB | Event broadcasts |
| PUSH/PULL | Work distribution |

## Trading Layer

### market-engine

High-performance order matching engine:

- Lock-free order book implementation
- Price-time priority matching
- Support for limit, market, IOC, FOK orders
- Interval-based trading on probability surfaces

**Key Components:**

- `OrderBook` - Price-level management
- `MatchingEngine` - Order matching logic
- `OrderRouter` - Order distribution

### liquidity

Market maker integration and quote management:

- Lua scripting for custom quoting logic
- WASM module support
- Quote band validation
- Inventory monitoring

**Scripting Example (Lua):**

```lua
function generate_quote(request)
    local mid = (request.best_bid + request.best_ask) / 2
    local spread = 0.02
    return {
        bid_price = mid - spread / 2,
        ask_price = mid + spread / 2,
        bid_quantity = 100,
        ask_quantity = 100
    }
end
```

### compliance-router

Risk management and compliance enforcement:

- Position limits per participant
- Concentration limits
- Daily volume limits
- Pre-trade risk checks

### broker-api

Broker integration layer:

- Rate limiting per client
- Session management
- Order routing
- Execution reporting

## Data & Resolution

### oracle

Event resolution and dispute handling:

- Multi-source data aggregation
- Confidence scoring
- Dispute windows with escalation
- Cryptographic attestation

**Resolution Flow:**

```
Data Feed → Aggregation → Confidence Check → Resolution → Dispute Window → Final
```

### data-engine

Analytics database and export functionality:

- DuckDB for OLAP queries
- Parquet export for archival
- Time-series aggregations
- Query optimization

### analytics

Market analytics and metrics:

- Probability surface calculation
- Trading heatmaps
- OHLCV aggregation
- TWAP/VWAP calculations
- Correlation analysis

### fpa

Fair Price Algorithm:

- Monte Carlo simulation
- Option pricing models
- Greeks calculation
- Optimizer for portfolio hedging

### reporting

Report generation:

- Position reports
- P&L statements
- Compliance reports
- Audit exports

## Integration Layer

### api-gateway

HTTP/WebSocket API for external clients:

- REST endpoints for trading operations
- WebSocket for real-time updates
- Session-based authentication
- Role-based access control

**Endpoints:**

| Category | Base Path |
|----------|-----------|
| Portfolio | `/api/v1/portfolio/:hedger_id` |
| Orders | `/api/v1/portfolio/:hedger_id/orders` |
| Surfaces | `/api/v1/surfaces` |
| Analytics | `/api/v1/analytics` |

### venue-gateway

External venue connectivity:

- Kalshi integration
- Polymarket integration
- Order routing to external venues
- Position reconciliation

**Adapter Pattern:**

```rust
trait VenueAdapter {
    async fn submit_order(&self, order: Order) -> Result<OrderId>;
    async fn cancel_order(&self, order_id: OrderId) -> Result<()>;
    async fn get_positions(&self) -> Result<Vec<Position>>;
}
```

## Specialized Modules

### rwa-insurance

Real-world asset insurance module:

- NOAA weather data integration
- ISO energy data feeds
- Port authority data
- Insurance pricing models

### mm-capital

Market maker capital management:

- Capital allocation
- Position sizing
- Risk attribution
- P&L tracking

### enterprise-pilots

Enterprise pilot features:

- Custom integrations
- Pilot-specific configurations
- Feature toggles
- A/B testing support

## Quality & Testing

### eqc

Equivalence checking and property-based testing:

- State machine verification
- Invariant checking
- Fuzz testing support

### integration-tests

End-to-end integration tests:

- Load testing fixtures
- Market simulation
- Oracle dispute scenarios
- Compliance rule testing

## Module Dependencies

```mermaid
graph TD
    CORE[eventindex-core] --> SHARED[shared]
    CORE --> MSG[messaging]

    ME[market-engine] --> SHARED
    ME --> MSG

    OR[oracle] --> SHARED
    OR --> MSG

    LQ[liquidity] --> SHARED
    LQ --> MSG
    LQ --> ME

    CR[compliance-router] --> SHARED
    CR --> MSG

    AN[analytics] --> SHARED
    AN --> DE[data-engine]

    GW[api-gateway] --> SHARED
    GW --> ME
    GW --> AN

    VG[venue-gateway] --> SHARED
    VG --> MSG
```

## Feature Flags

Enable modules at compile time:

```toml
[features]
default = ["market-engine", "oracle", "compliance"]
full = ["market-engine", "oracle", "compliance", "analytics", "liquidity"]
analytics = ["data-engine", "duckdb"]
liquidity = ["mlua", "wasmtime"]
```

Build with specific features:

```bash
cargo build --release --features "full"
```
