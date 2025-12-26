//! Enterprise Pilot Types
//!
//! Core data structures for enterprise pilot management.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Pilot identifier
pub type PilotId = String;

/// Customer identifier
pub type CustomerId = String;

/// Surface identifier
pub type SurfaceId = String;

/// Enterprise pilot configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnterprisePilot {
    /// Unique pilot identifier
    pub pilot_id: PilotId,
    /// Customer information
    pub customer: CustomerInfo,
    /// Pilot environment
    pub environment: PilotEnvironment,
    /// Configured surfaces
    pub surfaces: Vec<PilotSurface>,
    /// Success criteria
    pub success_criteria: SuccessCriteria,
    /// Pilot schedule
    pub schedule: PilotSchedule,
    /// Current status
    pub status: PilotStatus,
    /// Assigned support team
    pub support_team: SupportTeam,
    /// Created timestamp
    pub created_at: DateTime<Utc>,
    /// Last updated
    pub updated_at: DateTime<Utc>,
}

/// Customer information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomerInfo {
    /// Customer ID
    pub customer_id: CustomerId,
    /// Company name
    pub company_name: String,
    /// Industry sector
    pub industry: Industry,
    /// Primary contact
    pub primary_contact: ContactInfo,
    /// Technical contact
    pub technical_contact: ContactInfo,
    /// Customer tier
    pub tier: CustomerTier,
    /// Regulatory requirements
    pub regulatory_requirements: Vec<RegulatoryRequirement>,
}

/// Industry sectors
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Industry {
    Pharmaceutical,
    Insurance,
    FinancialServices,
    Energy,
    Agriculture,
    Technology,
    Healthcare,
    RealEstate,
    Other,
}

/// Contact information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContactInfo {
    pub name: String,
    pub email: String,
    pub phone: Option<String>,
    pub role: String,
}

/// Customer tier
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CustomerTier {
    /// Strategic enterprise customer
    Strategic,
    /// Enterprise customer
    Enterprise,
    /// Growth customer
    Growth,
    /// Startup/SMB
    Startup,
}

/// Regulatory requirements
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegulatoryRequirement {
    SOC2,
    GDPR,
    HIPAA,
    FINRA,
    CFTC,
    SEC,
    MiFID2,
    EMIR,
}

/// Pilot environment configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PilotEnvironment {
    /// Environment ID
    pub environment_id: String,
    /// Environment type
    pub env_type: EnvironmentType,
    /// API endpoint
    pub api_endpoint: String,
    /// WebSocket endpoint
    pub ws_endpoint: Option<String>,
    /// Authentication config
    pub auth_config: AuthConfig,
    /// Rate limits
    pub rate_limits: RateLimits,
    /// Data retention days
    pub data_retention_days: u32,
    /// Isolation level
    pub isolation: IsolationLevel,
}

/// Environment type
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EnvironmentType {
    /// Sandbox - limited functionality for testing
    Sandbox,
    /// Staging - full functionality with test data
    Staging,
    /// Production - live environment
    Production,
}

/// Authentication configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthConfig {
    /// API key
    pub api_key: String,
    /// API secret (hashed)
    pub api_secret_hash: String,
    /// Allowed IP ranges
    pub allowed_ips: Vec<String>,
    /// OAuth2 client ID
    pub oauth_client_id: Option<String>,
    /// SSO configuration
    pub sso_config: Option<SSOConfig>,
}

/// SSO configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SSOConfig {
    pub provider: String,
    pub issuer_url: String,
    pub client_id: String,
}

/// Rate limits for pilot
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RateLimits {
    /// Requests per second
    pub requests_per_second: u32,
    /// Requests per minute
    pub requests_per_minute: u32,
    /// Concurrent connections
    pub max_connections: u32,
    /// Max order size
    pub max_order_size: u64,
    /// Max position size
    pub max_position_size: u64,
}

impl Default for RateLimits {
    fn default() -> Self {
        Self {
            requests_per_second: 10,
            requests_per_minute: 300,
            max_connections: 5,
            max_order_size: 10000,
            max_position_size: 100000,
        }
    }
}

/// Isolation level
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IsolationLevel {
    /// Shared infrastructure
    Shared,
    /// Dedicated resources
    Dedicated,
    /// Fully isolated
    FullyIsolated,
}

/// Pilot surface configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PilotSurface {
    /// Surface ID
    pub surface_id: SurfaceId,
    /// Surface name
    pub name: String,
    /// Surface category
    pub category: SurfaceCategory,
    /// Custom configuration
    pub config: SurfaceConfig,
    /// Enabled
    pub enabled: bool,
}

/// Surface categories
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SurfaceCategory {
    FDA,
    SEC,
    Weather,
    Insurance,
    Commodity,
    Custom,
}

/// Surface configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceConfig {
    /// Custom metadata
    pub metadata: serde_json::Value,
    /// Trading enabled
    pub trading_enabled: bool,
    /// Reporting enabled
    pub reporting_enabled: bool,
    /// Custom pricing model
    pub pricing_model: Option<String>,
}

/// Success criteria for pilot
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuccessCriteria {
    /// Target metrics
    pub metrics: Vec<SuccessMetric>,
    /// Milestone checkpoints
    pub milestones: Vec<Milestone>,
    /// Conversion criteria
    pub conversion_criteria: ConversionCriteria,
}

/// Success metric
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuccessMetric {
    /// Metric name
    pub name: String,
    /// Metric type
    pub metric_type: MetricType,
    /// Target value
    pub target_value: f64,
    /// Current value
    pub current_value: f64,
    /// Weight in overall score
    pub weight: f64,
}

/// Metric types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MetricType {
    /// Trading volume
    Volume,
    /// Number of trades
    TradeCount,
    /// API usage
    ApiCalls,
    /// User engagement
    Engagement,
    /// Uptime
    Uptime,
    /// Latency
    Latency,
    /// User satisfaction (NPS)
    NPS,
    /// Custom
    Custom,
}

/// Milestone checkpoint
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Milestone {
    /// Milestone ID
    pub milestone_id: Uuid,
    /// Milestone name
    pub name: String,
    /// Description
    pub description: String,
    /// Target date
    pub target_date: NaiveDate,
    /// Completion status
    pub status: MilestoneStatus,
    /// Completed date
    pub completed_at: Option<DateTime<Utc>>,
}

/// Milestone status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MilestoneStatus {
    Pending,
    InProgress,
    Completed,
    Delayed,
    Blocked,
}

/// Conversion criteria
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversionCriteria {
    /// Minimum volume threshold
    pub min_volume: u64,
    /// Minimum trade count
    pub min_trades: u32,
    /// Minimum active days
    pub min_active_days: u32,
    /// Required milestones
    pub required_milestones: Vec<String>,
    /// NPS threshold
    pub min_nps: Option<i32>,
}

/// Pilot schedule
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PilotSchedule {
    /// Start date
    pub start_date: NaiveDate,
    /// End date
    pub end_date: NaiveDate,
    /// Extension allowed
    pub extension_allowed: bool,
    /// Maximum extensions
    pub max_extensions: u32,
    /// Current extension count
    pub extension_count: u32,
    /// Review dates
    pub review_dates: Vec<NaiveDate>,
}

impl PilotSchedule {
    /// Check if pilot is active
    pub fn is_active(&self, date: NaiveDate) -> bool {
        date >= self.start_date && date <= self.end_date
    }

    /// Days remaining
    pub fn days_remaining(&self, date: NaiveDate) -> i64 {
        (self.end_date - date).num_days()
    }
}

/// Pilot status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PilotStatus {
    /// Draft - not yet started
    Draft,
    /// Onboarding - customer setup
    Onboarding,
    /// Active - pilot running
    Active,
    /// Extended - pilot extended
    Extended,
    /// Evaluating - end of pilot evaluation
    Evaluating,
    /// Converting - converting to production
    Converting,
    /// Completed - pilot finished
    Completed,
    /// Cancelled - pilot cancelled
    Cancelled,
}

/// Support team assignment
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupportTeam {
    /// Account executive
    pub account_exec: String,
    /// Solutions engineer
    pub solutions_engineer: String,
    /// Customer success manager
    pub csm: String,
    /// Technical support lead
    pub tech_support: Option<String>,
}

/// Pilot feedback
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PilotFeedback {
    /// Feedback ID
    pub feedback_id: Uuid,
    /// Pilot ID
    pub pilot_id: PilotId,
    /// Submitter info
    pub submitter: String,
    /// Feedback type
    pub feedback_type: FeedbackType,
    /// Category
    pub category: FeedbackCategory,
    /// Content
    pub content: String,
    /// Priority
    pub priority: FeedbackPriority,
    /// Status
    pub status: FeedbackStatus,
    /// Submitted at
    pub submitted_at: DateTime<Utc>,
    /// Resolved at
    pub resolved_at: Option<DateTime<Utc>>,
    /// Resolution notes
    pub resolution_notes: Option<String>,
}

/// Feedback type
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FeedbackType {
    Bug,
    FeatureRequest,
    Question,
    Compliment,
    Complaint,
    Suggestion,
}

/// Feedback category
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FeedbackCategory {
    API,
    UI,
    Performance,
    Documentation,
    Trading,
    Reporting,
    Integration,
    Other,
}

/// Feedback priority
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FeedbackPriority {
    Low,
    Medium,
    High,
    Critical,
}

/// Feedback status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FeedbackStatus {
    New,
    Acknowledged,
    InProgress,
    Resolved,
    WontFix,
}

/// Migration plan for production
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationPlan {
    /// Plan ID
    pub plan_id: Uuid,
    /// Pilot ID
    pub pilot_id: PilotId,
    /// Target production date
    pub target_date: NaiveDate,
    /// Migration steps
    pub steps: Vec<MigrationStep>,
    /// Rollback plan
    pub rollback_plan: String,
    /// Approval status
    pub approval_status: ApprovalStatus,
    /// Created at
    pub created_at: DateTime<Utc>,
}

/// Migration step
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationStep {
    /// Step number
    pub step_number: u32,
    /// Description
    pub description: String,
    /// Owner
    pub owner: String,
    /// Estimated duration (hours)
    pub duration_hours: f64,
    /// Dependencies
    pub dependencies: Vec<u32>,
    /// Status
    pub status: MigrationStepStatus,
}

/// Migration step status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MigrationStepStatus {
    Pending,
    InProgress,
    Completed,
    Failed,
    Skipped,
}

/// Approval status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApprovalStatus {
    Draft,
    PendingReview,
    Approved,
    Rejected,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pilot_schedule_active() {
        let schedule = PilotSchedule {
            start_date: NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
            end_date: NaiveDate::from_ymd_opt(2024, 3, 31).unwrap(),
            extension_allowed: true,
            max_extensions: 2,
            extension_count: 0,
            review_dates: vec![],
        };

        let during = NaiveDate::from_ymd_opt(2024, 2, 15).unwrap();
        let before = NaiveDate::from_ymd_opt(2023, 12, 15).unwrap();
        let after = NaiveDate::from_ymd_opt(2024, 4, 15).unwrap();

        assert!(schedule.is_active(during));
        assert!(!schedule.is_active(before));
        assert!(!schedule.is_active(after));
    }

    #[test]
    fn test_days_remaining() {
        let schedule = PilotSchedule {
            start_date: NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
            end_date: NaiveDate::from_ymd_opt(2024, 3, 31).unwrap(),
            extension_allowed: true,
            max_extensions: 2,
            extension_count: 0,
            review_dates: vec![],
        };

        let date = NaiveDate::from_ymd_opt(2024, 3, 1).unwrap();
        assert_eq!(schedule.days_remaining(date), 30);
    }

    #[test]
    fn test_default_rate_limits() {
        let limits = RateLimits::default();
        assert_eq!(limits.requests_per_second, 10);
        assert_eq!(limits.max_order_size, 10000);
    }
}
