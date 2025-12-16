# Contract Surfaces & Templates

EventIndex constrains every surface to economically justified contracts that map directly to enterprise exposures. Each surface can be deployed internally or routed to the venue once compliance approves.

## Surface Families

### Macro Print Deviance

| Example | Description | Hedging Use |
| --- | --- | --- |
| CPI YoY deviation > 0.2% vs. forecast | Interval ladder around CPI releases | Treasury hedges inflation surprises impacting pricing or wage models |
| Core PCE surprise bands | Binary edge (>|<) plus interval claims | Balance sheet shock protection |
| NFP print surprise | Buckets for ±X jobs vs. survey | Staffing, supply-chain, and revenue-planning guardrails |
| FOMC rate corridor | Corridor outcomes (unchanged, ±25 bps, ±50 bps) | Interest-rate sensitive balance sheets |

### Regulatory Outcome Windows

| Example | Description | Hedging Use |
| --- | --- | --- |
| FDA approval window for Drug X before 30 June | Yes/No plus interval timing nodes | Launch timing, revenue recognition |
| FAA disruption window | Downtime thresholds for specific airspace or route classes | Airline schedule and revenue protection |
| EPA ruling window | Compliance decision by deadline | CapEx and remediation budgeting |
| SEC rule effective-date window | Regulatory enforcement timing | Compliance staffing, tech upgrades |

### Infrastructure & Weather (Parametric)

| Example | Description | Hedging Use |
| --- | --- | --- |
| NOAA severe-event threshold | Hurricane/cyclone categories for specific basins | Logistics, insurance, and inventory planning |
| ISO energy outage hours | Cumulative outage hours by ISO region | Energy trading desks, manufacturing uptime |
| Port congestion duration | Days with throughput below KPI | Supply-chain reroute budgeting |
| Semiconductor facility delay window | Completion slippage buckets | CapEx forecasting |

## Contract Structure

- **Interval Claims Ladder:** Breaks a surface into contiguous intervals (e.g., CPI surprise 0–0.25%, 0.25–0.50%). Participants can hedge partial deviations.
- **Edge Strikes:** Outer bounds providing simple yes/no hedges when interval precision is unnecessary.
- **Deterministic Resolution:** Each contract references a Resolution Standard Document specifying primary sources, timestamps, and fallback logic.
- **Maker Hooks:** Lua/WASM scripts allow MMs to quote custom inventory/greeks while staying inside quote bands.

## Launch Sequencing

1. Select eight surfaces from the twelve canonical surfaces per quarterly roadmap.
2. For each surface, document: hedger intent, volume expectations, resolution sources, venue routing toggle.
3. Generate standardized templates (contract code, tick size, margin model, settlement calendar).
4. Sync with EQC and venue operations before activation.

## Hedging Examples

- **Pharma FDA Window:** CFO hedges revenue recognition for a Q3 launch. If approval slips to Q4, payout offsets budget variance (BVRD metric).
- **Airline FAA Disruption:** Operations hedges potential groundings; payout funds contingency schedules.
- **Energy ISO Outage:** Utility treasury hedges outage penalties; payout covers alternative procurement costs.
- **Semiconductor Facility Delay:** CapEx team hedges supplier delay risk; payout funds acceleration programs.

## Venue vs Internal Routing

- **Internal-Only Mode:** Orders match solely within the enterprise (useful for treasury accounting or intra-company risk transfer). Market engine still enforces compliance and audit.
- **Venue Listing Mode:** Contracts list on the venue, unlocking MM participation. The same contract template applies; only routing and limits change. Enterprises choose this when exposure exceeds internal appetite.

## Documentation Artifacts

- Contract Spec Sheet (JSON/YAML) used by the orchestrator.
- EQC approval memo with MNPI assessment.
- Maker onboarding packet (quote bands, inventory bounds, settlement calendar).
- Resolution attestation log template.
