# Product Identity & Experience

## Mission Statement

Provide CFOs and CROs with a treasury-grade platform that transforms unpredictable regulatory, macro, and infrastructure calendars into hedgeable, auditable exposures. Venue liquidity is available as a release valve, but enterprise hedging remains the origin of every contract.

## Personas & Responsibilities

| Persona | Goals | Platform Role |
| --- | --- | --- |
| **CFO / Treasury / FP&A** | Reduce calendar-driven budget variance, visualize hedged vs unhedged exposures, justify risk-transfer spend to boards. | Operate the terminal, request new surfaces, authorize venue routing thresholds. |
| **CRO / Compliance / General Counsel** | Maintain MNPI walls, ensure only admissible surfaces list, produce audit evidence. | Own compliance router policies, run EQC, manage attestations. |
| **Venue Operations (DCM/SEF)** | List compliant event contracts, connect to regulated participants, handle reporting. | Deploy feature flags for matching, reporting, and surveillance. |
| **Market Makers / Liquidity Providers** | Quote interval ladders with predictable rules, monitor inventory, earn maker rebates. | Use MM toolkit, abide by quote bands and inventory bounds. |

## Product Pillars

1. **Enterprise Hedging Origin** – Every surface starts with bona fide exposure (CPI surprise, FAA downtime, FDA window, etc.).
2. **Venue Relay Mode** – Routing to external liquidity happens only after compliance approval; the same deterministic binary powers enterprise and venue environments.
3. **Compliance Wall First** – EQC, MNPI attestations, policy graph, and jurisdiction controls prevent non-admissible contracts.
4. **Audit-Ready Ledger** – Rkyv snapshots, signed resolution artifacts, and Parquet archives guarantee regulator replay.

## CFO Terminal Experience

- **Event Portfolio View:** shows hedged vs unhedged exposures, delta-of-delay heatmaps, and liquidity curves per surface.
- **Routing Controls:** CFO sets thresholds for when exposure should release to the venue; CRO approvals are required for cross-border routing.
- **Forecast Integration:** DuckDB-backed analytics show implied probability curves vs budget assumptions.
- **Language:** UI uses “approval window deviation,” “timing delta hedging,” “macro surprise corridor,” and “regulatory event interval.”

## Venue Relay Experience

- **Order Fabric:** async-nng mesh connects enterprise desks to venue gateways with zero-copy fan-out.
- **Maker Controls:** Quote bands, inventory bounds, and spoofing/wash trade detectors keep depth healthy.
- **Reporting:** sqlx schemas auto-produce CA/PCR/LTR filings and MM telemetry exports.

## Terminology

- EventIndex is not a "prediction market", "betting" or "binary outcome" platform.
- Preferred terms: "event-indexed hedging", "timing-risk transfer", "regulatory event intervals" and "macro surprise corridors".
- Calendar-Risk Reduction (CRR) is the headline metric in the terminal.

## Flagship Metrics

- **CRR (Calendar-Risk Reduction):** % reduction in budget variance from timing events.
- **RPM (Resolution Probability Markets):** accuracy of interval/binary outcomes vs realized events.
- **MML (Market-Maker Liquidity):** depth + spread compliance vs quote bands.
- **CAR (Compliance Adjudication Reliability):** dispute rate and time-to-resolution.

## Candidate CFO Metrics

Alternative metrics a deployment can surface alongside CRR:

1. **Budget Variance from Regulatory Delay (BVRD)** – Measures variance tied to regulatory approvals (e.g., FDA, FAA, SEC). Links payouts directly to budget offsets.
2. **Macro Print Shock Absorption (MPSA)** – Quantifies how CPI/PCE/NFP surprises impact P&L and how hedges absorb shocks.
3. **Compliance Timeline Volatility (CTV)** – Focuses on CRO/GC risk by tracking deviation in regulatory timeline commitments.

## Surface Selection Process

1. **Identify exposures** across Macro, Regulatory, and Infrastructure/Weather families.
2. **Select a small initial set of surfaces** (see `docs/contracts.md` for examples).
3. **Document hedger intent** (budget protection, supply-chain resilience, etc.).
4. **Attach resolution standards** with data sources and dispute ladders.
5. **Approve routing** (internal-only vs venue-listed) with CFO + CRO sign-off.

## Language Cheat Sheet

| Instead of | Use |
| --- | --- |
| Prediction | Event-indexed hedging |
| Betting | Timing-risk transfer |
| Binary outcome | Interval ladder node |
| Market | Surface |
| Bet | Hedge |
