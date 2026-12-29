# Compliance & Governance

EventIndex treats regulatory alignment as a first-class module. Enterprises control contract admission, MNPI handling, and routing permissions before any venue interaction occurs.

## Event Qualification Workflow

1. **Proposal Intake** – Treasury/risk desk submits a surface describing economic exposure (e.g., “FDA approval window for Drug X before 30 June”).
2. **Event Qualification Committee (EQC)** – Composed of the enterprise risk officer, venue compliance lead, and an independent arbiter. EQC evaluates:
   - Bona fide hedging intent
   - Manipulation risk (e.g., internal disclosure policies, control over outcome)
   - Public verifiability of resolution sources
3. **Resolution Standard Document** – Codifies data sources, timestamp precedence, and fallback logic. Stored as a signed artifact.
4. **Compliance Router Deployment** – Policy graph updated with taxonomy, jurisdiction gate, position limits, and routing instructions.
5. **Venue Listing Approval** – Once enterprise risk indicates venue routing is allowed, the venue operations team lists the instrument and invites market makers.

## Policy Graph Controls

- **Hard Blocks:** taxonomies matched exactly and case-insensitively against a surface's taxonomy.
  - Default policy, from the categories in [17 CFR 40.11(a)(1)](https://www.ecfr.gov/current/title-17/chapter-I/part-40/section-40.11): `terrorism`, `assassination`, `war`, `gaming`.
  - Default policy, as a product choice not required by 17 CFR 40.11(a)(1): `sports`, `entertainment`, `elections`, `celebrity`.
  - Added by the sample `eventindex.toml`: `crime`, `mass-casualty`, `lottery`, `youth`.
  - Activity unlawful under State or Federal law (also in 40.11(a)(1)) is a per-event legal judgement made in EQC review, not a default taxonomy.
- **Jurisdiction:** hard geofencing for unlicensed retail regions (UK/EU/CA/AU/SG retail) with per-role overrides for regulated institutions.
- **Role Segmentation:** Tier 1 bona fide hedgers, Tier 2 liquidity providers, Tier 3 read-only observers. Routing, margin, and limits depend on tier.
- **MNPI Attestations:** Users sign MNPI statements for every event. Violations trigger automatic suspensions and SOC alerts.

## Resolution & Dispute Ladder

1. **T+0 Primary** – Automated oracle update from approved data feeds (gov APIs, adjudicator reports, newswire).
2. **T+X Panel** – Human committee (often the EQC plus subject-matter experts) confirms or overrides primary result.
3. **T+∞ Arbitrator** – Independent arbitrator for escalations; final decision signed and appended to attestation log.

All stages produce signed events (Ed25519) and are appended to Rkyv snapshots, enabling regulators to replay the entire lifecycle.

## Recordkeeping & Reporting

- **sled + Rkyv** maintain operational and snapshot state for on-demand examination.
- **S3 Parquet** stores cold ledger data with retention policies aligned to CFTC requirements.
- **sqlx Reporting Schemas** generate: Daily Large Trader Reports (LTR), Position Concentration Reports (PCR), and Compliance Activity (CA) filings.
- **Audit API** exposes immutable logs for SOC2/SOX, PCAOB, and OPC reviews.

## Surveillance & Enforcement

- **Spoofing / Wash Trade Detection:** analytics module monitors quote behavior, interval transitions, and self-matching attempts.
- **Inventory Bounds:** enforced automatically based on MM tier and EQC guidance.
- **Geofence Violations:** attempts are logged, blocked, and surfaced in compliance dashboards.

## Language & Messaging Guidelines

- Never use “prediction,” “betting,” or “binary” in user-facing materials. Preferred terms include “approval window deviation,” “timing delta hedging,” “macro surprise corridor,” and “regulatory event interval.”
- CFO/CRO communications emphasize Calendar-Risk Reduction (CRR) and budget variance stabilization.

## Incident Response

- **Policy Hot Reload:** Compliance Router updates via wasm modules with zero downtime.
- **Venue Coordination:** Automated notices to venue compliance when incidents involve listed instruments.
- **Regulator Outreach:** Pre-templated packages (resolution log, MNPI attestations, venue actions) keep investigations concise.
