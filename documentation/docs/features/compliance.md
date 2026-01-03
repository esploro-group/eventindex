# Compliance

The Compliance Router enforces risk limits, position controls, and regulatory requirements across all trading activity.

## Overview

Key capabilities:

- **Pre-trade checks** - Validate orders before execution
- **Position limits** - Maximum position sizes per participant
- **Concentration limits** - Prevent excessive single-surface exposure
- **Volume limits** - Daily trading caps
- **Audit trail** - Complete compliance logging

## Risk Controls

### Position Limits

Maximum position size per hedger per surface:

```bash
COMPLIANCE_POSITION_LIMIT=100000
```

**Enforcement:**

- Orders that would exceed the limit are rejected
- Both long and short positions count toward the limit
- Net position = |long contracts| + |short contracts|

```
Current position: 80,000 contracts (long)
Order: Buy 25,000 contracts

Check: 80,000 + 25,000 = 105,000 > 100,000
Result: REJECTED (position limit exceeded)
```

### Concentration Limits

Maximum exposure to a single surface as percentage of portfolio:

```bash
COMPLIANCE_CONCENTRATION_LIMIT_PCT=0.10  # 10%
```

**Calculation:**

```
Surface notional: $15,000
Total portfolio: $100,000
Concentration: 15%

Check: 15% > 10%
Result: REJECTED (concentration limit exceeded)
```

### Daily Volume Limits

Maximum daily trading volume:

```bash
COMPLIANCE_DAILY_VOLUME_LIMIT=1000000
```

**Tracking:**

- Resets at midnight UTC
- Includes both buys and sells
- Partial fills count toward limit

## Pre-Trade Checks

### Validation Flow

```mermaid
graph TD
    A[Order Received] --> B{Valid Format?}
    B -->|No| C[REJECT: Invalid]
    B -->|Yes| D{Position Limit OK?}
    D -->|No| E[REJECT: Position Limit]
    D -->|Yes| F{Concentration OK?}
    F -->|No| G[REJECT: Concentration]
    F -->|Yes| H{Daily Volume OK?}
    H -->|No| I[REJECT: Volume Limit]
    H -->|Yes| J{Margin Sufficient?}
    J -->|No| K[REJECT: Insufficient Margin]
    J -->|Yes| L[APPROVED]
```

### Check Results

```json
{
  "order_id": "ord-123",
  "compliance_check": {
    "approved": false,
    "checks": [
      {"name": "position_limit", "passed": true},
      {"name": "concentration", "passed": false, "limit": 0.10, "current": 0.15},
      {"name": "daily_volume", "passed": true},
      {"name": "margin", "passed": true}
    ],
    "rejection_reason": "CONCENTRATION_LIMIT_EXCEEDED"
  }
}
```

## Margin Requirements

### Initial Margin

Required to open a position:

```
Initial Margin = Quantity × Price × Margin Rate

Example:
  Quantity: 100 contracts
  Price: $0.50
  Margin Rate: 10%
  Initial Margin = 100 × $0.50 × 0.10 = $5.00
```

### Maintenance Margin

Minimum to maintain position:

```
Maintenance Margin = Initial Margin × 0.75

Example:
  Initial Margin: $5.00
  Maintenance Margin = $5.00 × 0.75 = $3.75
```

### Margin Calls

When equity falls below maintenance margin:

1. **Warning** - Alert sent to hedger
2. **Restriction** - New orders blocked
3. **Liquidation** - Positions forcibly closed

## Audit Trail

### Event Logging

All compliance events are logged:

```json
{
  "event_type": "compliance_check",
  "timestamp": "2024-07-01T12:00:00.123Z",
  "hedger_id": "hedger-001",
  "order_id": "ord-123",
  "surface_id": "temp-nyc-july",
  "checks": {
    "position_limit": {"passed": true, "limit": 100000, "current": 80000, "requested": 25000},
    "concentration": {"passed": false, "limit": 0.10, "current": 0.15}
  },
  "result": "rejected",
  "reason": "CONCENTRATION_LIMIT_EXCEEDED"
}
```

### Audit Queries

```http
GET /api/v1/compliance/audit?hedger_id=hedger-001&from=2024-07-01
```

Response:

```json
{
  "events": [
    {
      "timestamp": "2024-07-01T12:00:00Z",
      "type": "order_rejected",
      "reason": "CONCENTRATION_LIMIT_EXCEEDED",
      "order_id": "ord-123"
    }
  ],
  "total_count": 15,
  "page": 1
}
```

### Export for Regulators

```http
POST /api/v1/compliance/export
Content-Type: application/json

{
  "format": "csv",
  "from": "2024-01-01",
  "to": "2024-06-30",
  "hedger_ids": ["hedger-001", "hedger-002"]
}
```

## Compliance Reports

### Position Report

```http
GET /api/v1/compliance/reports/positions?date=2024-07-01
```

Response:

```json
{
  "report_date": "2024-07-01",
  "positions": [
    {
      "hedger_id": "hedger-001",
      "surface_id": "temp-nyc-july",
      "position": 50000,
      "position_limit": 100000,
      "utilization_pct": 50,
      "notional": 25000
    }
  ]
}
```

### Breach Report

```http
GET /api/v1/compliance/reports/breaches?from=2024-07-01
```

Response:

```json
{
  "breaches": [
    {
      "timestamp": "2024-07-01T14:30:00Z",
      "hedger_id": "hedger-003",
      "type": "position_limit",
      "limit": 100000,
      "actual": 102000,
      "resolved": true,
      "resolved_at": "2024-07-01T14:35:00Z"
    }
  ]
}
```

## Administrative Controls

### Limit Overrides

Authorized users can adjust limits:

```http
POST /api/v1/compliance/overrides
Content-Type: application/json
Authorization: Bearer admin-token

{
  "hedger_id": "hedger-001",
  "override_type": "position_limit",
  "new_limit": 150000,
  "reason": "Increased capital allocation",
  "expires_at": "2024-12-31T23:59:59Z"
}
```

### Trading Halts

Halt trading for a hedger:

```http
POST /api/v1/compliance/halt
Content-Type: application/json
Authorization: Bearer admin-token

{
  "hedger_id": "hedger-001",
  "reason": "Pending investigation",
  "halt_type": "full"
}
```

Halt types:
- `full` - All trading blocked
- `new_orders` - Only new orders blocked
- `increase_only` - Only position-reducing trades allowed

### Forced Liquidation

Force close positions:

```http
POST /api/v1/compliance/liquidate
Content-Type: application/json
Authorization: Bearer admin-token

{
  "hedger_id": "hedger-001",
  "surface_id": "temp-nyc-july",
  "quantity": 10000,
  "reason": "Margin call breach"
}
```

## Alerts

### Alert Configuration

```json
{
  "alerts": [
    {
      "name": "position_warning",
      "condition": "position_utilization > 0.80",
      "severity": "warning",
      "channels": ["email", "slack"]
    },
    {
      "name": "position_critical",
      "condition": "position_utilization > 0.95",
      "severity": "critical",
      "channels": ["email", "slack", "pagerduty"]
    },
    {
      "name": "margin_call",
      "condition": "equity < maintenance_margin",
      "severity": "critical",
      "channels": ["email", "slack", "sms"]
    }
  ]
}
```

### Alert Types

| Alert | Trigger | Action |
|-------|---------|--------|
| Position Warning | 80% of limit | Notification |
| Position Critical | 95% of limit | Notification + Restriction |
| Concentration Warning | 8% (of 10% limit) | Notification |
| Volume Warning | 80% of daily limit | Notification |
| Margin Warning | 125% of maintenance | Notification |
| Margin Call | Below maintenance | Notification + Restriction |

## Metrics

### Prometheus Metrics

| Metric | Description |
|--------|-------------|
| `compliance_checks_total` | Total checks performed |
| `compliance_rejections_total` | Orders rejected |
| `compliance_position_utilization` | Position usage % |
| `compliance_concentration` | Surface concentration |
| `compliance_daily_volume` | Current daily volume |

### Dashboard

```http
GET /api/v1/compliance/dashboard
```

Response:

```json
{
  "summary": {
    "total_hedgers": 150,
    "hedgers_at_limit": 3,
    "hedgers_approaching_limit": 12,
    "pending_margin_calls": 1
  },
  "top_positions": [
    {"hedger_id": "hedger-001", "surface_id": "temp-nyc-july", "utilization_pct": 95}
  ],
  "recent_rejections": 23,
  "alerts_active": 5
}
```

## Configuration

### Compliance Settings

```bash
# Position limits
COMPLIANCE_POSITION_LIMIT=100000
COMPLIANCE_POSITION_WARNING_PCT=0.80
COMPLIANCE_POSITION_CRITICAL_PCT=0.95

# Concentration limits
COMPLIANCE_CONCENTRATION_LIMIT_PCT=0.10
COMPLIANCE_CONCENTRATION_WARNING_PCT=0.08

# Volume limits
COMPLIANCE_DAILY_VOLUME_LIMIT=1000000

# Margin
COMPLIANCE_INITIAL_MARGIN_RATE=0.10
COMPLIANCE_MAINTENANCE_MARGIN_RATE=0.075

# Audit
COMPLIANCE_AUDIT_RETENTION_DAYS=2555  # 7 years
```

## Best Practices

1. **Set appropriate limits** - Balance risk management with trading flexibility
2. **Monitor utilization** - Track approaching limits proactively
3. **Regular audits** - Review compliance reports weekly
4. **Test alerts** - Verify alert channels work correctly
5. **Document overrides** - Maintain clear records of limit changes
6. **Automate exports** - Schedule regular compliance exports
