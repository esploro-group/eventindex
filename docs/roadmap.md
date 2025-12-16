# Roadmap

EventIndex reaches “full functionality” when the platform can (a) originate hedges from enterprise surfaces, (b) route approved exposure to a regulated venue with professional market makers, (c) provide CFO/CRO terminals with Calendar-Risk Reduction metrics, and (d) deliver regulator-ready reporting, audit, and liquidity programs. The roadmap below aligns engineering, compliance, and GTM teams on that trajectory.

## Full-Functionality Goals

1. **Enterprise Hedging Foundation** – matching engine, compliance router, data spine, and audit ledger live.
2. **Oracle + Dispute Integrity** – deterministic resolution with signed feeds and arbitrator hooks.
3. **CFO/CRO Terminal** – portfolio, routing controls, CRR dashboards, and messaging guardrails.
4. **Venue Activation** – DCM/SEF integration, MM toolkit, reporting schemas, liquidity telemetry.
5. **Board-Grade Governance** – EQC operations, MNPI attestations, KPI instrumentation (RPM, MML, CAR, CRR).

## Q1 – Core Matching & Data Spine

- Deliver price-time matching engine with interval-claims ladder and edge strikes.
- Stand up async-nng mesh for Req/Rep control and Pub/Sub settlement feeds.
- Ship sled-based hot state plus Rkyv snapshotting for deterministic replay.
- Launch compliance router v0 (policy graph, wasm modules, hard-block taxonomies).
- Enable Parquet export + DuckDB projection for analytics backfills.
- Stand up audit ledger with Ed25519 signing.
- **Testing & Docs:** Establish Rust unit/integration test suites for matching/compliance modules; publish architecture + compliance docs (README links) as part of production readiness.

## Q2 – Oracle, Disputes, Liquidity Tooling

- Release Oracle Aggregation & Resolution Layer with multi-source fan-in and signed feed attestations.
- Implement dispute ladder (T+0 automated, T+X human panel, T+∞ arbitrator) with UI hooks.
- Finalize compliance rulebook v1 aligned to CFTC taxonomy (macro, regulatory, infrastructure surfaces).
- Expose liquidity API + MM scripting (Lua/WASM) for quote models.
- Harden sqlx reporting schemas for CA/PCR/LTR filings.
- Run first EQC certification cycle for eight launch surfaces.
- **Testing & Docs:** Add oracle/dispute ladder integration tests with deterministic fixtures; document EQC workflow, resolution standards, and reporting schemas for regulators.

## Q3 – Enterprise Experience & Data Products

- Build CFO/CRO terminal (portfolio view, routing controls, CRR dashboard).
- Launch data terminals with implied probability curves and delta-of-delay heatmaps.
- Integrate FP&A forecasting feeds; allow scenario ingestion into DuckDB models.
- Release RWA/insurance tie-ins for parametric triggers (NOAA, ISO outages).
- Publish board-ready narrative pack and compliance policy binder.
- **Testing & Docs:** Regression-suite for terminal UX/API contracts; update product + messaging docs; provide user guides for CFO/CRO teams.

## Q4 – Market Expansion & Capital Programs

- Broker/API GTM linking EventIndex surfaces into third-party trading stacks.
- Run two enterprise lighthouse pilots (pharma + airline or energy) with venue routing live.
- Stand up MM capital program (3–4 partner shops) with rebate schedules and telemetry.
- Expand contract set beyond initial eight (e.g., add SEC/EPA windows, semiconductor delays) based on pilot demand.
- Formalize budget for external liquidity seeding and compliance envelope.
- **Testing & Docs:** Venue routing load tests with maker bots; release liquidity program handbook, broker/API integration guides, and regulator reporting playbooks.

## Phased Delivery to Full Functionality

| Phase | Scope | Gating Criteria |
| --- | --- | --- |
| **Phase 0 – Foundations (Q1)** | Core matching, compliance router, audit/data spine. | Successful Rkyv snapshot replay, policy graph in production, Parquet exports validated. |
| **Phase 1 – Controlled Pilots (Q2)** | Oracle/dispute layer, liquidity API, first EQC-certified surfaces. | Eight surfaces approved, dispute ladder tested end-to-end, sqlx reports accepted by compliance. |
| **Phase 2 – Enterprise Terminals (Q3)** | CFO/CRO terminal, data terminals, FP&A integrations, RWA ties. | CRR dashboard live, language guidelines enforced, board narrative pack approved. |
| **Phase 3 – Venue Launch (Q3→Q4)** | Initial venue routing end-Q3, full production Q4 with makers, reporting automation, surveillance. | DCM/SEF connectivity certified, maker quote bands monitored, CAR/RPM telemetry operating. |
| **Phase 4 – Liquidity Scale (Q4+)** | MM capital program, broader contract catalog, broker/API distribution. | Two lighthouse pilots settled via venue, rebate program operational, additional surfaces cleared by EQC. |

After Phase 4 the platform meets the “full functionality” definition: enterprises hedge multiple surfaces daily, venue liquidity absorbs excess exposure, CFO metrics feed board reports, and regulators receive automated filings.

## Ongoing Threads

- **Security:** key rotation, hardware-backed secret management, continuous penetration tests.
- **Compliance:** MNPI audits, policy graph hot reloads, regulator relationship management.
- **Data:** expand Parquet + DuckDB schemas, add forecasting ensembles (EVT, Bayesian, probit, ensemble Brier checkers).

Use this roadmap to synchronize engineering sprints, compliance readiness reviews, and GTM launch sequences.
