use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Unique identifier for a surface
pub type SurfaceId = String;

/// Unique identifier for a hedger
pub type HedgerId = String;

/// Unique identifier for a committee member
pub type MemberId = String;

/// Unique identifier for a proposal
pub type ProposalId = String;

/// Surface definition describing the event contract
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceDefinition {
    /// Unique surface identifier
    pub surface_id: SurfaceId,
    /// Human-readable name
    pub name: String,
    /// Detailed description
    pub description: String,
    /// Surface category
    pub category: SurfaceCategory,
    /// Underlying event type
    pub event_type: EventType,
    /// Resolution mechanism
    pub resolution_mechanism: ResolutionMechanism,
    /// Interval structure (e.g., 0-25, 25-50, etc.)
    pub intervals: Vec<IntervalDefinition>,
    /// Edge strikes if applicable
    pub edge_strikes: Vec<EdgeStrikeDefinition>,
    /// Expected resolution date/time
    pub expected_resolution: Option<DateTime<Utc>>,
    /// Contract specifications
    pub contract_specs: ContractSpecifications,
}

/// Surface category for regulatory classification
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SurfaceCategory {
    /// Regulatory approval/decision events
    Regulatory,
    /// Macroeconomic data releases
    Macro,
    /// Infrastructure and supply chain events
    Infrastructure,
    /// Commodity-related events
    Commodity,
    /// Corporate events
    Corporate,
    /// Technology/product events
    Technology,
}

impl SurfaceCategory {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Regulatory => "REGULATORY",
            Self::Macro => "MACRO",
            Self::Infrastructure => "INFRASTRUCTURE",
            Self::Commodity => "COMMODITY",
            Self::Corporate => "CORPORATE",
            Self::Technology => "TECHNOLOGY",
        }
    }

    pub fn requires_mnpi_attestation(&self) -> bool {
        matches!(self, Self::Regulatory | Self::Corporate)
    }
}

/// Event type classification
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EventType {
    /// Binary outcome (yes/no)
    Binary { description: String },
    /// Scalar outcome within a range
    Scalar { min: f64, max: f64, unit: String },
    /// Date-based outcome
    DateBased {
        earliest: DateTime<Utc>,
        latest: DateTime<Utc>,
    },
    /// Categorical outcome
    Categorical { options: Vec<String> },
}

/// Resolution mechanism for the surface
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ResolutionMechanism {
    /// Government/regulatory announcement
    OfficialAnnouncement {
        source: String,
        expected_format: String,
    },
    /// Data feed from provider
    DataFeed { provider: String, feed_id: String },
    /// Third-party oracle
    Oracle { oracle_id: String },
    /// Manual adjudication
    Manual { adjudicator: String },
    /// Multiple source consensus
    MultiSource {
        sources: Vec<String>,
        consensus_threshold: f64,
    },
}

/// Interval definition for ladder contracts
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntervalDefinition {
    pub lower_bound: f64,
    pub upper_bound: f64,
    pub label: Option<String>,
}

/// Edge strike definition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EdgeStrikeDefinition {
    pub strike_value: String,
    pub description: String,
    pub payout_condition: String,
}

/// Contract specifications
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractSpecifications {
    /// Tick size for pricing
    pub tick_size: f64,
    /// Minimum order size
    pub min_order_size: u64,
    /// Maximum order size
    pub max_order_size: u64,
    /// Position limits per hedger
    pub position_limit: u64,
    /// Daily volume limit
    pub daily_volume_limit: Option<u64>,
    /// Trading hours (if restricted)
    pub trading_hours: Option<TradingHours>,
}

impl Default for ContractSpecifications {
    fn default() -> Self {
        Self {
            tick_size: 0.01,
            min_order_size: 1,
            max_order_size: 10_000,
            position_limit: 100_000,
            daily_volume_limit: None,
            trading_hours: None,
        }
    }
}

/// Trading hours specification
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradingHours {
    pub start_utc: String,         // "09:00"
    pub end_utc: String,           // "17:00"
    pub trading_days: Vec<String>, // ["Mon", "Tue", "Wed", "Thu", "Fri"]
}

/// Data source for resolution
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataSource {
    /// Source identifier
    pub source_id: String,
    /// Source type
    pub source_type: DataSourceType,
    /// URL or endpoint
    pub endpoint: Option<String>,
    /// Reliability score (0-100)
    pub reliability_score: u8,
    /// Primary or backup
    pub is_primary: bool,
}

/// Data source types
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DataSourceType {
    GovernmentAPI,
    NewsWire,
    DataVendor,
    OfficialWebsite,
    Oracle,
    Manual,
}

/// Surface proposal submitted for EQC review
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceProposal {
    /// Unique proposal ID
    pub proposal_id: ProposalId,
    /// Who submitted the proposal
    pub proposed_by: HedgerId,
    /// The surface being proposed
    pub surface_definition: SurfaceDefinition,
    /// Hedging intent justification
    pub hedging_intent: String,
    /// Manipulation risk assessment
    pub manipulation_risk_assessment: String,
    /// Data sources for resolution
    pub data_sources: Vec<DataSource>,
    /// Supporting documentation links
    pub documentation: Vec<String>,
    /// Submission timestamp
    pub submitted_at: DateTime<Utc>,
    /// Current status
    pub status: ProposalStatus,
}

impl SurfaceProposal {
    pub fn new(
        proposed_by: &str,
        surface_definition: SurfaceDefinition,
        hedging_intent: String,
        manipulation_risk_assessment: String,
        data_sources: Vec<DataSource>,
    ) -> Self {
        Self {
            proposal_id: Uuid::new_v4().to_string(),
            proposed_by: proposed_by.to_string(),
            surface_definition,
            hedging_intent,
            manipulation_risk_assessment,
            data_sources,
            documentation: Vec::new(),
            submitted_at: Utc::now(),
            status: ProposalStatus::Submitted,
        }
    }

    pub fn with_documentation(mut self, docs: Vec<String>) -> Self {
        self.documentation = docs;
        self
    }
}

/// Proposal status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProposalStatus {
    /// Initial submission
    Submitted,
    /// Under initial review
    UnderReview,
    /// Passed initial screening
    Screened,
    /// In committee evaluation
    InEvaluation,
    /// Awaiting vote
    PendingVote,
    /// Approved by committee
    Approved,
    /// Rejected by committee
    Rejected,
    /// Requires revisions
    RevisionRequired,
    /// Withdrawn by proposer
    Withdrawn,
    /// Active and trading
    Active,
    /// Suspended
    Suspended,
    /// Delisted
    Delisted,
}

impl ProposalStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Submitted => "SUBMITTED",
            Self::UnderReview => "UNDER_REVIEW",
            Self::Screened => "SCREENED",
            Self::InEvaluation => "IN_EVALUATION",
            Self::PendingVote => "PENDING_VOTE",
            Self::Approved => "APPROVED",
            Self::Rejected => "REJECTED",
            Self::RevisionRequired => "REVISION_REQUIRED",
            Self::Withdrawn => "WITHDRAWN",
            Self::Active => "ACTIVE",
            Self::Suspended => "SUSPENDED",
            Self::Delisted => "DELISTED",
        }
    }

    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::Approved | Self::Rejected | Self::Withdrawn | Self::Delisted
        )
    }

    pub fn can_trade(&self) -> bool {
        matches!(self, Self::Active)
    }
}

/// EQC Committee definition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EQCCommittee {
    /// Committee ID
    pub committee_id: String,
    /// Committee members
    pub members: Vec<CommitteeMember>,
    /// Quorum requirement (percentage)
    pub quorum_pct: f64,
    /// Approval threshold (percentage of votes)
    pub approval_threshold_pct: f64,
    /// Maximum days for review
    pub review_period_days: u32,
}

impl Default for EQCCommittee {
    fn default() -> Self {
        Self {
            committee_id: "EQC-DEFAULT".to_string(),
            members: Vec::new(),
            quorum_pct: 60.0,
            approval_threshold_pct: 66.7, // 2/3 majority
            review_period_days: 14,
        }
    }
}

impl EQCCommittee {
    pub fn quorum_count(&self) -> usize {
        ((self.members.len() as f64) * (self.quorum_pct / 100.0)).ceil() as usize
    }

    pub fn approval_count(&self, votes_cast: usize) -> usize {
        ((votes_cast as f64) * (self.approval_threshold_pct / 100.0)).ceil() as usize
    }
}

/// Committee member
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitteeMember {
    pub member_id: MemberId,
    pub name: String,
    pub role: CommitteeRole,
    pub expertise: Vec<SurfaceCategory>,
    pub active: bool,
}

/// Committee member roles
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommitteeRole {
    Chair,
    ViceChair,
    Member,
    Observer,
}

/// Evaluation stage in the EQC process
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvaluationStage {
    pub stage_type: EvaluationStageType,
    pub started_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub outcome: Option<StageOutcome>,
    pub notes: Vec<String>,
    pub reviewer: Option<MemberId>,
}

/// Types of evaluation stages
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EvaluationStageType {
    /// Initial completeness check
    InitialScreening,
    /// Legal/regulatory review
    LegalReview,
    /// Manipulation risk assessment
    RiskAssessment,
    /// Data source validation
    DataSourceValidation,
    /// Resolution mechanism review
    ResolutionReview,
    /// Committee discussion
    CommitteeDiscussion,
    /// Final vote
    FinalVote,
}

impl EvaluationStageType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::InitialScreening => "INITIAL_SCREENING",
            Self::LegalReview => "LEGAL_REVIEW",
            Self::RiskAssessment => "RISK_ASSESSMENT",
            Self::DataSourceValidation => "DATA_SOURCE_VALIDATION",
            Self::ResolutionReview => "RESOLUTION_REVIEW",
            Self::CommitteeDiscussion => "COMMITTEE_DISCUSSION",
            Self::FinalVote => "FINAL_VOTE",
        }
    }

    pub fn next_stage(&self) -> Option<Self> {
        match self {
            Self::InitialScreening => Some(Self::LegalReview),
            Self::LegalReview => Some(Self::RiskAssessment),
            Self::RiskAssessment => Some(Self::DataSourceValidation),
            Self::DataSourceValidation => Some(Self::ResolutionReview),
            Self::ResolutionReview => Some(Self::CommitteeDiscussion),
            Self::CommitteeDiscussion => Some(Self::FinalVote),
            Self::FinalVote => None,
        }
    }
}

/// Outcome of an evaluation stage
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StageOutcome {
    Passed,
    Failed,
    ConditionalPass,
    Deferred,
}

/// Committee vote on a proposal
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitteeVote {
    pub member_id: MemberId,
    pub vote: VoteDecision,
    pub rationale: Option<String>,
    pub conditions: Vec<String>,
    pub voted_at: DateTime<Utc>,
}

/// Vote decision
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VoteDecision {
    Approve,
    Reject,
    Abstain,
    ConditionalApprove,
}

/// Resolution standard for a surface
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolutionStandard {
    /// Surface this standard applies to
    pub surface_id: SurfaceId,
    /// Primary data source
    pub primary_source: DataSource,
    /// Backup data sources
    pub backup_sources: Vec<DataSource>,
    /// Resolution timing requirements
    pub timing: ResolutionTiming,
    /// Dispute window configuration
    pub dispute_window: DisputeWindowConfig,
    /// Edge cases and their handling
    pub edge_cases: Vec<EdgeCaseRule>,
}

/// Resolution timing requirements
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolutionTiming {
    /// Expected resolution time after event
    pub expected_resolution_hours: u32,
    /// Maximum wait time before escalation
    pub max_wait_hours: u32,
    /// Grace period for data availability
    pub grace_period_hours: u32,
}

impl Default for ResolutionTiming {
    fn default() -> Self {
        Self {
            expected_resolution_hours: 24,
            max_wait_hours: 72,
            grace_period_hours: 4,
        }
    }
}

/// Dispute window configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisputeWindowConfig {
    /// Hours to file initial dispute
    pub initial_dispute_hours: u32,
    /// Hours for panel review
    pub panel_review_hours: u32,
    /// Hours for arbitrator escalation
    pub arbitrator_hours: u32,
}

impl Default for DisputeWindowConfig {
    fn default() -> Self {
        Self {
            initial_dispute_hours: 24,
            panel_review_hours: 48,
            arbitrator_hours: 168, // 7 days
        }
    }
}

/// Edge case handling rule
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EdgeCaseRule {
    pub scenario: String,
    pub handling: String,
    pub precedent: Option<String>,
}

/// EQC event for audit trail
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EQCEvent {
    pub event_id: String,
    pub proposal_id: ProposalId,
    pub event_type: EQCEventType,
    pub actor: String,
    pub details: serde_json::Value,
    pub timestamp: DateTime<Utc>,
}

/// Types of EQC events
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EQCEventType {
    ProposalSubmitted,
    StatusChanged {
        from: ProposalStatus,
        to: ProposalStatus,
    },
    StageStarted {
        stage: EvaluationStageType,
    },
    StageCompleted {
        stage: EvaluationStageType,
        outcome: StageOutcome,
    },
    VoteCast {
        decision: VoteDecision,
    },
    CommentAdded,
    DocumentUploaded,
    RevisionRequested,
    SurfaceActivated,
    SurfaceSuspended,
    SurfaceDelisted,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_surface_category() {
        assert_eq!(SurfaceCategory::Regulatory.as_str(), "REGULATORY");
        assert!(SurfaceCategory::Regulatory.requires_mnpi_attestation());
        assert!(!SurfaceCategory::Macro.requires_mnpi_attestation());
    }

    #[test]
    fn test_proposal_status() {
        assert!(!ProposalStatus::Submitted.is_terminal());
        assert!(ProposalStatus::Approved.is_terminal());
        assert!(!ProposalStatus::Approved.can_trade());
        assert!(ProposalStatus::Active.can_trade());
    }

    #[test]
    fn test_committee_quorum() {
        let committee = EQCCommittee {
            committee_id: "TEST".to_string(),
            members: vec![
                CommitteeMember {
                    member_id: "M1".to_string(),
                    name: "Member 1".to_string(),
                    role: CommitteeRole::Chair,
                    expertise: vec![SurfaceCategory::Regulatory],
                    active: true,
                },
                CommitteeMember {
                    member_id: "M2".to_string(),
                    name: "Member 2".to_string(),
                    role: CommitteeRole::Member,
                    expertise: vec![SurfaceCategory::Macro],
                    active: true,
                },
                CommitteeMember {
                    member_id: "M3".to_string(),
                    name: "Member 3".to_string(),
                    role: CommitteeRole::Member,
                    expertise: vec![SurfaceCategory::Infrastructure],
                    active: true,
                },
            ],
            quorum_pct: 60.0,
            approval_threshold_pct: 66.7,
            review_period_days: 14,
        };

        assert_eq!(committee.quorum_count(), 2); // 60% of 3 = 1.8, ceil = 2
        assert_eq!(committee.approval_count(3), 3); // 66.7% of 3 = 2.0, ceil = 3
    }

    #[test]
    fn test_evaluation_stage_progression() {
        assert_eq!(
            EvaluationStageType::InitialScreening.next_stage(),
            Some(EvaluationStageType::LegalReview)
        );
        assert_eq!(EvaluationStageType::FinalVote.next_stage(), None);
    }

    #[test]
    fn test_surface_proposal_creation() {
        let surface_def = SurfaceDefinition {
            surface_id: "FDA-APPROVAL-2025".to_string(),
            name: "FDA Drug Approval - XYZ Pharma".to_string(),
            description: "Binary outcome on FDA approval decision".to_string(),
            category: SurfaceCategory::Regulatory,
            event_type: EventType::Binary {
                description: "Approved or Not Approved".to_string(),
            },
            resolution_mechanism: ResolutionMechanism::OfficialAnnouncement {
                source: "FDA.gov".to_string(),
                expected_format: "Press Release".to_string(),
            },
            intervals: vec![],
            edge_strikes: vec![
                EdgeStrikeDefinition {
                    strike_value: "APPROVED".to_string(),
                    description: "FDA grants approval".to_string(),
                    payout_condition: "Official FDA approval announcement".to_string(),
                },
                EdgeStrikeDefinition {
                    strike_value: "NOT_APPROVED".to_string(),
                    description: "FDA rejects or delays".to_string(),
                    payout_condition: "Complete response letter or rejection".to_string(),
                },
            ],
            expected_resolution: None,
            contract_specs: ContractSpecifications::default(),
        };

        let proposal = SurfaceProposal::new(
            "HEDGER-PHARMA-001",
            surface_def,
            "Hedge pipeline revenue risk from approval uncertainty".to_string(),
            "Low manipulation risk - FDA decisions are binary and public".to_string(),
            vec![DataSource {
                source_id: "FDA-OFFICIAL".to_string(),
                source_type: DataSourceType::GovernmentAPI,
                endpoint: Some("https://www.fda.gov/drugs".to_string()),
                reliability_score: 100,
                is_primary: true,
            }],
        );

        assert_eq!(proposal.proposed_by, "HEDGER-PHARMA-001");
        assert_eq!(proposal.status, ProposalStatus::Submitted);
        assert_eq!(
            proposal.surface_definition.category,
            SurfaceCategory::Regulatory
        );
    }
}
