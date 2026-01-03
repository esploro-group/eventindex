# Data Flow

Understanding how data flows through EventIndex from request to settlement.

## Order Lifecycle

```mermaid
sequenceDiagram
    participant C as Client
    participant GW as API Gateway
    participant CR as Compliance
    participant ME as Market Engine
    participant ST as Storage

    C->>GW: Submit Order
    GW->>GW: Validate Request
    GW->>CR: Pre-Trade Check
    CR->>CR: Position Limits
    CR->>CR: Concentration Check
    CR-->>GW: Approved
    GW->>ME: Route Order
    ME->>ME: Match Order
    ME->>ST: Persist Trade
    ME-->>GW: Execution Report
    GW-->>C: Order Confirmation
```

### 1. Order Submission

Client submits order via REST API:

```http
POST /api/v1/portfolio/{hedger_id}/orders
Content-Type: application/json

{
  "surface_id": "temp-nyc-july",
  "side": "buy",
  "order_type": "limit",
  "price": 0.46,
  "quantity": 50,
  "interval": {"lower": 25, "upper": 30},
  "time_in_force": "gtc"
}
```

### 2. Pre-Trade Compliance

Before routing, the Compliance Router validates:

| Check | Description |
|-------|-------------|
| Position Limit | Would this exceed max position? |
| Concentration | Would this concentrate too much in one interval? |
| Daily Volume | Would this exceed daily volume cap? |
| Margin | Is there sufficient margin? |

### 3. Order Matching

The Market Engine matches orders using price-time priority:

```
Order Book (Interval 25-30):
┌──────────────────────────────────────┐
│  BIDS              │  ASKS           │
│  0.46 x 50  ←NEW   │  0.48 x 100     │
│  0.45 x 100        │  0.49 x 50      │
│  0.44 x 75         │  0.50 x 200     │
└──────────────────────────────────────┘
```

Matching scenarios:

- **No match**: Order rests on book
- **Partial fill**: Remaining quantity rests
- **Full fill**: Order removed from book

### 4. Trade Persistence

Executed trades are persisted to:

1. **Sled** (hot storage) - Immediate durability
2. **Event log** - Append-only audit trail
3. **Analytics queue** - Async analytics updates

## Market Data Flow

```mermaid
flowchart LR
    subgraph Sources
        OR[Order Book]
        TR[Trades]
    end

    subgraph Processing
        AGG[Aggregator]
        CALC[Calculator]
    end

    subgraph Output
        API[REST API]
        WS[WebSocket]
        PQ[Parquet]
    end

    OR --> AGG
    TR --> AGG
    AGG --> CALC
    CALC --> API
    CALC --> WS
    CALC --> PQ
```

### Real-Time Updates

WebSocket subscribers receive updates on:

| Channel | Update Type | Frequency |
|---------|-------------|-----------|
| `book:{surface_id}` | Order book changes | Every change |
| `trades:{surface_id}` | Executed trades | Every trade |
| `prices:{surface_id}` | Last trade price | Throttled 100ms |
| `portfolio:{hedger_id}` | Position changes | Every change |

### Analytics Pipeline

```
Raw Trades
    ↓
Time Aggregation (1m, 5m, 1h, 1d)
    ↓
OHLCV Calculation
    ↓
TWAP/VWAP Computation
    ↓
Probability Surface Update
    ↓
DuckDB Storage
    ↓
Parquet Archive (daily)
```

## Resolution Flow

```mermaid
stateDiagram-v2
    [*] --> Open: Event Created
    Open --> DataCollection: Trading Closes
    DataCollection --> Aggregation: Sources Report
    Aggregation --> Proposed: Consensus Reached
    Proposed --> DisputeWindow: Resolution Proposed
    DisputeWindow --> Final: No Dispute
    DisputeWindow --> PanelReview: Dispute Filed
    PanelReview --> Final: Panel Decision
    Final --> Settlement: Outcome Confirmed
    Settlement --> [*]: Payouts Complete
```

### 1. Data Collection

Oracle aggregates data from multiple sources:

```
Source 1: 27.5°C (confidence: 0.95)
Source 2: 27.4°C (confidence: 0.92)
Source 3: 27.6°C (confidence: 0.88)
─────────────────────────────────────
Aggregated: 27.5°C (confidence: 0.91)
```

### 2. Resolution Proposal

When confidence threshold is met:

```json
{
  "surface_id": "temp-nyc-july",
  "outcome": {"interval": {"lower": 25, "upper": 30}},
  "confidence": 0.91,
  "sources": ["noaa", "weather.com", "accuweather"],
  "proposed_at": "2024-07-04T23:59:59Z",
  "dispute_window_ends": "2024-07-05T23:59:59Z"
}
```

### 3. Dispute Window

During the 24-hour window:

- Participants can file disputes with evidence
- Multiple disputes extend to panel review
- No disputes → resolution becomes final

### 4. Settlement

Final resolution triggers settlement:

1. Calculate payouts per position
2. Credit winning positions
3. Debit losing positions
4. Update portfolio balances
5. Archive to Parquet

## Storage Layers

```
┌─────────────────────────────────────────────────────┐
│                    Access Pattern                    │
├─────────────────────────────────────────────────────┤
│  Hot Path (< 1ms)                                   │
│  └─ Sled: Order books, positions, recent trades    │
├─────────────────────────────────────────────────────┤
│  Warm Path (< 100ms)                                │
│  └─ DuckDB: Analytics queries, aggregations        │
├─────────────────────────────────────────────────────┤
│  Cold Path (> 1s)                                   │
│  └─ Parquet: Historical archives, compliance       │
└─────────────────────────────────────────────────────┘
```

### Data Retention

| Data Type | Hot (Sled) | Warm (DuckDB) | Cold (Parquet) |
|-----------|------------|---------------|----------------|
| Order Book | Current | N/A | N/A |
| Trades | 24 hours | 90 days | Forever |
| Positions | Current | 30 days | Forever |
| Analytics | N/A | 1 year | Forever |

## Error Handling

### Retry Strategy

Failed operations use exponential backoff:

```
Attempt 1: Immediate
Attempt 2: 100ms delay
Attempt 3: 400ms delay
Attempt 4: 1600ms delay
Attempt 5: 6400ms delay
→ Dead letter queue
```

### Circuit Breaker

External calls use circuit breaker pattern:

```
Closed → Half-Open → Open
   ↑         │         │
   └─────────┴─────────┘
        (on success)
```

States:
- **Closed**: Normal operation
- **Open**: Fail fast (5 failures in 60s)
- **Half-Open**: Test recovery (1 request)
