//! Deterministic test fixtures for integration testing
//!
//! These fixtures provide consistent, reproducible test data for:
//! - Oracle feed scenarios (FDA approvals, regulatory decisions, weather events)
//! - Dispute resolution workflows
//! - Market maker quoting scenarios
//! - EQC certification workflows

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Deterministic seed for reproducible random data
pub const DETERMINISTIC_SEED: u64 = 0xDEADBEEF_CAFEBABE;

/// Oracle test fixture with pre-defined feed data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OracleFixture {
    pub surface_id: String,
    pub surface_name: String,
    pub category: SurfaceCategory,
    pub feeds: Vec<FeedFixture>,
    pub expected_resolution: bool,
    pub expected_value: serde_json::Value,
    pub expected_confidence: f64,
    pub dispute_scenario: Option<DisputeScenario>,
}

/// Surface category for fixtures
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SurfaceCategory {
    Regulatory,
    Macro,
    Weather,
    Corporate,
    Infrastructure,
}

/// Individual feed fixture
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedFixture {
    pub source_id: String,
    pub source_type: FeedSourceType,
    pub value: serde_json::Value,
    pub confidence: f64,
    pub timestamp_offset_secs: i64,
    pub is_first_party: bool,
}

/// Feed source type
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FeedSourceType {
    GovApi,
    Newswire,
    FirstParty,
    DataVendor,
}

/// Dispute scenario for testing
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisputeScenario {
    pub should_file_dispute: bool,
    pub dispute_reason: String,
    pub escalate_to_panel: bool,
    pub panel_votes: Option<PanelVotesFixture>,
    pub escalate_to_arbitrator: bool,
    pub arbitrator_decision: Option<serde_json::Value>,
    pub expected_final_stage: DisputeStageFixture,
    pub expected_final_value: serde_json::Value,
}

/// Panel votes fixture
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PanelVotesFixture {
    pub votes_for: u32,
    pub votes_against: u32,
    pub abstentions: u32,
    pub panel_size: u32,
}

/// Dispute stage fixture
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisputeStageFixture {
    Automated,
    Panel,
    Arbitrator,
}

impl OracleFixture {
    /// FDA approval granted - clear consensus from multiple sources
    pub fn fda_approval_granted() -> Self {
        Self {
            surface_id: "FDA-APPROVAL-XYZ-2024".to_string(),
            surface_name: "FDA Approval: Drug XYZ by Q2 2024".to_string(),
            category: SurfaceCategory::Regulatory,
            feeds: vec![
                FeedFixture {
                    source_id: "fda-gov-api".to_string(),
                    source_type: FeedSourceType::GovApi,
                    value: serde_json::json!({ "approved": true, "date": "2024-03-15" }),
                    confidence: 0.99,
                    timestamp_offset_secs: 0,
                    is_first_party: false,
                },
                FeedFixture {
                    source_id: "reuters-pharma".to_string(),
                    source_type: FeedSourceType::Newswire,
                    value: serde_json::json!(true),
                    confidence: 0.95,
                    timestamp_offset_secs: 60,
                    is_first_party: false,
                },
                FeedFixture {
                    source_id: "bloomberg-health".to_string(),
                    source_type: FeedSourceType::Newswire,
                    value: serde_json::json!(true),
                    confidence: 0.93,
                    timestamp_offset_secs: 120,
                    is_first_party: false,
                },
            ],
            expected_resolution: true,
            expected_value: serde_json::json!(true),
            expected_confidence: 0.95,
            dispute_scenario: None,
        }
    }

    /// FDA approval denied - clear rejection
    pub fn fda_approval_denied() -> Self {
        Self {
            surface_id: "FDA-APPROVAL-ABC-2024".to_string(),
            surface_name: "FDA Approval: Drug ABC by Q3 2024".to_string(),
            category: SurfaceCategory::Regulatory,
            feeds: vec![
                FeedFixture {
                    source_id: "fda-gov-api".to_string(),
                    source_type: FeedSourceType::GovApi,
                    value: serde_json::json!({ "approved": false, "reason": "insufficient_data" }),
                    confidence: 0.99,
                    timestamp_offset_secs: 0,
                    is_first_party: false,
                },
                FeedFixture {
                    source_id: "reuters-pharma".to_string(),
                    source_type: FeedSourceType::Newswire,
                    value: serde_json::json!(false),
                    confidence: 0.94,
                    timestamp_offset_secs: 45,
                    is_first_party: false,
                },
            ],
            expected_resolution: true,
            expected_value: serde_json::json!(false),
            expected_confidence: 0.96,
            dispute_scenario: None,
        }
    }

    /// Fed rate decision - numeric consensus
    pub fn fed_rate_hold() -> Self {
        Self {
            surface_id: "FED-RATE-DEC-2024".to_string(),
            surface_name: "Fed Rate: December 2024 Decision".to_string(),
            category: SurfaceCategory::Macro,
            feeds: vec![
                FeedFixture {
                    source_id: "fed-gov-api".to_string(),
                    source_type: FeedSourceType::GovApi,
                    value: serde_json::json!(5.25),
                    confidence: 1.0,
                    timestamp_offset_secs: 0,
                    is_first_party: false,
                },
                FeedFixture {
                    source_id: "bloomberg-rates".to_string(),
                    source_type: FeedSourceType::DataVendor,
                    value: serde_json::json!(5.25),
                    confidence: 0.98,
                    timestamp_offset_secs: 30,
                    is_first_party: false,
                },
                FeedFixture {
                    source_id: "reuters-fx".to_string(),
                    source_type: FeedSourceType::Newswire,
                    value: serde_json::json!(5.25),
                    confidence: 0.97,
                    timestamp_offset_secs: 45,
                    is_first_party: false,
                },
            ],
            expected_resolution: true,
            expected_value: serde_json::json!(5.25),
            expected_confidence: 0.98,
            dispute_scenario: None,
        }
    }

    /// Hurricane category determination - with dispute escalation
    pub fn hurricane_disputed() -> Self {
        Self {
            surface_id: "HURRICANE-CAT-2024".to_string(),
            surface_name: "Hurricane Category: Storm Alpha at Landfall".to_string(),
            category: SurfaceCategory::Weather,
            feeds: vec![
                FeedFixture {
                    source_id: "noaa-api".to_string(),
                    source_type: FeedSourceType::GovApi,
                    value: serde_json::json!(4),
                    confidence: 0.85,
                    timestamp_offset_secs: 0,
                    is_first_party: false,
                },
                FeedFixture {
                    source_id: "weather-channel".to_string(),
                    source_type: FeedSourceType::DataVendor,
                    value: serde_json::json!(3),
                    confidence: 0.80,
                    timestamp_offset_secs: 120,
                    is_first_party: false,
                },
                FeedFixture {
                    source_id: "accuweather".to_string(),
                    source_type: FeedSourceType::DataVendor,
                    value: serde_json::json!(4),
                    confidence: 0.82,
                    timestamp_offset_secs: 180,
                    is_first_party: false,
                },
            ],
            expected_resolution: true,
            expected_value: serde_json::json!(4),
            expected_confidence: 0.82,
            dispute_scenario: Some(DisputeScenario {
                should_file_dispute: true,
                dispute_reason: "Weather Channel recorded Cat 3 at exact landfall time".to_string(),
                escalate_to_panel: true,
                panel_votes: Some(PanelVotesFixture {
                    votes_for: 3,
                    votes_against: 2,
                    abstentions: 0,
                    panel_size: 5,
                }),
                escalate_to_arbitrator: false,
                arbitrator_decision: None,
                expected_final_stage: DisputeStageFixture::Panel,
                expected_final_value: serde_json::json!(4),
            }),
        }
    }

    /// Conflicting feeds - requires first-party override
    pub fn conflicting_with_first_party() -> Self {
        Self {
            surface_id: "SEC-RULING-2024".to_string(),
            surface_name: "SEC Enforcement Action: Company DEF".to_string(),
            category: SurfaceCategory::Regulatory,
            feeds: vec![
                FeedFixture {
                    source_id: "newswire-1".to_string(),
                    source_type: FeedSourceType::Newswire,
                    value: serde_json::json!("fine_issued"),
                    confidence: 0.70,
                    timestamp_offset_secs: 0,
                    is_first_party: false,
                },
                FeedFixture {
                    source_id: "newswire-2".to_string(),
                    source_type: FeedSourceType::Newswire,
                    value: serde_json::json!("no_action"),
                    confidence: 0.65,
                    timestamp_offset_secs: 30,
                    is_first_party: false,
                },
                FeedFixture {
                    source_id: "eventindex-adjudicator".to_string(),
                    source_type: FeedSourceType::FirstParty,
                    value: serde_json::json!("settlement_reached"),
                    confidence: 0.99,
                    timestamp_offset_secs: 3600,
                    is_first_party: true,
                },
            ],
            expected_resolution: true,
            expected_value: serde_json::json!("settlement_reached"),
            expected_confidence: 0.99,
            dispute_scenario: None,
        }
    }

    /// Full arbitration scenario
    pub fn full_arbitration() -> Self {
        Self {
            surface_id: "PORT-DELAY-2024".to_string(),
            surface_name: "Port Delay: LA/Long Beach Congestion Days".to_string(),
            category: SurfaceCategory::Infrastructure,
            feeds: vec![
                FeedFixture {
                    source_id: "port-api".to_string(),
                    source_type: FeedSourceType::GovApi,
                    value: serde_json::json!(14),
                    confidence: 0.85,
                    timestamp_offset_secs: 0,
                    is_first_party: false,
                },
                FeedFixture {
                    source_id: "shipping-tracker".to_string(),
                    source_type: FeedSourceType::DataVendor,
                    value: serde_json::json!(21),
                    confidence: 0.88,
                    timestamp_offset_secs: 60,
                    is_first_party: false,
                },
            ],
            expected_resolution: false, // No consensus
            expected_value: serde_json::json!(null),
            expected_confidence: 0.0,
            dispute_scenario: Some(DisputeScenario {
                should_file_dispute: true,
                dispute_reason: "Significant discrepancy in delay measurements".to_string(),
                escalate_to_panel: true,
                panel_votes: Some(PanelVotesFixture {
                    votes_for: 2,
                    votes_against: 2,
                    abstentions: 1,
                    panel_size: 5,
                }),
                escalate_to_arbitrator: true,
                arbitrator_decision: Some(serde_json::json!(18)),
                expected_final_stage: DisputeStageFixture::Arbitrator,
                expected_final_value: serde_json::json!(18),
            }),
        }
    }
}

/// Market maker simulation fixtures
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MMSimulationFixture {
    pub surface_id: String,
    pub num_makers: usize,
    pub simulation_duration_secs: u64,
    pub quote_interval_ms: u64,
    pub maker_configs: Vec<MakerConfig>,
    pub expected_metrics: ExpectedMetrics,
}

/// Individual market maker config
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MakerConfig {
    pub maker_id: String,
    pub tier: u8,
    pub strategy: QuoteStrategy,
    pub base_spread_bps: u32,
    pub max_inventory: u64,
    pub quote_size: u64,
}

/// Quote strategy type
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuoteStrategy {
    Passive,
    Aggressive,
    VolatilityAdjusted,
}

/// Expected simulation metrics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpectedMetrics {
    pub min_uptime_pct: f64,
    pub max_spread_bps: u32,
    pub min_quote_count: u64,
    pub max_inventory_breach_count: u32,
}

impl MMSimulationFixture {
    /// Standard three-maker scenario
    pub fn three_makers_standard() -> Self {
        Self {
            surface_id: "FDA-APPROVAL-XYZ-2024".to_string(),
            num_makers: 3,
            simulation_duration_secs: 60,
            quote_interval_ms: 100,
            maker_configs: vec![
                MakerConfig {
                    maker_id: "MM-TIER1-001".to_string(),
                    tier: 1,
                    strategy: QuoteStrategy::Aggressive,
                    base_spread_bps: 50,
                    max_inventory: 10000,
                    quote_size: 100,
                },
                MakerConfig {
                    maker_id: "MM-TIER2-001".to_string(),
                    tier: 2,
                    strategy: QuoteStrategy::Passive,
                    base_spread_bps: 100,
                    max_inventory: 5000,
                    quote_size: 50,
                },
                MakerConfig {
                    maker_id: "MM-TIER3-001".to_string(),
                    tier: 3,
                    strategy: QuoteStrategy::VolatilityAdjusted,
                    base_spread_bps: 150,
                    max_inventory: 2000,
                    quote_size: 25,
                },
            ],
            expected_metrics: ExpectedMetrics {
                min_uptime_pct: 95.0,
                max_spread_bps: 300,
                min_quote_count: 500,
                max_inventory_breach_count: 0,
            },
        }
    }

    /// High-volatility stress test
    pub fn high_volatility_stress() -> Self {
        Self {
            surface_id: "HURRICANE-CAT-2024".to_string(),
            num_makers: 2,
            simulation_duration_secs: 30,
            quote_interval_ms: 50,
            maker_configs: vec![
                MakerConfig {
                    maker_id: "MM-STRESS-001".to_string(),
                    tier: 1,
                    strategy: QuoteStrategy::VolatilityAdjusted,
                    base_spread_bps: 100,
                    max_inventory: 5000,
                    quote_size: 50,
                },
                MakerConfig {
                    maker_id: "MM-STRESS-002".to_string(),
                    tier: 2,
                    strategy: QuoteStrategy::Passive,
                    base_spread_bps: 200,
                    max_inventory: 3000,
                    quote_size: 30,
                },
            ],
            expected_metrics: ExpectedMetrics {
                min_uptime_pct: 90.0,
                max_spread_bps: 500,
                min_quote_count: 300,
                max_inventory_breach_count: 2,
            },
        }
    }
}

/// Liquidity load test fixture
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiquidityLoadFixture {
    pub test_name: String,
    pub num_surfaces: usize,
    pub makers_per_surface: usize,
    pub requests_per_second: u32,
    pub duration_secs: u64,
    pub expected_latency_p99_ms: u64,
    pub expected_success_rate: f64,
}

impl LiquidityLoadFixture {
    /// Baseline load test
    pub fn baseline() -> Self {
        Self {
            test_name: "baseline_load".to_string(),
            num_surfaces: 5,
            makers_per_surface: 3,
            requests_per_second: 100,
            duration_secs: 10,
            expected_latency_p99_ms: 50,
            expected_success_rate: 0.999,
        }
    }

    /// Sustained high load
    pub fn sustained_high() -> Self {
        Self {
            test_name: "sustained_high_load".to_string(),
            num_surfaces: 10,
            makers_per_surface: 5,
            requests_per_second: 500,
            duration_secs: 30,
            expected_latency_p99_ms: 100,
            expected_success_rate: 0.995,
        }
    }

    /// Burst traffic pattern
    pub fn burst_traffic() -> Self {
        Self {
            test_name: "burst_traffic".to_string(),
            num_surfaces: 8,
            makers_per_surface: 4,
            requests_per_second: 1000, // Spike
            duration_secs: 5,
            expected_latency_p99_ms: 200,
            expected_success_rate: 0.99,
        }
    }
}

/// EQC workflow fixture
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EQCFixture {
    pub proposal_name: String,
    pub surface_category: SurfaceCategory,
    pub hedging_intent: String,
    pub data_sources: Vec<String>,
    pub committee_size: usize,
    pub expected_approval: bool,
    pub evaluation_stages: Vec<EvaluationStageFixture>,
}

/// Evaluation stage fixture
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvaluationStageFixture {
    pub stage_name: String,
    pub pass: bool,
    pub notes: String,
}

impl EQCFixture {
    /// Standard FDA surface approval
    pub fn fda_surface_approval() -> Self {
        Self {
            proposal_name: "FDA Drug Approval: Generic Timeline".to_string(),
            surface_category: SurfaceCategory::Regulatory,
            hedging_intent: "Pharmaceutical companies hedging R&D budget against approval delays".to_string(),
            data_sources: vec![
                "FDA.gov API".to_string(),
                "ClinicalTrials.gov".to_string(),
                "Reuters Health".to_string(),
            ],
            committee_size: 5,
            expected_approval: true,
            evaluation_stages: vec![
                EvaluationStageFixture {
                    stage_name: "Initial Screening".to_string(),
                    pass: true,
                    notes: "Valid hedging use case identified".to_string(),
                },
                EvaluationStageFixture {
                    stage_name: "Legal Review".to_string(),
                    pass: true,
                    notes: "No MNPI concerns - public data sources only".to_string(),
                },
                EvaluationStageFixture {
                    stage_name: "Risk Assessment".to_string(),
                    pass: true,
                    notes: "Low manipulation risk due to regulatory nature".to_string(),
                },
                EvaluationStageFixture {
                    stage_name: "Data Source Validation".to_string(),
                    pass: true,
                    notes: "FDA API provides authoritative resolution source".to_string(),
                },
                EvaluationStageFixture {
                    stage_name: "Resolution Review".to_string(),
                    pass: true,
                    notes: "Binary outcome with clear resolution criteria".to_string(),
                },
                EvaluationStageFixture {
                    stage_name: "Committee Discussion".to_string(),
                    pass: true,
                    notes: "Unanimous support for approval".to_string(),
                },
            ],
        }
    }

    /// Rejected sports-adjacent surface
    pub fn sports_adjacent_rejection() -> Self {
        Self {
            proposal_name: "Sports Venue Weather Delays".to_string(),
            surface_category: SurfaceCategory::Weather,
            hedging_intent: "Event organizers hedging against weather cancellations".to_string(),
            data_sources: vec![
                "NOAA API".to_string(),
                "Weather.com".to_string(),
            ],
            committee_size: 5,
            expected_approval: false,
            evaluation_stages: vec![
                EvaluationStageFixture {
                    stage_name: "Initial Screening".to_string(),
                    pass: true,
                    notes: "Weather-based surface identified".to_string(),
                },
                EvaluationStageFixture {
                    stage_name: "Legal Review".to_string(),
                    pass: false,
                    notes: "REJECTED: Surface outcome tied to sports event outcomes - taxonomy violation".to_string(),
                },
            ],
        }
    }
}

/// Report generation fixture
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportFixture {
    pub report_type: ReportType,
    pub date_range_days: u32,
    pub num_records: usize,
    pub expected_violations: usize,
    pub expected_large_traders: usize,
}

/// Report type
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReportType {
    ComplianceActivity,
    PositionConcentration,
    LargeTrader,
}

impl ReportFixture {
    /// Monthly compliance activity report
    pub fn monthly_compliance() -> Self {
        Self {
            report_type: ReportType::ComplianceActivity,
            date_range_days: 30,
            num_records: 150,
            expected_violations: 3,
            expected_large_traders: 0,
        }
    }

    /// Quarterly position concentration
    pub fn quarterly_positions() -> Self {
        Self {
            report_type: ReportType::PositionConcentration,
            date_range_days: 90,
            num_records: 500,
            expected_violations: 0,
            expected_large_traders: 12,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_oracle_fixture_fda_approval() {
        let fixture = OracleFixture::fda_approval_granted();
        assert_eq!(fixture.feeds.len(), 3);
        assert!(fixture.expected_resolution);
        assert_eq!(fixture.expected_value, serde_json::json!(true));
    }

    #[test]
    fn test_oracle_fixture_dispute_scenario() {
        let fixture = OracleFixture::hurricane_disputed();
        assert!(fixture.dispute_scenario.is_some());
        let dispute = fixture.dispute_scenario.unwrap();
        assert!(dispute.should_file_dispute);
        assert!(dispute.escalate_to_panel);
        assert!(!dispute.escalate_to_arbitrator);
    }

    #[test]
    fn test_mm_simulation_fixture() {
        let fixture = MMSimulationFixture::three_makers_standard();
        assert_eq!(fixture.num_makers, 3);
        assert_eq!(fixture.maker_configs.len(), 3);
    }

    #[test]
    fn test_liquidity_load_fixture() {
        let fixture = LiquidityLoadFixture::baseline();
        assert!(fixture.expected_success_rate > 0.99);
    }

    #[test]
    fn test_eqc_fixture_approval() {
        let fixture = EQCFixture::fda_surface_approval();
        assert!(fixture.expected_approval);
        assert_eq!(fixture.evaluation_stages.len(), 6);
    }

    #[test]
    fn test_eqc_fixture_rejection() {
        let fixture = EQCFixture::sports_adjacent_rejection();
        assert!(!fixture.expected_approval);
        assert_eq!(fixture.evaluation_stages.len(), 2);
        assert!(!fixture.evaluation_stages[1].pass);
    }
}
