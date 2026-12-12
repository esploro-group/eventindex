//! RWA/Insurance Integration Types
//!
//! Core data structures for parametric insurance and RWA integration.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Parametric trigger for automated payouts
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParametricTrigger {
    /// Unique trigger ID
    pub trigger_id: Uuid,
    /// Associated insurance policy
    pub policy_id: String,
    /// Linked EventIndex surface
    pub surface_id: String,
    /// Trigger conditions
    pub conditions: TriggerConditions,
    /// Payout formula
    pub payout_formula: PayoutFormula,
    /// Current trigger status
    pub status: TriggerStatus,
    /// Creation timestamp
    pub created_at: DateTime<Utc>,
    /// Last evaluation timestamp
    pub last_evaluated: Option<DateTime<Utc>>,
}

/// Trigger conditions for parametric insurance
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TriggerConditions {
    /// NOAA hurricane category (1-5)
    pub noaa_hurricane_category: Option<HurricaneCondition>,
    /// ISO grid outage conditions
    pub iso_outage: Option<OutageCondition>,
    /// Port congestion conditions
    pub port_congestion: Option<CongestionCondition>,
    /// Temperature conditions
    pub temperature: Option<TemperatureCondition>,
    /// Precipitation conditions
    pub precipitation: Option<PrecipitationCondition>,
    /// Custom conditions
    pub custom_conditions: Vec<CustomCondition>,
    /// Logical operator for combining conditions
    pub operator: ConditionOperator,
}

/// Hurricane trigger condition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HurricaneCondition {
    /// Minimum category to trigger (1-5)
    pub min_category: u8,
    /// Maximum category (optional)
    pub max_category: Option<u8>,
    /// Geographic region
    pub region: GeographicRegion,
    /// Observation window (hours)
    pub observation_window_hours: u32,
}

/// Power outage condition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutageCondition {
    /// Minimum outage duration (hours)
    pub min_duration_hours: u32,
    /// Minimum affected customers
    pub min_affected_customers: Option<u64>,
    /// ISO region
    pub iso_region: String,
    /// Outage type
    pub outage_type: OutageType,
}

/// Outage types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutageType {
    /// Generation shortfall
    Generation,
    /// Transmission failure
    Transmission,
    /// Distribution failure
    Distribution,
    /// Any type
    Any,
}

/// Port congestion condition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CongestionCondition {
    /// Minimum congestion duration (days)
    pub min_duration_days: u32,
    /// Port identifier
    pub port_id: String,
    /// Congestion severity
    pub min_severity: CongestionSeverity,
}

/// Congestion severity levels
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CongestionSeverity {
    Low,
    Moderate,
    High,
    Severe,
    Critical,
}

/// Temperature trigger condition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemperatureCondition {
    /// Threshold type
    pub threshold_type: ThresholdType,
    /// Temperature threshold (Celsius)
    pub threshold_celsius: f64,
    /// Consecutive days required
    pub consecutive_days: u32,
    /// Location
    pub location: GeographicRegion,
}

/// Precipitation trigger condition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrecipitationCondition {
    /// Threshold type
    pub threshold_type: ThresholdType,
    /// Precipitation threshold (mm)
    pub threshold_mm: f64,
    /// Time window (hours)
    pub time_window_hours: u32,
    /// Location
    pub location: GeographicRegion,
}

/// Threshold comparison type
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ThresholdType {
    /// Value above threshold
    Above,
    /// Value below threshold
    Below,
    /// Value within range
    Within { tolerance: f64 },
}

/// Custom condition for flexible triggering
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomCondition {
    /// Condition name
    pub name: String,
    /// Data source
    pub data_source: DataSource,
    /// Field to evaluate
    pub field: String,
    /// Comparison operator
    pub operator: ComparisonOperator,
    /// Threshold value
    pub threshold: serde_json::Value,
}

/// Data sources for trigger evaluation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DataSource {
    /// NOAA weather data
    NOAA { endpoint: String },
    /// ISO energy data
    ISO { region: String },
    /// Port authority data
    PortAuthority { port_id: String },
    /// EventIndex surface price
    EventIndex { surface_id: String },
    /// Custom HTTP API
    CustomAPI { url: String, auth: Option<String> },
}

/// Comparison operators
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComparisonOperator {
    Equal,
    NotEqual,
    GreaterThan,
    GreaterOrEqual,
    LessThan,
    LessOrEqual,
    Contains,
    StartsWith,
}

/// Logical operator for combining conditions
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConditionOperator {
    /// All conditions must be met
    And,
    /// Any condition must be met
    Or,
    /// At least N conditions must be met
    AtLeast { count: u32 },
}

/// Geographic region specification
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeographicRegion {
    /// Region name
    pub name: String,
    /// Region type
    pub region_type: RegionType,
    /// Bounding coordinates (optional)
    pub bounds: Option<GeoBounds>,
}

/// Region types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegionType {
    /// US state
    USState,
    /// Country
    Country,
    /// Custom polygon
    Custom,
    /// Named region (e.g., "Gulf of Mexico")
    Named,
}

/// Geographic bounding box
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeoBounds {
    pub north_lat: f64,
    pub south_lat: f64,
    pub east_lon: f64,
    pub west_lon: f64,
}

/// Payout formula for parametric insurance
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayoutFormula {
    /// Formula type
    pub formula_type: FormulaType,
    /// Base payout amount
    pub base_payout: f64,
    /// Maximum payout (cap)
    pub max_payout: f64,
    /// Currency
    pub currency: String,
    /// Deductible
    pub deductible: f64,
    /// Scaling factors
    pub scaling_factors: Vec<ScalingFactor>,
}

/// Formula types for payout calculation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FormulaType {
    /// Fixed amount on trigger
    Fixed,
    /// Linear scaling with severity
    Linear { slope: f64, intercept: f64 },
    /// Stepped payout based on thresholds
    Stepped { steps: Vec<PayoutStep> },
    /// Custom formula
    Custom { expression: String },
}

/// Payout step for stepped formula
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayoutStep {
    /// Threshold value
    pub threshold: f64,
    /// Payout at this step
    pub payout: f64,
}

/// Scaling factor for payout adjustment
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScalingFactor {
    /// Factor name
    pub name: String,
    /// Multiplier
    pub multiplier: f64,
    /// Condition for applying
    pub condition: Option<String>,
}

/// Trigger status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerStatus {
    /// Monitoring for trigger conditions
    Active,
    /// Trigger conditions met, pending confirmation
    Triggered,
    /// Payout in progress
    PayoutPending,
    /// Payout completed
    Settled,
    /// Trigger expired without activation
    Expired,
    /// Trigger disabled
    Disabled,
}

/// Trigger evaluation result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TriggerEvaluation {
    /// Trigger ID
    pub trigger_id: Uuid,
    /// Evaluation timestamp
    pub timestamp: DateTime<Utc>,
    /// Whether trigger fired
    pub triggered: bool,
    /// Condition evaluations
    pub condition_results: Vec<ConditionResult>,
    /// Calculated payout (if triggered)
    pub calculated_payout: Option<f64>,
    /// Data snapshot used for evaluation
    pub data_snapshot: serde_json::Value,
}

/// Individual condition evaluation result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConditionResult {
    /// Condition identifier
    pub condition_id: String,
    /// Whether condition was met
    pub met: bool,
    /// Actual value observed
    pub actual_value: serde_json::Value,
    /// Threshold value
    pub threshold_value: serde_json::Value,
    /// Data source used
    pub data_source: String,
}

/// Insurance policy reference
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InsurancePolicy {
    /// Policy ID
    pub policy_id: String,
    /// Policy holder
    pub holder: PolicyHolder,
    /// Coverage details
    pub coverage: Coverage,
    /// Premium details
    pub premium: Premium,
    /// Policy period
    pub effective_date: DateTime<Utc>,
    pub expiration_date: DateTime<Utc>,
    /// Associated triggers
    pub trigger_ids: Vec<Uuid>,
}

/// Policy holder information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyHolder {
    /// Holder ID
    pub id: String,
    /// Name
    pub name: String,
    /// Contact email
    pub email: String,
    /// Wallet address for payouts
    pub payout_address: Option<String>,
}

/// Coverage details
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Coverage {
    /// Coverage type
    pub coverage_type: CoverageType,
    /// Coverage limit
    pub limit: f64,
    /// Currency
    pub currency: String,
    /// Waiting period (hours)
    pub waiting_period_hours: u32,
}

/// Coverage types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoverageType {
    /// Weather-related losses
    Weather,
    /// Business interruption
    BusinessInterruption,
    /// Supply chain disruption
    SupplyChain,
    /// Energy price spike
    EnergyPrice,
    /// Custom coverage
    Custom,
}

/// Premium details
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Premium {
    /// Annual premium amount
    pub annual_amount: f64,
    /// Payment frequency
    pub frequency: PaymentFrequency,
    /// Currency
    pub currency: String,
}

/// Payment frequency
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaymentFrequency {
    Annual,
    SemiAnnual,
    Quarterly,
    Monthly,
}

/// Claim record
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claim {
    /// Claim ID
    pub claim_id: Uuid,
    /// Associated trigger
    pub trigger_id: Uuid,
    /// Policy ID
    pub policy_id: String,
    /// Claim amount
    pub amount: f64,
    /// Currency
    pub currency: String,
    /// Claim status
    pub status: ClaimStatus,
    /// Trigger evaluation that caused this claim
    pub evaluation: TriggerEvaluation,
    /// Created timestamp
    pub created_at: DateTime<Utc>,
    /// Paid timestamp
    pub paid_at: Option<DateTime<Utc>>,
    /// Transaction ID (if paid)
    pub transaction_id: Option<String>,
}

/// Claim status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClaimStatus {
    /// Claim submitted, pending review
    Pending,
    /// Claim approved, awaiting payment
    Approved,
    /// Payment in progress
    Processing,
    /// Claim paid
    Paid,
    /// Claim rejected
    Rejected,
    /// Claim disputed
    Disputed,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_trigger_conditions_serialization() {
        let conditions = TriggerConditions {
            noaa_hurricane_category: Some(HurricaneCondition {
                min_category: 3,
                max_category: Some(5),
                region: GeographicRegion {
                    name: "Florida".to_string(),
                    region_type: RegionType::USState,
                    bounds: None,
                },
                observation_window_hours: 24,
            }),
            iso_outage: None,
            port_congestion: None,
            temperature: None,
            precipitation: None,
            custom_conditions: vec![],
            operator: ConditionOperator::And,
        };

        let json = serde_json::to_string(&conditions).unwrap();
        assert!(json.contains("noaa_hurricane_category"));

        let parsed: TriggerConditions = serde_json::from_str(&json).unwrap();
        assert!(parsed.noaa_hurricane_category.is_some());
    }

    #[test]
    fn test_payout_formula() {
        let formula = PayoutFormula {
            formula_type: FormulaType::Stepped {
                steps: vec![
                    PayoutStep {
                        threshold: 3.0,
                        payout: 100_000.0,
                    },
                    PayoutStep {
                        threshold: 4.0,
                        payout: 500_000.0,
                    },
                    PayoutStep {
                        threshold: 5.0,
                        payout: 1_000_000.0,
                    },
                ],
            },
            base_payout: 0.0,
            max_payout: 1_000_000.0,
            currency: "USD".to_string(),
            deductible: 10_000.0,
            scaling_factors: vec![],
        };

        match &formula.formula_type {
            FormulaType::Stepped { steps } => {
                assert_eq!(steps.len(), 3);
            }
            _ => panic!("Expected stepped formula"),
        }
    }

    #[test]
    fn test_congestion_severity_ordering() {
        assert!(CongestionSeverity::Low < CongestionSeverity::Moderate);
        assert!(CongestionSeverity::High < CongestionSeverity::Critical);
    }

    #[test]
    fn test_trigger_status_transitions() {
        let status = TriggerStatus::Active;
        assert_eq!(status, TriggerStatus::Active);
    }
}
