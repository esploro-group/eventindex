# Resolution Standards

## Overview

Resolution standards define how event outcomes are determined, verified, and finalized on the EventIndex platform. This document describes the three-tier dispute ladder (T+0, T+X, T+∞), data source requirements, and the complete resolution lifecycle.

## The Three-Tier Dispute Ladder

The EventIndex resolution system follows a three-tier escalation model:

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                              RESOLUTION TIMELINE                             │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                              │
│  Event     T+0              T+X               T+∞                           │
│  Occurs   Automated        Panel            Arbitrator                      │
│    │       │                │                  │                            │
│    ▼       ▼                ▼                  ▼                            │
│  ──●───────●────────────────●──────────────────●────────────────────────▶   │
│           24h              48h               7 days                          │
│        window            window              final                          │
│                                                                              │
└─────────────────────────────────────────────────────────────────────────────┘
```

### Tier 1: Automated Resolution (T+0)

**Purpose**: Instant resolution via oracle feed aggregation

**Process**:
1. Oracle feeds submit data from authoritative sources
2. Aggregator combines feeds using configured method
3. Resolution result is cryptographically signed
4. 24-hour dispute window opens

**Aggregation Methods**:
| Method | Use Case | Description |
|--------|----------|-------------|
| `MajorityVote` | Binary outcomes | >50% of sources agree |
| `SuperMajority` | High-confidence binary | >66% of sources agree |
| `Unanimous` | Critical decisions | All sources must agree |
| `WeightedAverage` | Numeric outcomes | Reliability-weighted mean |
| `Median` | Numeric with outliers | Middle value of all sources |
| `FirstPartyOverride` | Authoritative source | Single trusted source overrides all |

**Configuration**:
```rust
AggregatorConfig {
    min_sources: 2,           // Minimum feeds required
    min_confidence: 0.7,      // Minimum consensus confidence
    first_party_override: true, // Allow first-party source to override
}
```

### Tier 2: Panel Resolution (T+X)

**Purpose**: Human expert review of disputed outcomes

**Trigger**: Dispute filed within T+0 window

**Process**:
1. Dispute filed with stated reason
2. Panel of domain experts convened
3. Evidence submitted and reviewed
4. Panel votes on resolution
5. 48-hour dispute window opens

**Panel Requirements**:
- Minimum 3 members, maximum 7
- 60% quorum threshold
- Simple majority (>50%) required
- Domain expertise matching surface category

**Voting**:
```rust
PanelVotes {
    votes_for: 4,
    votes_against: 1,
    abstentions: 0,
    panel_size: 5,
    quorum_threshold: 0.6,
}
```

### Tier 3: Arbitrator Resolution (T+∞)

**Purpose**: Final, binding decision on contested outcomes

**Trigger**: Dispute filed within T+X window

**Process**:
1. Escalation request submitted
2. Single arbitrator assigned
3. Full evidence review
4. Binding decision issued
5. No further dispute possible

**Arbitrator Qualifications**:
- Legal background with contract interpretation experience
- Domain expertise in relevant field
- No conflicts of interest with parties

## Resolution Result Structure

Each resolution is cryptographically signed:

```rust
ResolutionResult {
    value: serde_json::json!(true),  // The resolved value
    resolver_id: "system:oracle",    // Who resolved it
    resolved_at: DateTime<Utc>,      // Timestamp
    signature: Vec<u8>,              // Ed25519 signature
    signer_key: Vec<u8>,             // Public key
    reasoning: Option<String>,        // Explanation
    confidence: 0.85,                 // Confidence score
    contributing_feeds: vec![...],    // Source feeds
}
```

### Signature Verification

All resolutions can be independently verified:

```rust
let is_valid = resolution.verify()?;  // Returns true if signature valid
```

## Data Source Requirements

### Source Types

| Type | Description | Reliability Range |
|------|-------------|-------------------|
| `GovernmentAPI` | Official government data feeds | 90-100 |
| `NewsWire` | Major news wire services | 80-95 |
| `DataVendor` | Commercial data providers | 75-90 |
| `OfficialWebsite` | Organization official sites | 70-85 |
| `Oracle` | Third-party oracle networks | 60-80 |
| `Manual` | Human data entry | 50-70 |

### Source Configuration

```rust
DataSource {
    source_id: "FDA-OFFICIAL",
    source_type: DataSourceType::GovernmentAPI,
    endpoint: Some("https://www.fda.gov/api/v1/approvals"),
    reliability_score: 100,  // 0-100 scale
    is_primary: true,
}
```

### Feed Source Mapping

Oracle feeds use these source types:

```rust
FeedSource::GovAPI {
    endpoint: "https://api.census.gov/data",
    agency: "Census Bureau",
}

FeedSource::Newswire {
    provider: "Reuters",
    article_id: Some("article-12345"),
    url: None,
}

FeedSource::FirstParty {
    adjudicator_id: "EI-ADJ-001",
    adjudicator_name: "EventIndex Adjudicator",
}
```

## Resolution Timing

### Standard Windows

```rust
ResolutionTiming {
    expected_resolution_hours: 1,   // Normal resolution time
    max_wait_hours: 24,             // Before escalation
    grace_period_hours: 2,          // For data availability
}

DisputeWindows {
    automated_hours: 24,    // T+0 dispute window
    panel_hours: 48,        // T+X dispute window
    arbitrator_final: true, // T+∞ is always final
}
```

### Timeline Example: FDA Approval

```
Day 0  09:00 - FDA announces approval
Day 0  09:05 - Oracle feeds detect announcement
Day 0  09:06 - Automated resolution (T+0) published
Day 0  09:06 - 24h dispute window opens
Day 1  09:06 - Dispute window expires
Day 1  09:06 - Resolution finalized (if no dispute)

-- If disputed --
Day 0  15:00 - Hedger files dispute
Day 0  15:00 - Panel review begins
Day 2  10:00 - Panel issues resolution
Day 2  10:00 - 48h dispute window opens
Day 4  10:00 - Window expires, resolution final

-- If escalated --
Day 3  08:00 - Party escalates to arbitrator
Day 10 12:00 - Arbitrator issues final decision
Day 10 12:00 - Resolution is immediately final
```

## Edge Case Handling

### Pre-Defined Edge Cases

Each surface must define handling for predictable edge cases:

```rust
EdgeCaseRule {
    scenario: "FDA issues Complete Response Letter (CRL)",
    handling: "Resolve as NOT_APPROVED",
    precedent: Some("FDA-APPROVAL-ABC-2023"),
}

EdgeCaseRule {
    scenario: "FDA requests additional data (RTF)",
    handling: "Surface remains open until final decision",
    precedent: None,
}

EdgeCaseRule {
    scenario: "Event postponed beyond contract expiry",
    handling: "Resolve as NULL, refund all positions",
    precedent: None,
}
```

### Force Majeure

Events beyond anyone's control are handled as follows:

1. **Event Cancellation**: Resolve as NULL, refund positions
2. **Data Source Failure**: Use backup sources, extend grace period
3. **Ambiguous Outcome**: Escalate directly to arbitrator
4. **Regulatory Intervention**: Suspend trading, await guidance

## Dispute Process States

```
┌─────────┐    ┌──────────┐    ┌──────────┐    ┌───────────┐    ┌───────────┐
│ Pending │───▶│ Resolved │───▶│ Disputed │───▶│ Escalated │───▶│ Finalized │
└─────────┘    └──────────┘    └──────────┘    └───────────┘    └───────────┘
                    │                │                               ▲
                    │                ▼                               │
                    │          ┌───────────┐                        │
                    │          │ Withdrawn │                        │
                    │          └───────────┘                        │
                    │                                                │
                    └───────────────────────────────────────────────┘
                              (window expires)
```

| Status | Description |
|--------|-------------|
| `Pending` | Awaiting initial resolution |
| `Resolved` | Resolution published, window open |
| `Disputed` | Dispute filed, under review |
| `Escalated` | Moved to next tier |
| `Finalized` | Final, no further changes |
| `Withdrawn` | Dispute withdrawn by filer |
| `Expired` | Window expired without dispute |

## API Reference

### Submit Automated Resolution

```rust
let aggregation = aggregator.aggregate(&surface_id);
if aggregation.has_consensus {
    dispute_process.submit_automated_resolution(&aggregation, &signer)?;
}
```

### File Dispute

```rust
dispute_process.file_dispute(
    "hedger-123",
    "Resolution does not match official FDA announcement"
)?;
```

### Submit Panel Resolution

```rust
let votes = PanelVotes::new(5, 0.6);
// ... collect votes ...

dispute_process.submit_panel_resolution(
    serde_json::json!(true),
    "panel-weather-experts",
    &signer,
    "Panel reviewed all evidence and confirmed approval".to_string(),
    &votes,
)?;
```

### Submit Arbitrator Resolution

```rust
dispute_process.submit_arbitrator_resolution(
    serde_json::json!(18),  // Final value
    "arbitrator-001",
    &signer,
    "After reviewing port logs and shipping data, 18 days is correct".to_string(),
)?;
```

### Check Window Expiry

```rust
if dispute_process.check_expiry() {
    // Resolution is now finalized
    let final_value = dispute_process.final_resolution();
}
```

### Get Final Resolution

```rust
if let Some(resolution) = dispute_process.final_resolution() {
    println!("Final value: {}", resolution.value);
    println!("Resolved by: {}", resolution.resolver_id);
    assert!(resolution.verify()?, "Signature should be valid");
}
```

## Audit Trail Events

Every action generates an audit event:

| Event | Description |
|-------|-------------|
| `ResolutionSubmitted` | Initial T+0 resolution |
| `DisputeWindowOpened` | Window starts |
| `DisputeFiled` | Party contests resolution |
| `EvidenceSubmitted` | Supporting documents added |
| `PanelReviewStarted` | T+X stage begins |
| `PanelVoteCast` | Panel member votes |
| `PanelResolved` | T+X resolution issued |
| `EscalatedToArbitrator` | T+∞ stage begins |
| `ArbitratorAssigned` | Arbitrator accepted case |
| `ArbitratorResolved` | Final decision issued |
| `Finalized` | Resolution is binding |
| `Withdrawn` | Dispute withdrawn |
| `WindowExpired` | Time limit passed |

## Best Practices

### For Surface Designers

1. **Define All Edge Cases**: Anticipate unusual outcomes and document handling
2. **Choose Appropriate Aggregation**: Match method to data type and reliability
3. **Set Realistic Windows**: Balance finality speed with dispute opportunity
4. **Identify Primary Sources**: Clearly define authoritative data sources

### For Disputants

1. **Act Within Windows**: Disputes must be filed before expiry
2. **Provide Evidence**: Document why the resolution is incorrect
3. **Consider Costs**: Escalation may involve fees and delays
4. **Understand Finality**: Arbitrator decisions cannot be appealed

### For Panel Members

1. **Review All Evidence**: Consider all submitted documentation
2. **Apply Stated Criteria**: Use the pre-defined resolution mechanism
3. **Document Reasoning**: Explain the basis for votes
4. **Disclose Conflicts**: Recuse if any conflict of interest exists

## Resolution-risk findings

Before approving a surface proposal, reviewers can run `eqc::assess_resolution_risk(&proposal)` (or `assess_resolution_risk_with_config` to customize `min_primary_reliability`, default `80`). The returned `ResolutionRiskReport` assigns an overall level (`High` if any finding is `High`, `Medium` if no finding is `High` and at least one is `Medium`, otherwise `Low`).

| Code | Severity | Meaning |
|------|----------|---------|
| `NO_PRIMARY_SOURCE` | `High` | No `DataSource` is marked `is_primary`. |
| `MULTIPLE_PRIMARY_SOURCES` | `Medium` | More than one `DataSource` is marked `is_primary`. |
| `SINGLE_SOURCE` | `Medium` | Only one `DataSource` is configured (no backup). |
| `MANUAL_ONLY` | `High` | `ResolutionMechanism::Manual` with no non-manual `DataSource`. |
| `NO_ENDPOINT` | `Medium` | A non-manual `DataSource` has no `endpoint` (or a blank one). |
| `LOW_RELIABILITY` | `Medium` | A primary `DataSource` has `reliability_score` below the configured floor. |
| `NO_EXPECTED_RESOLUTION` | `High` | `expected_resolution` is `None`. |
| `EVENT_VS_CONFIRMATION` | `High` | A `DateBased` contract or binary `"by <date>"` contract omits `cutoff_basis` (`EventOccurrence` vs `PublicationTime`). |
