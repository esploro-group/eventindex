# EventIndex Platform

EventIndex delivers **enterprise event-risk hedging with venue-grade liquidity**. Treasury and risk teams express timing, regulatory, and macro exposures in a CFO/CRO-native terminal; when desired, exposure routes to a CFTC-aligned venue where professional market makers provide depth. The system ships as a single Rust binary with pluggable modules so enterprises, venues, and liquidity providers all operate on the same hardened stack.

## Mission & Positioning

- **Identity:** Event-indexed risk, treasury, and forecasting infrastructure for CFOs and CROs.
- **Narrative:** “Enterprise event hedging & timing-risk platform with venue liquidity” → avoids any betting/prediction framing.
- **Personas:** Enterprise hedgers (treasury, FP&A, supply chain, regulatory affairs), CRO/compliance teams, regulated venues (DCM/SEF), and professional market makers.
- **Forbidden Surfaces:** sports, entertainment, terror, crime, assassination, mass-casualty, lottery, youth events, and any contract primarily driven by MNPI without a compliance wall.

### Value Proposition

1. **Legitimacy Layer:** Transforms enterprise forecasting into regulated event-derivatives infrastructure.
2. **Single Binary Deployment:** SOC2/SOX-friendly rollout with minimal operational complexity.
3. **Liquidity Confidence:** Embedded MM hooks and venue connectivity ready on day one.
4. **Auditability:** Rkyv + Parquet + signed attestations for regulators, auditors, and boards.

## Product Pillars

1. **Enterprise Hedging First** – Surfaces originate from bona fide treasury, supply-chain, and regulatory risks. Contracts focus on CPI surprises, FAA downtime, FDA windows, energy outages, and similar calendar shocks.
2. **Venue as Liquidity Release Valve** – Approved risk transfers clear through a regulated venue so market makers quote interval/binary ladders with deterministic settlement and audit.
3. **Compliance-Rich Control Plane** – Event Qualification Committee workflow, MNPI attestations, and geofenced routing ensure only admissible surfaces ever reach order flow.
4. **Ledgered Resolution + Data** – Oracles, attestations, and Parquet/DuckDB exports keep forecasting, audit, and analytics teams aligned on truth sets.

## Technical Topology

```
┌─────────────────────────┐
│ EventIndex Binary (Rust)│
│ Orchestrator + Loader   │
└───────────────┬─────────┘
                │ async-nng mesh
────────────────┼───────────────────────
                │
Modules
  • Market Engine (interval + edge strike ladder, MM hooks)
  • Compliance Router (policy graph, wasm policies)
  • Oracle Aggregation & Resolution Layer (signed feeds, dispute ladder)
  • Liquidity & Risk (quote surfaces, Kelly/Brier analytics)
  • API Gateway (REST/gRPC/WebSocket over NNG)
  • Data Engine (Parquet, DuckDB, forecasting surfaces)
  • Storage (sled hot KV, Rkyv snapshots, S3 cold ledger)
  • Reporting (sqlx schemas for CFTC CA/PCR/LTR)
  • Audit (attestation log, Ed25519 signatures)
```

### Storage & Data Tiers

- **Hot:** sled for matching, orders, positions
- **Warm:** Rkyv Merkle snapshots for deterministic replay
- **Cold:** S3 Parquet archives, queryable via embedded DuckDB for analytics and CFO dashboards

### Messaging

- `async-nng` fabric with Req/Rep for control and Pub/Sub for markets + settlement ticks
- Zero-copy distribution plus backpressure-aware relays for regional clusters and global routing

### Packaging & Build

- Single Rust binary with orchestrator + module loader; sidecars are disallowed to maintain a strict internal boundary.
- Feature flags (e.g., `cargo build --features="mm,oracle,router,data"`) tailor deployments for venues, makers, or enterprise-only hedging stacks.
- Blue/green rollouts rely on deterministic versioned binaries and Rkyv snapshot compatibility testing.

## Contract Surfaces

Initial focus spans twelve admissible surfaces; eight are selected per launch program:

- **Macro:** CPI deviation buckets, Core PCE deviation, NFP surprise, FOMC rate corridors
- **Regulatory:** FDA approval windows, FAA disruption windows, EPA ruling windows, SEC effective-date windows
- **Infrastructure/Weather:** NOAA severe-event thresholds, ISO energy outage hours, port congestion duration, semiconductor facility delay windows

Each surface offers edge strike resolution nodes plus interval claims so hedgers can measure partial deviations (e.g., CPI surprise bands or FAA downtime ladders).

## Compliance & Governance

- **Event Qualification Committee:** enterprise risk officer, venue compliance, and an external arbitrator approve each surface
- **Resolution Standards:** documented sources, timestamp hierarchy, and fallback rules prior to listing
- **MNPI & Conflicts:** signed attestations from hedgers; policy graph enforces jurisdictional and role-based access, auto-rejecting prohibited categories (sports, crime, war, juvenile, entertainment)
- **Geofencing:** hard blocks for unlicensed retail regions (UK/EU/CA/AU/SG retail); approval routing ensures only venue-approved venues interact with external liquidity providers

See `docs/compliance.md` for deeper process maps.

## Security & Audit

- Ed25519 keypairs per market domain and oracle feed.
- Rkyv snapshot signing plus tamper-proof audit logs guard regulator replay needs.
- Policy-managed secrets; hardware-backed key storage is recommended for venues and MM gateways.
- Compliance router hot-reloads wasm policies without restarts to apply new rulebooks instantly.

## Venue + Market-Making Envelope

- Quote bands and inventory bounds keep market makers aligned with spread and exposure limits
- Maker rebates reward tight quoting; spoofing and wash-trade detectors monitor the ladder
- Liquidity analytics track probabilistic price envelopes and Brier drift to identify stale books

## Roadmap Snapshot

- **Q1:** Matching engine, compliance router, audit ledger, async-nng mesh, sled hot state, Parquet exports.
- **Q2:** Oracle aggregator, dispute ladder, compliance rulebook v1, liquidity API + MM scripting (Lua/WASM).
- **Q3:** Enterprise forecasting app layer, data terminals, implied curve visualizations, RWA insurance integrations.
- **Q4:** Broker/API GTM, two enterprise lighthouse pilots, MM capital program (3–4 shops).
See `docs/roadmap.md` for expanded detail.

## Directory

- `docs/architecture.md` – component breakdown, data flow, and deployment guidance
- `docs/compliance.md` – governance, MNPI, jurisdictional rules
- `docs/contracts.md` – templates, resolution triggers, hedging examples
- `docs/product.md` – positioning, personas, CFO terminal, language guidelines
- `docs/roadmap.md` – quarterized delivery plan

## Next Steps

1. Freeze the first eight surfaces per enterprise pilot (see `docs/contracts.md`).
2. Confirm whether each pilot routes internally only or also lists on the venue on day one.
3. Choose the lead CFO metric (Budget Variance from Regulatory Delay, Macro Print Shock Absorption, or Compliance Timeline Volatility) for terminal launch (reference `docs/product.md`).
