# Oracle System

The Oracle system provides reliable, decentralized resolution of event outcomes with built-in dispute mechanisms.

## Overview

The Oracle is responsible for:

- **Data aggregation** - Collecting outcomes from multiple sources
- **Confidence scoring** - Assessing reliability of reported data
- **Resolution proposal** - Determining the winning interval
- **Dispute handling** - Managing challenges to proposed outcomes
- **Final settlement** - Triggering payouts after resolution

## Resolution Flow

```mermaid
graph LR
    A[Event Closes] --> B[Data Collection]
    B --> C[Aggregation]
    C --> D{Confidence >= Threshold?}
    D -->|Yes| E[Propose Resolution]
    D -->|No| F[Extended Collection]
    F --> C
    E --> G[Dispute Window]
    G -->|No Disputes| H[Final]
    G -->|Disputed| I[Panel Review]
    I --> H
    H --> J[Settlement]
```

## Data Sources

The Oracle aggregates data from multiple trusted sources:

### Source Types

| Type | Example | Use Case |
|------|---------|----------|
| Official API | NOAA Weather | Temperature, precipitation |
| Market Data | Exchange feeds | Price-based events |
| Verified Oracles | Chainlink | Decentralized data |
| Custom Feeds | Internal systems | Proprietary events |

### Source Configuration

```toml
[[oracle.sources]]
name = "noaa"
type = "api"
url = "https://api.weather.gov/..."
weight = 1.0
min_confidence = 0.9

[[oracle.sources]]
name = "weatherapi"
type = "api"
url = "https://api.weatherapi.com/..."
weight = 0.8
min_confidence = 0.85
```

## Aggregation

### Confidence Calculation

Each source provides a value and confidence level:

```
Source 1: 27.5°C (confidence: 0.95)
Source 2: 27.4°C (confidence: 0.92)
Source 3: 27.6°C (confidence: 0.88)
```

Weighted aggregation:

```
weighted_value = Σ(value_i × confidence_i × weight_i) / Σ(confidence_i × weight_i)
aggregate_confidence = Σ(confidence_i × weight_i) / n
```

Result:
```
Aggregated: 27.5°C (confidence: 0.91)
```

### Threshold Requirements

```bash
# Minimum sources required for aggregation
ORACLE_AGGREGATION_MIN_SOURCES=2

# Required confidence level for resolution
ORACLE_AGGREGATION_CONFIDENCE_THRESHOLD=0.85
```

If thresholds aren't met, collection continues until:
- Thresholds are met, or
- Extended deadline passes (escalates to manual review)

## Resolution Proposal

When confidence threshold is met, a resolution is proposed:

```json
{
  "surface_id": "temp-nyc-july",
  "resolution_id": "res-123456",
  "proposed_outcome": {
    "interval": {"lower": 25, "upper": 30},
    "raw_value": 27.5
  },
  "confidence": 0.91,
  "sources": [
    {"name": "noaa", "value": 27.5, "confidence": 0.95},
    {"name": "weatherapi", "value": 27.4, "confidence": 0.92},
    {"name": "accuweather", "value": 27.6, "confidence": 0.88}
  ],
  "proposed_at": "2024-07-04T23:59:59Z",
  "dispute_window_ends": "2024-07-05T23:59:59Z"
}
```

### Interval Determination

The raw value is mapped to intervals:

```
Raw value: 27.5°C

Intervals:
  [0, 20)   → No
  [20, 25)  → No
  [25, 30)  → YES (27.5 falls here)
  [30, 100) → No

Winning interval: [25, 30)
```

## Dispute Window

After proposal, a dispute window allows challenges:

### Window Duration

```bash
# Initial dispute window
ORACLE_DISPUTE_WINDOW_HOURS=24

# Extended window for panel review
ORACLE_PANEL_DISPUTE_WINDOW_HOURS=48
```

### Filing a Dispute

```http
POST /api/v1/oracle/disputes
Content-Type: application/json

{
  "resolution_id": "res-123456",
  "reason": "Source data inconsistency",
  "evidence": {
    "type": "alternative_source",
    "source": "local_weather_station",
    "value": 24.8,
    "documentation_url": "https://..."
  },
  "stake": 1000
}
```

### Dispute Stakes

Disputers must stake tokens:

- **Valid dispute**: Stake returned + reward
- **Invalid dispute**: Stake forfeited

### Dispute Types

| Type | Description | Resolution |
|------|-------------|------------|
| Source Error | Data source reported incorrectly | Re-query sources |
| Aggregation Error | Calculation mistake | Recalculate |
| Interval Mapping | Wrong interval selected | Review mapping |
| Timing Issue | Data from wrong timestamp | Review timing |

## Panel Review

If disputes aren't resolved automatically, escalate to panel review:

### Panel Composition

- **3-5 reviewers** selected from trusted oracles
- **Majority vote** determines outcome
- **Cryptographic attestation** of votes

### Review Process

```mermaid
sequenceDiagram
    participant D as Disputer
    participant O as Oracle
    participant P as Panel
    participant S as System

    D->>O: File Dispute
    O->>O: Automatic Review
    O-->>D: Cannot Auto-Resolve
    O->>P: Escalate to Panel
    P->>P: Review Evidence
    P->>P: Cast Votes
    P->>S: Submit Decision
    S->>S: Finalize Resolution
    S-->>D: Dispute Result
```

### Panel Decision

```json
{
  "resolution_id": "res-123456",
  "panel_decision": {
    "outcome": "dispute_rejected",
    "votes": {
      "uphold_original": 4,
      "accept_dispute": 1
    },
    "reasoning": "Original sources verified, local station calibration error",
    "decided_at": "2024-07-06T12:00:00Z"
  }
}
```

## Final Resolution

After dispute window closes (or panel decides):

```json
{
  "resolution_id": "res-123456",
  "status": "final",
  "winning_interval": {"lower": 25, "upper": 30},
  "raw_value": 27.5,
  "finalized_at": "2024-07-05T23:59:59Z",
  "attestation": {
    "signature": "base64-signature",
    "public_key": "base64-pubkey"
  }
}
```

### Cryptographic Attestation

Resolutions are signed using Ed25519:

```python
from nacl.signing import SigningKey

# Create attestation
resolution_hash = hash(resolution_data)
signature = signing_key.sign(resolution_hash)

# Verify attestation
verify_key.verify(signature)
```

## Settlement

After final resolution, automatic settlement:

### Payout Calculation

For each position in the winning interval:

```
payout = quantity × 1.0
profit = payout - (quantity × entry_price)
```

For positions in losing intervals:

```
payout = 0
loss = quantity × entry_price
```

### Settlement Process

1. **Lock positions** - Prevent further trading
2. **Calculate payouts** - Per-position amounts
3. **Credit winners** - Add to cash balance
4. **Debit losers** - Already paid at entry
5. **Archive** - Store in Parquet for compliance

## Monitoring

### Resolution Status

```http
GET /api/v1/oracle/resolutions/res-123456
```

### Subscribe to Updates

```javascript
ws.subscribe('resolution:temp-nyc-july', (update) => {
  console.log(`Resolution status: ${update.status}`);
});
```

### Metrics

| Metric | Description |
|--------|-------------|
| `oracle_resolutions_total` | Total resolutions |
| `oracle_disputes_total` | Total disputes filed |
| `oracle_dispute_success_rate` | % of upheld disputes |
| `oracle_avg_confidence` | Average resolution confidence |
| `oracle_resolution_latency_ms` | Time from close to final |

## Configuration

### Oracle Settings

```bash
# Aggregation settings
ORACLE_AGGREGATION_MIN_SOURCES=2
ORACLE_AGGREGATION_CONFIDENCE_THRESHOLD=0.85

# Dispute windows
ORACLE_DISPUTE_WINDOW_HOURS=24
ORACLE_PANEL_DISPUTE_WINDOW_HOURS=48

# Panel settings
ORACLE_PANEL_SIZE=5
ORACLE_PANEL_QUORUM=3
```

## Best Practices

1. **Multiple sources** - Always configure at least 3 sources
2. **Source diversity** - Use different providers, not just different endpoints
3. **Confidence calibration** - Test source reliability before production
4. **Dispute monitoring** - Alert on dispute filings
5. **Panel availability** - Ensure reviewers are available during events
