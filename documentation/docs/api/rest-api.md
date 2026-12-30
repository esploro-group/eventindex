# REST API Reference

The terminal REST API is served by the `eventindex-api` binary (crate
`api-gateway`). The machine-readable contract is
[`openapi/eventindex.openapi.yaml`](../integrations/openapi.md); it is
contract-tested against the axum router, so treat it as the source of truth.

**Base URL:** `http://127.0.0.1:8080` (change with `--host`/`--port` or
`API_HOST`/`API_PORT`)

!!! warning "Demo server"
    `eventindex-api` serves an in-memory demo dataset: one hedger
    (`HEDGE-PHARMA-001`), five surfaces and three market snapshots, plus
    simulated price history for the analytics endpoints. `--events` lists the
    events of a [file](../getting-started/configuration.md#events-file) instead
    of the demo surfaces. With an API key set, every
    route but `/health` needs `Authorization: Bearer <key>`; without one it
    binds loopback only (see [Authentication](authentication.md)). Order endpoints run the compliance router's
    pre-trade check and acknowledge orders that pass, but do not route
    anything to a venue.

## Conventions

Every endpoint except `/health` wraps its payload in an envelope:

```json
{ "success": true, "data": { "...": "..." }, "timestamp": "2026-01-01T00:00:00Z" }
```

Errors use the same envelope with `success: false` and an `error` string.
Handler-level errors (unknown hedger or surface, no price data, invalid analytics input) currently
return **HTTP 404** regardless of cause, except an order the compliance check
rejects, which returns **422** (see [Orders](#orders)):

```json
{ "success": false, "error": "Portfolio not found", "timestamp": "2026-01-01T00:00:00Z" }
```

Requests that fail axum's own extraction (malformed JSON body, an `order_id`
that is not a UUID) are rejected by axum with its default 4xx responses before
reaching a handler.

## Health

```http
GET /health
```

```json
{ "status": "healthy", "version": "0.1.0", "uptime_seconds": 0 }
```

Not wrapped in the envelope. `uptime_seconds` is not tracked yet and is always `0`.

## Portfolio

| Method | Path | Returns |
|---|---|---|
| `GET` | `/api/v1/hedgers` | List of hedger ids |
| `GET` | `/api/v1/portfolio/{hedger_id}` | Full `PortfolioView`: positions, unhedged exposures, CRR metrics, routing controls |
| `GET` | `/api/v1/portfolio/{hedger_id}/summary` | `PortfolioSummary` |
| `GET` | `/api/v1/portfolio/{hedger_id}/crr` | Calendar-risk reduction (CRR) dashboard |
| `GET` | `/api/v1/portfolio/{hedger_id}/positions` | Array of `SurfacePosition` |
| `GET` | `/api/v1/portfolio/{hedger_id}/exposures` | Array of `UnhedgedExposure` |
| `GET` | `/api/v1/portfolio/{hedger_id}/routing` | `RoutingControls` (limits, approved venues, auto-hedge settings) |
| `GET` | `/api/v1/portfolio/{hedger_id}/timeline` | Array of upcoming `TimelineEvent`s |

None of these take query parameters. An unknown `hedger_id` returns 404.

### Portfolio summary

```http
GET /api/v1/portfolio/HEDGE-PHARMA-001/summary
```

```json
{
  "success": true,
  "data": {
    "hedger_id": "HEDGE-PHARMA-001",
    "total_positions": 3,
    "total_notional": "...",
    "total_pnl": "...",
    "crr": "...",
    "unhedged_count": 2,
    "unhedged_value": 3500000.0
  },
  "timestamp": "..."
}
```

`unhedged_value` is the sum of `estimated_impact × probability` over the
hedger's unhedged exposures (in the demo: 5,000,000 × 0.4 + 2,500,000 × 0.6).
Fields shown as `"..."` are numbers derived from the demo positions and prices.
`crr` is the CRR dashboard's `calendar_risk_reduction` and is `null` when the
hedger has no exposure.

### CRR dashboard

`GET /api/v1/portfolio/{hedger_id}/crr` computes every figure from the
hedger's positions and exposures; see "CRR" and "Hedge ratio" in the
[glossary](../glossary.md) for the formulas. A field that has no data source
is `null`, not a placeholder:

| Field | Meaning |
|---|---|
| `calendar_risk_reduction` | `reduction_amount ÷ unhedged_exposure × 100`; `null` with no exposure |
| `budget_variance_protected` | Loss offset if every hedged event happens (not probability-weighted) |
| `hedged_vs_unhedged.unhedged_exposure` | Expected loss with no hedges: Σ impact × probability |
| `hedged_vs_unhedged.hedged_exposure` | Expected loss with current hedges: `unhedged_exposure − reduction_amount` |
| `hedged_vs_unhedged.reduction_amount` | Expected loss removed by positions on linked surfaces |
| `hedged_vs_unhedged.hedge_cost` | Cost basis of the linked positions (contracts × average price); negative when premium was received |
| `hedged_vs_unhedged.net_benefit` | `reduction_amount − hedge_cost` |
| `surface_performance[].trade_count` | Trades recorded on the surface |
| `surface_performance[].win_rate`, `avg_hold_time_hours` | `null` until closed-trade history is stored |
| `crr_trend` | Empty until CRR history is recorded |

In the demo only `FED-RATE-MAR` is linked to an exposure (EXP-002), and
the hedger is short 5,000 contracts on it, so the position adds 5,000 to that
loss: `reduction_amount` is −5,000 × 0.6 = −3,000 and CRR is about −0.086%.

### Unhedged exposure fields

| Field | Type | Notes |
|---|---|---|
| `exposure_id` | string | |
| `description` | string | |
| `category` | enum | `Regulatory`, `Macro`, `Infrastructure`, `Commodity`, `Corporate`, `Technology` |
| `estimated_impact` | number | Budget impact if the event goes against the plan |
| `probability` | number | 0 to 1 |
| `risk_date` | datetime or null | |
| `recommended_surface` | string or null | Surface that would hedge this exposure |
| `priority` | enum | `Critical`, `High`, `Medium`, `Low` |

See the OpenAPI spec for the full `SurfacePosition`, `CRRDashboard`,
`RoutingControls` and `TimelineEvent` schemas.

## Orders

| Method | Path | Behaviour |
|---|---|---|
| `POST` | `/api/v1/portfolio/{hedger_id}/orders` | Runs the pre-trade compliance check. `202 Accepted` with a new `order_id` and the check's result if it passes; `422` if it does not; `404` for an unknown hedger or surface. Accepted orders are stored in memory; none is routed or filled. |
| `GET` | `/api/v1/portfolio/{hedger_id}/orders` | The orders accepted for the hedger, newest first; `404` for an unknown hedger. Query: `surface_id`, `status` (e.g. `Accepted`, `Cancelled`), `limit` (default 20). |
| `DELETE` | `/api/v1/portfolio/{hedger_id}/orders/{order_id}` | Cancels an order accepted for this hedger and returns it with status `Cancelled` (again if already cancelled). `404` (`Order not found`) for any other id. |

### Submit an order

```http
POST /api/v1/portfolio/HEDGE-PHARMA-001/orders
Content-Type: application/json
```

```json
{
  "surface_id": "CPI-PRINT-Q1",
  "side": "Buy",
  "order_type": "Limit",
  "quantity": 1000,
  "price": 0.57,
  "time_in_force": "GTC",
  "routing": "InternalOnly"
}
```

| Field | Type | Required | Values |
|---|---|---|---|
| `surface_id` | string | yes | |
| `side` | string | yes | `Buy`, `Sell` |
| `order_type` | string or object | yes | `Market`, `Limit`, or `{"StopLimit": {"stop_price": 0.6}}` |
| `quantity` | integer | yes | |
| `price` | number or null | no | Limit price |
| `time_in_force` | string | yes | `GTC`, `Day`, `IOC`, `FOK` |
| `routing` | string or object | yes | `InternalOnly`, `BestExecution`, or `{"SpecificVenue": {"venue_id": "sim-venue"}}` |

Enum values are case-sensitive.

The order goes through the same compliance router as the MCP tool
`check_order_compliance` (see [MCP server](../integrations/mcp.md)):

- **Hedger**: tier, jurisdiction, roles and retail status come from the
  server's record for the hedger, since the request does not carry them. The
  demo hedger is an approved, institutional, tier 1 US hedger whose orders are
  placed by treasury (`HedgerProfile::default()`).
- **Surface**: the taxonomy is the surface's category in lower case
  (`regulatory`, `macro`, ...); listed surfaces count as EQC approved; the
  surface's expected resolution is the event time for pre-event freezes.
- **Order**: position limits are checked against the hedger's current net
  position on the surface; notional is the quantity at the limit price, else
  at the surface's last price, else at the full payout of 1 per contract. The
  check runs at the time of the request.
- The request has no attestation field, so an order that needs an MNPI
  attestation (for example, from a covered role) is rejected with `422` and
  decision `RequiresAttestation`.

Response (`202 Accepted`):

```json
{
  "success": true,
  "data": {
    "order_id": "4f1c3b9e-2d0a-4c55-9f0e-0a7d8b3c1e21",
    "status": "Accepted",
    "filled_quantity": 0,
    "average_price": null,
    "message": "Order accepted for HEDGE-PHARMA-001 on CPI-PRINT-Q1",
    "timestamp": "...",
    "compliance": {
      "approved": true,
      "decision": "Approved",
      "violations": [],
      "warnings": [],
      "required_attestations": [],
      "checked_at": "...",
      "policy_version": 1
    }
  },
  "timestamp": "..."
}
```

An order the check does not clear is not stored and does not appear in the
order history. Response (`422 Unprocessable Entity`), here for a buy of 100
`FDA-APPROVAL-XYZ` when the demo hedger already holds the 10,000-contract US
limit:

```json
{
  "success": false,
  "error": "Order rejected by compliance: Position limit exceeded",
  "compliance": {
    "approved": false,
    "decision": { "Rejected": { "reason": "Position limit exceeded" } },
    "violations": [
      {
        "violation_type": "PositionLimitExceeded",
        "severity": "Error",
        "description": "Resulting position 10100 exceeds the absolute position limit of 10000",
        "policy_node_id": null,
        "details": { "current_position": "10000", "order_quantity": "100", "max_position": "10000" }
      }
    ],
    "warnings": [],
    "required_attestations": [],
    "checked_at": "...",
    "policy_version": 1
  },
  "timestamp": "..."
}
```

To check an order without submitting it, or with an attestation, use
`check_order_compliance` or the `compliance_router::ComplianceChecker` API
directly.

## Surfaces

| Method | Path | Returns |
|---|---|---|
| `GET` | `/api/v1/surfaces` | Array of `{surface_id, name, category, status, expected_resolution}` |
| `GET` | `/api/v1/surfaces/{surface_id}/market` | `MarketDataSnapshot`: `best_bid`, `best_ask`, `last_price`, `volume_24h`, `implied_probability`, `timestamp` |

The demo dataset has market snapshots for `FDA-APPROVAL-XYZ`,
`FED-RATE-MAR` and `CPI-PRINT-Q1`; other surface ids return 404.

## Analytics

The analytics routes read from an in-memory `analytics::MemoryStore`. On
startup `eventindex-api` loads 100 simulated price observations each for the
sample surfaces `FDA-DRUG-001` and `CPI-2024-Q1`; other surfaces have no data.

| Method | Path | Query parameters |
|---|---|---|
| `GET` | `/api/v1/analytics/prices/{surface_id}` | `from`, `to`, `lookback_hours` |
| `GET` | `/api/v1/analytics/prices/{surface_id}/latest` | |
| `GET` | `/api/v1/analytics/prices/{surface_id}/ohlcv` | `from`, `to`, `lookback_hours`, `resolution` |
| `GET` | `/api/v1/analytics/prices/{surface_id}/twap` | `from`, `to`, `lookback_hours` |
| `GET` | `/api/v1/analytics/prices/{surface_id}/vwap` | `from`, `to`, `lookback_hours` |
| `GET` | `/api/v1/analytics/prices/{surface_id}/volume-profile` | `from`, `to`, `lookback_hours` (20 buckets) |
| `GET` | `/api/v1/analytics/probability/{surface_id}` | `resolution_date` (required), `surface_type` |
| `GET` | `/api/v1/analytics/heatmap/{surface_id}` | `resolution_date` (required), `surface_type` |
| `GET` | `/api/v1/analytics/correlation` | `surfaces` (required, comma-separated, at least two), `from`, `to`, `lookback_hours` |
| `GET` | `/api/v1/analytics/stats` | |

- `from` / `to` are RFC 3339 timestamps. When `from` is absent the window is
  the last `lookback_hours` hours (default 24); `to` defaults to now. Values
  that do not parse are ignored and the defaults apply.
- `resolution` for OHLCV is one of `second`, `minute` (default), `5min`,
  `15min`, `hour`, `4hour`, `day`, `week`.
- `surface_type` is one of `fda`, `clinical`, `earnings`, `economic`, `regulatory`.

## CORS

No cross-origin requests are allowed by default. List the browser origins
that may call the API with `--cors-origin` (or `EVENTINDEX_API_CORS_ORIGINS`);
see [Authentication](authentication.md#cors).

## Authentication

With `--auth static-token`, requests without a valid key get `401` and keys
whose role or hedger does not allow the request get `403`. See
[Authentication](authentication.md).
