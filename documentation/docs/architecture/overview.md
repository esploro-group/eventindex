# Architecture Overview

EventIndex is built as a modular, event-driven system designed for high performance and reliability.

## System Diagram

```mermaid
graph TB
    subgraph External["External Clients"]
        WEB[Web Terminal]
        API_CLIENT[API Clients]
        MM[Market Makers]
    end

    subgraph Gateway["Gateway Layer"]
        GW[API Gateway<br/>REST + WebSocket]
    end

    subgraph Core["Core Modules"]
        ME[Market Engine]
        OR[Oracle]
        CR[Compliance Router]
        LQ[Liquidity Module]
        AN[Analytics Engine]
    end

    subgraph Messaging["Internal Messaging"]
        MSG[NNG Message Bus]
    end

    subgraph Storage["Storage Layer"]
        SLED[(Sled<br/>Hot Storage)]
        DUCK[(DuckDB<br/>Analytics)]
        PQ[(Parquet<br/>Archives)]
    end

    subgraph External_Data["External Data"]
        VG[Venue Gateway]
        DF[Data Feeds]
    end

    WEB --> GW
    API_CLIENT --> GW
    MM --> GW

    GW --> MSG
    ME --> MSG
    OR --> MSG
    CR --> MSG
    LQ --> MSG
    AN --> MSG

    MSG --> ME
    MSG --> OR
    MSG --> CR
    MSG --> LQ
    MSG --> AN

    ME --> SLED
    OR --> SLED
    AN --> DUCK
    AN --> PQ

    VG --> MSG
    DF --> OR
```

## Design Principles

### 1. Modular Architecture

Each component is a separate crate with well-defined interfaces:

- **Loose coupling** - Modules communicate through message passing
- **Independent deployment** - Features can be enabled/disabled at compile time
- **Clear boundaries** - Each module owns its domain

### 2. Event Sourcing

All state changes are captured as immutable events:

- Complete audit trail
- Point-in-time reconstruction
- Replay for debugging and testing

### 3. Lock-Free Data Structures

Critical paths use lock-free algorithms:

- Order book uses atomic operations
- Message queues are wait-free
- Minimal contention under load

### 4. Async Everything

Built on Tokio for scalable async I/O:

- Non-blocking operations
- Efficient resource utilization
- Thousands of concurrent connections

## Component Overview

| Component | Crate | Responsibility |
|-----------|-------|----------------|
| Orchestrator | `eventindex-core` | System lifecycle, module coordination |
| Market Engine | `market-engine` | Order matching, book management |
| Oracle | `oracle` | Data resolution, dispute handling |
| Compliance Router | `compliance-router` | Risk limits, position checks |
| Liquidity | `liquidity` | Market maker integration |
| Analytics | `analytics` | Metrics, probability surfaces |
| Data Engine | `data-engine` | DuckDB queries, Parquet export |
| API Gateway | `api-gateway` | HTTP/WebSocket API |
| Messaging | `messaging` | Internal NNG message bus |
| Venue Gateway | `venue-gateway` | External venue connectivity |
| Broker API | `broker-api` | Broker integration layer |

## Technology Stack

| Layer | Technology | Purpose |
|-------|------------|---------|
| Language | Rust 1.82+ | Performance, safety |
| Async Runtime | Tokio | Async I/O |
| Web Framework | Axum | HTTP/WebSocket API |
| Messaging | NNG (nanomsg-next-gen) | Inter-module communication |
| Hot Storage | Sled | Embedded key-value store |
| Analytics DB | DuckDB | OLAP queries |
| Archive Format | Parquet | Columnar data storage |
| Scripting | Lua 5.4, WASM | Market maker logic |
| Cryptography | Ed25519 (dalek) | Signatures, attestation |

## Deployment Topology

### Single Node (Development)

All modules run in a single process:

```
┌─────────────────────────────────────────┐
│              EventIndex                  │
│  ┌──────────────────────────────────┐   │
│  │ API Gateway (:8080)              │   │
│  ├──────────────────────────────────┤   │
│  │ Market Engine | Oracle | Compliance│  │
│  ├──────────────────────────────────┤   │
│  │ Sled | DuckDB | Parquet          │   │
│  └──────────────────────────────────┘   │
└─────────────────────────────────────────┘
```

### Multi-Node (Production)

Components scale independently:

```
┌─────────────────┐     ┌─────────────────┐
│   API Gateway   │────▶│  Load Balancer  │
│   (N replicas)  │     └─────────────────┘
└────────┬────────┘
         │
    ┌────┴────┐
    ▼         ▼
┌────────┐ ┌────────┐
│ Market │ │ Market │
│Engine 1│ │Engine 2│
└────────┘ └────────┘
    │         │
    └────┬────┘
         ▼
   ┌──────────┐
   │ Shared   │
   │ Storage  │
   └──────────┘
```

## Next Steps

- [Modules](modules.md) - Detailed module documentation
- [Data Flow](data-flow.md) - Request lifecycle
- [Deployment](../operations/deployment.md) - Production setup
