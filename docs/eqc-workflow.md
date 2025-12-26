# Event Qualification Committee (EQC) Workflow

## Overview

The Event Qualification Committee (EQC) is the governance body responsible for evaluating, approving, and managing event surfaces on the EventIndex platform. This document describes the complete workflow from surface proposal submission through activation and lifecycle management.

## Key Concepts

### Surface
A tradeable event contract representing a real-world outcome (e.g., FDA drug approval, Federal Reserve rate decision, hurricane intensity).

### Surface Categories
| Category | Description | MNPI Required |
|----------|-------------|---------------|
| `Regulatory` | Regulatory approval/decision events | Yes |
| `Macro` | Macroeconomic data releases | No |
| `Infrastructure` | Infrastructure and supply chain events | No |
| `Commodity` | Commodity-related events | No |
| `Corporate` | Corporate events | Yes |
| `Technology` | Technology/product events | No |

### Event Types
- **Binary**: Yes/No outcome (e.g., FDA approval granted)
- **Scalar**: Numeric value within range (e.g., unemployment rate 3.5-5.0%)
- **DateBased**: When an event occurs (e.g., product launch date)
- **Categorical**: One of several outcomes (e.g., election winner)

## Committee Structure

### Roles
- **Chair**: Leads committee meetings, initiates evaluations, breaks tie votes
- **ViceChair**: Acts as Chair when unavailable
- **Member**: Voting member with domain expertise
- **Observer**: Non-voting participant

### Configuration
```rust
EQCCommittee {
    quorum_pct: 60.0,           // 60% of members must participate
    approval_threshold_pct: 66.7, // 2/3 majority required
    review_period_days: 14,      // Maximum days for review
}
```

## Proposal Lifecycle

```
┌─────────────┐     ┌─────────────┐     ┌─────────────┐
│  Submitted  │────▶│ UnderReview │────▶│  Screened   │
└─────────────┘     └─────────────┘     └─────────────┘
                           │                    │
                           ▼                    ▼
                    ┌─────────────┐     ┌─────────────┐
                    │  Rejected   │◀────│InEvaluation │
                    └─────────────┘     └─────────────┘
                           ▲                    │
                           │                    ▼
                    ┌─────────────┐     ┌─────────────┐
                    │ Withdrawn   │     │ PendingVote │
                    └─────────────┘     └─────────────┘
                                               │
                    ┌──────────────────────────┼──────────────────────────┐
                    │                          │                          │
                    ▼                          ▼                          ▼
             ┌─────────────┐           ┌─────────────┐           ┌─────────────┐
             │  Rejected   │           │  Approved   │           │  Revision   │
             └─────────────┘           └─────────────┘           │  Required   │
                                              │                  └─────────────┘
                                              ▼
                                       ┌─────────────┐
                                       │   Active    │
                                       └─────────────┘
                                              │
                            ┌─────────────────┼─────────────────┐
                            ▼                                   ▼
                     ┌─────────────┐                     ┌─────────────┐
                     │  Suspended  │                     │  Delisted   │
                     └─────────────┘                     └─────────────┘
                            │
                            ▼
                     ┌─────────────┐
                     │  Delisted   │
                     └─────────────┘
```

## Evaluation Stages

Each proposal progresses through the following sequential stages:

### 1. Initial Screening
- **Purpose**: Verify proposal completeness and basic eligibility
- **Checks**:
  - All required fields populated
  - Valid surface category
  - Data sources specified
  - Hedging intent documented
- **Outcome**: Pass, Fail, or Request Revision

### 2. Legal Review
- **Purpose**: Assess regulatory compliance and legal risks
- **Checks**:
  - Not a prohibited instrument
  - No securities law concerns
  - CFTC compliance for event contracts
  - MNPI attestation (if required by category)
- **Outcome**: Pass, Fail, or Conditional Pass with requirements

### 3. Risk Assessment
- **Purpose**: Evaluate manipulation and market integrity risks
- **Checks**:
  - Manipulation risk analysis
  - Market impact assessment
  - Position limit appropriateness
  - Liquidity concerns
- **Outcome**: Pass, Fail, or Conditional Pass with mitigations

### 4. Data Source Validation
- **Purpose**: Verify resolution data reliability
- **Checks**:
  - Primary source reliability (0-100 score)
  - Backup sources available
  - Data feed accessibility
  - Historical accuracy
- **Outcome**: Pass or Fail

### 5. Resolution Review
- **Purpose**: Establish clear resolution mechanisms
- **Checks**:
  - Unambiguous resolution criteria
  - Edge case handling defined
  - Timing requirements clear
  - Dispute procedures documented
- **Outcome**: Pass, Fail, or Conditional Pass

### 6. Committee Discussion
- **Purpose**: Full committee deliberation
- **Activities**:
  - Present evaluation findings
  - Address concerns
  - Discuss modifications
  - Prepare for vote
- **Outcome**: Proceed to vote or defer

### 7. Final Vote
- **Purpose**: Committee decision on approval
- **Requirements**:
  - Quorum met (default 60%)
  - Approval threshold (default 66.7%)
- **Outcome**: Approved or Rejected

## Voting Process

### Vote Options
| Decision | Description |
|----------|-------------|
| `Approve` | Unconditional approval |
| `ConditionalApprove` | Approve with specific conditions |
| `Reject` | Do not approve |
| `Abstain` | No vote cast |

### Quorum Calculation
```
quorum_count = ceil(total_members * quorum_pct / 100)
```

### Approval Calculation
```
approval_required = ceil(votes_cast * approval_threshold_pct / 100)
approved = (approve + conditional_approve) >= approval_required
```

### Example
With 5 members, 60% quorum, 66.7% approval threshold:
- Quorum requires: ceil(5 * 0.60) = 3 members
- If 4 vote: ceil(4 * 0.667) = 3 approvals needed

## Surface Activation

After approval, a surface must have its resolution standard set before activation:

```rust
// Set resolution standard
process.set_resolution_standard(ResolutionStandard {
    surface_id: "FDA-APPROVAL-XYZ-2025",
    primary_source: DataSource { /* ... */ },
    backup_sources: vec![/* ... */],
    timing: ResolutionTiming {
        expected_resolution_hours: 1,
        max_wait_hours: 24,
        grace_period_hours: 2,
    },
    dispute_window: DisputeWindowConfig {
        initial_dispute_hours: 24,
        panel_review_hours: 48,
        arbitrator_hours: 168,
    },
    edge_cases: vec![/* ... */],
})?;

// Activate for trading
process.activate_surface("ADMIN")?;
```

## Lifecycle Management

### Suspension
Active surfaces may be suspended for:
- Investigation of potential manipulation
- Data source unavailability
- Force majeure events
- Regulatory inquiry

```rust
process.suspend_surface("ADMIN", "Investigation pending")?;
```

### Delisting
Surfaces may be permanently delisted for:
- Proven manipulation
- Underlying event cancelled
- Resolution impossibility
- Regulatory prohibition

```rust
process.delist_surface("ADMIN", "Event cancelled")?;
```

## Audit Trail

Every action in the EQC process generates an audit event:

| Event Type | Description |
|------------|-------------|
| `ProposalSubmitted` | Initial submission |
| `StatusChanged` | Status transition |
| `StageStarted` | Evaluation stage began |
| `StageCompleted` | Evaluation stage finished |
| `VoteCast` | Committee member voted |
| `CommentAdded` | Discussion comment |
| `DocumentUploaded` | Supporting document added |
| `RevisionRequested` | Changes requested |
| `SurfaceActivated` | Surface opened for trading |
| `SurfaceSuspended` | Trading halted |
| `SurfaceDelisted` | Surface permanently removed |

## API Reference

### Submit Proposal
```rust
let process = eqc_module.submit_proposal(proposal)?;
```

### Start Evaluation
```rust
process.start_evaluation("CHAIR-ID")?;
```

### Complete Stage
```rust
process.complete_stage(
    EvaluationStageType::InitialScreening,
    StageOutcome::Passed,
    vec!["All documents verified".to_string()],
    "REVIEWER-ID",
)?;
```

### Cast Vote
```rust
process.cast_vote(CommitteeVote {
    member_id: "MEMBER-ID".to_string(),
    vote: VoteDecision::Approve,
    rationale: Some("Well-structured proposal".to_string()),
    conditions: vec![],
    voted_at: Utc::now(),
})?;
```

### Query Surfaces
```rust
// All active surfaces
let surfaces = eqc_module.get_active_surfaces()?;

// By category
let regulatory = eqc_module.get_surfaces_by_category(SurfaceCategory::Regulatory)?;

// Check if approved
let is_approved = eqc_module.is_surface_approved("SURFACE-ID")?;
```

## Best Practices

1. **Clear Hedging Intent**: Document specific business risks being hedged
2. **Reliable Data Sources**: Use government APIs or verified data vendors as primary sources
3. **Edge Case Documentation**: Pre-define handling for postponements, cancellations, and ambiguous outcomes
4. **Appropriate Position Limits**: Scale limits to market liquidity and manipulation risk
5. **Complete MNPI Attestation**: For Regulatory and Corporate categories, ensure proper attestation
