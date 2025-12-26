//! MM Capital Program Types
//!
//! Core data structures for market maker management, quote bands,
//! inventory limits, and rebate schedules.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Market maker identifier
pub type MMId = String;

/// Surface identifier
pub type SurfaceId = String;

/// Market maker program configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketMakerProgram {
    /// Unique market maker ID
    pub mm_id: MMId,
    /// Market maker display name
    pub name: String,
    /// Market maker tier
    pub tier: MMTier,
    /// Approved surfaces for this MM
    pub approved_surfaces: Vec<SurfaceId>,
    /// Quote band requirements
    pub quote_bands: QuoteBands,
    /// Inventory limits
    pub inventory_limits: InventoryLimits,
    /// Rebate schedule
    pub rebate_schedule: RebateSchedule,
    /// Telemetry configuration
    pub telemetry_config: TelemetryConfig,
    /// Program status
    pub status: MMStatus,
    /// Created timestamp
    pub created_at: DateTime<Utc>,
    /// Last updated timestamp
    pub updated_at: DateTime<Utc>,
}

/// Market maker tier levels
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MMTier {
    /// Tier 1 - Premier market makers (highest volume, tightest spreads)
    Tier1,
    /// Tier 2 - Standard market makers
    Tier2,
    /// Tier 3 - Junior market makers
    Tier3,
    /// Trial - New market makers in evaluation
    Trial,
}

impl MMTier {
    /// Get base rebate rate for tier (in basis points)
    pub fn base_rebate_bps(&self) -> f64 {
        match self {
            MMTier::Tier1 => 25.0,
            MMTier::Tier2 => 20.0,
            MMTier::Tier3 => 15.0,
            MMTier::Trial => 10.0,
        }
    }

    /// Get minimum quote time requirement (percentage)
    pub fn min_quote_time(&self) -> f64 {
        match self {
            MMTier::Tier1 => 95.0,
            MMTier::Tier2 => 90.0,
            MMTier::Tier3 => 85.0,
            MMTier::Trial => 80.0,
        }
    }

    /// Get maximum spread allowed (basis points)
    pub fn max_spread_bps(&self) -> f64 {
        match self {
            MMTier::Tier1 => 100.0,
            MMTier::Tier2 => 150.0,
            MMTier::Tier3 => 200.0,
            MMTier::Trial => 250.0,
        }
    }
}

/// Market maker status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MMStatus {
    /// Active and trading
    Active,
    /// Pending approval
    Pending,
    /// Suspended (compliance issue)
    Suspended,
    /// Probation (performance issue)
    Probation,
    /// Terminated
    Terminated,
}

/// Quote band requirements
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuoteBands {
    /// Maximum bid-ask spread (basis points)
    pub max_spread_bps: f64,
    /// Minimum quote size
    pub min_quote_size: u64,
    /// Maximum quote size
    pub max_quote_size: u64,
    /// Minimum time quoting (percentage of session)
    pub min_quote_time_pct: f64,
    /// Quote refresh interval (seconds)
    pub quote_refresh_secs: u32,
    /// Maximum quote updates per minute
    pub max_updates_per_minute: u32,
    /// Quote improvement incentive (extra rebate for tighter spreads)
    pub improvement_incentive: bool,
}

impl Default for QuoteBands {
    fn default() -> Self {
        Self {
            max_spread_bps: 200.0,
            min_quote_size: 100,
            max_quote_size: 10000,
            min_quote_time_pct: 85.0,
            quote_refresh_secs: 30,
            max_updates_per_minute: 60,
            improvement_incentive: true,
        }
    }
}

/// Inventory limits for risk management
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryLimits {
    /// Maximum gross position per surface
    pub max_gross_position: u64,
    /// Maximum net position per surface
    pub max_net_position: i64,
    /// Maximum notional exposure per surface (USD)
    pub max_notional_per_surface: f64,
    /// Maximum total notional exposure (USD)
    pub max_total_notional: f64,
    /// Maximum loss per day (USD)
    pub max_daily_loss: f64,
    /// Loss threshold for warning (USD)
    pub loss_warning_threshold: f64,
    /// Enable auto-hedging
    pub auto_hedge_enabled: bool,
    /// Auto-hedge threshold (percentage of max position)
    pub auto_hedge_threshold_pct: f64,
}

impl Default for InventoryLimits {
    fn default() -> Self {
        Self {
            max_gross_position: 50000,
            max_net_position: 25000,
            max_notional_per_surface: 1_000_000.0,
            max_total_notional: 10_000_000.0,
            max_daily_loss: 100_000.0,
            loss_warning_threshold: 50_000.0,
            auto_hedge_enabled: false,
            auto_hedge_threshold_pct: 80.0,
        }
    }
}

/// Rebate schedule configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RebateSchedule {
    /// Base rebate rate (basis points)
    pub base_rebate_bps: f64,
    /// Volume tiers for additional rebates
    pub volume_tiers: Vec<VolumeTier>,
    /// Performance bonuses
    pub performance_bonuses: Vec<PerformanceBonus>,
    /// Spread credit configuration
    pub spread_credits: SpreadCreditConfig,
    /// Payment frequency
    pub payment_frequency: PaymentFrequency,
    /// Minimum payout threshold (USD)
    pub min_payout_threshold: f64,
}

impl Default for RebateSchedule {
    fn default() -> Self {
        Self {
            base_rebate_bps: 20.0,
            volume_tiers: vec![
                VolumeTier {
                    min_volume: 100_000,
                    max_volume: Some(500_000),
                    rebate_bps: 2.0,
                },
                VolumeTier {
                    min_volume: 500_000,
                    max_volume: Some(1_000_000),
                    rebate_bps: 5.0,
                },
                VolumeTier {
                    min_volume: 1_000_000,
                    max_volume: None,
                    rebate_bps: 10.0,
                },
            ],
            performance_bonuses: vec![
                PerformanceBonus {
                    metric: PerformanceMetric::QuoteTimeAbove95,
                    bonus_bps: 3.0,
                },
                PerformanceBonus {
                    metric: PerformanceMetric::SpreadBelow100Bps,
                    bonus_bps: 2.0,
                },
            ],
            spread_credits: SpreadCreditConfig::default(),
            payment_frequency: PaymentFrequency::Monthly,
            min_payout_threshold: 100.0,
        }
    }
}

/// Volume tier for rebate calculation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VolumeTier {
    /// Minimum volume for this tier (USD notional)
    pub min_volume: u64,
    /// Maximum volume for this tier (None = unlimited)
    pub max_volume: Option<u64>,
    /// Additional rebate for this tier (basis points)
    pub rebate_bps: f64,
}

/// Performance bonus configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerformanceBonus {
    /// Metric to measure
    pub metric: PerformanceMetric,
    /// Bonus rebate (basis points)
    pub bonus_bps: f64,
}

/// Performance metrics for bonuses
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PerformanceMetric {
    /// Quote time above 95%
    QuoteTimeAbove95,
    /// Quote time above 98%
    QuoteTimeAbove98,
    /// Average spread below 100 bps
    SpreadBelow100Bps,
    /// Average spread below 50 bps
    SpreadBelow50Bps,
    /// Fill ratio above 80%
    FillRatioAbove80,
    /// Fill ratio above 90%
    FillRatioAbove90,
    /// No compliance violations
    NoViolations,
}

/// Spread credit configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpreadCreditConfig {
    /// Enable spread credits
    pub enabled: bool,
    /// Base spread for credit calculation (bps)
    pub base_spread_bps: f64,
    /// Credit per basis point tighter than base
    pub credit_per_bps: f64,
    /// Maximum credit per trade (bps)
    pub max_credit_bps: f64,
}

impl Default for SpreadCreditConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            base_spread_bps: 200.0,
            credit_per_bps: 0.1,
            max_credit_bps: 10.0,
        }
    }
}

/// Payment frequency for rebates
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaymentFrequency {
    Daily,
    Weekly,
    Monthly,
    Quarterly,
}

/// Telemetry configuration for MM monitoring
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryConfig {
    /// Enable real-time telemetry
    pub real_time_enabled: bool,
    /// Telemetry reporting interval (seconds)
    pub reporting_interval_secs: u32,
    /// Metrics to track
    pub tracked_metrics: Vec<TelemetryMetric>,
    /// Alert thresholds
    pub alerts: Vec<TelemetryAlert>,
    /// Dashboard endpoint
    pub dashboard_endpoint: Option<String>,
}

impl Default for TelemetryConfig {
    fn default() -> Self {
        Self {
            real_time_enabled: true,
            reporting_interval_secs: 60,
            tracked_metrics: vec![
                TelemetryMetric::QuoteTime,
                TelemetryMetric::AverageSpread,
                TelemetryMetric::Volume,
                TelemetryMetric::Position,
                TelemetryMetric::PnL,
            ],
            alerts: vec![
                TelemetryAlert {
                    metric: TelemetryMetric::QuoteTime,
                    threshold: 80.0,
                    comparison: Comparison::LessThan,
                    severity: AlertSeverity::Warning,
                },
                TelemetryAlert {
                    metric: TelemetryMetric::PnL,
                    threshold: -50000.0,
                    comparison: Comparison::LessThan,
                    severity: AlertSeverity::Critical,
                },
            ],
            dashboard_endpoint: None,
        }
    }
}

/// Telemetry metrics
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TelemetryMetric {
    /// Quote time percentage
    QuoteTime,
    /// Average bid-ask spread
    AverageSpread,
    /// Trading volume
    Volume,
    /// Current position
    Position,
    /// Profit and loss
    PnL,
    /// Fill ratio
    FillRatio,
    /// Quote updates per minute
    QuoteUpdates,
    /// Latency
    Latency,
}

/// Telemetry alert configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryAlert {
    /// Metric to monitor
    pub metric: TelemetryMetric,
    /// Threshold value
    pub threshold: f64,
    /// Comparison type
    pub comparison: Comparison,
    /// Alert severity
    pub severity: AlertSeverity,
}

/// Comparison type for alerts
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Comparison {
    GreaterThan,
    LessThan,
    Equal,
}

/// Alert severity
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlertSeverity {
    Info,
    Warning,
    Critical,
}

/// MM quote for a surface
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MMQuote {
    /// Quote ID
    pub quote_id: Uuid,
    /// Market maker ID
    pub mm_id: MMId,
    /// Surface ID
    pub surface_id: SurfaceId,
    /// Bid price
    pub bid_price: f64,
    /// Bid size
    pub bid_size: u64,
    /// Ask price
    pub ask_price: f64,
    /// Ask size
    pub ask_size: u64,
    /// Quote timestamp
    pub timestamp: DateTime<Utc>,
    /// Quote valid until
    pub valid_until: DateTime<Utc>,
    /// Quote status
    pub status: QuoteStatus,
}

impl MMQuote {
    /// Calculate spread in basis points
    pub fn spread_bps(&self) -> f64 {
        if self.bid_price > 0.0 {
            ((self.ask_price - self.bid_price) / self.bid_price) * 10_000.0
        } else {
            0.0
        }
    }

    /// Calculate mid price
    pub fn mid_price(&self) -> f64 {
        (self.bid_price + self.ask_price) / 2.0
    }
}

/// Quote status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuoteStatus {
    /// Quote is active
    Active,
    /// Quote is cancelled
    Cancelled,
    /// Quote has expired
    Expired,
    /// Quote was filled
    Filled,
}

/// MM trade fill
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MMFill {
    /// Fill ID
    pub fill_id: Uuid,
    /// Market maker ID
    pub mm_id: MMId,
    /// Surface ID
    pub surface_id: SurfaceId,
    /// Side (buy/sell from MM perspective)
    pub side: FillSide,
    /// Fill price
    pub price: f64,
    /// Fill quantity
    pub quantity: u64,
    /// Notional value
    pub notional: f64,
    /// Quote spread at time of fill (bps)
    pub spread_at_fill_bps: f64,
    /// Rebate earned
    pub rebate_earned: f64,
    /// Spread credit earned
    pub spread_credit: f64,
    /// Fill timestamp
    pub timestamp: DateTime<Utc>,
}

/// Fill side from MM perspective
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FillSide {
    /// MM bought (provided liquidity on bid)
    Bought,
    /// MM sold (provided liquidity on ask)
    Sold,
}

/// MM position for a surface
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MMPosition {
    /// Market maker ID
    pub mm_id: MMId,
    /// Surface ID
    pub surface_id: SurfaceId,
    /// Long quantity
    pub long_qty: u64,
    /// Short quantity
    pub short_qty: u64,
    /// Net position
    pub net_qty: i64,
    /// Average entry price
    pub avg_entry_price: f64,
    /// Current market price
    pub current_price: f64,
    /// Unrealized P&L
    pub unrealized_pnl: f64,
    /// Realized P&L
    pub realized_pnl: f64,
    /// Last updated
    pub updated_at: DateTime<Utc>,
}

impl MMPosition {
    /// Calculate total P&L
    pub fn total_pnl(&self) -> f64 {
        self.unrealized_pnl + self.realized_pnl
    }

    /// Check if position is within limits
    pub fn is_within_limits(&self, limits: &InventoryLimits) -> bool {
        let gross = self.long_qty + self.short_qty;
        gross <= limits.max_gross_position && self.net_qty.abs() <= limits.max_net_position
    }
}

/// Daily MM performance summary
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MMDailyPerformance {
    /// Market maker ID
    pub mm_id: MMId,
    /// Date
    pub date: chrono::NaiveDate,
    /// Total volume traded
    pub total_volume: u64,
    /// Total notional traded (USD)
    pub total_notional: f64,
    /// Number of trades
    pub trade_count: u32,
    /// Average spread (bps)
    pub avg_spread_bps: f64,
    /// Quote time percentage
    pub quote_time_pct: f64,
    /// Fill ratio (fills / quotes)
    pub fill_ratio: f64,
    /// Total P&L
    pub total_pnl: f64,
    /// Total rebates earned
    pub total_rebates: f64,
    /// Total spread credits
    pub total_spread_credits: f64,
    /// Compliance violations
    pub violations: Vec<ComplianceViolation>,
}

/// Compliance violation record
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComplianceViolation {
    /// Violation ID
    pub violation_id: Uuid,
    /// Violation type
    pub violation_type: ViolationType,
    /// Description
    pub description: String,
    /// Severity
    pub severity: AlertSeverity,
    /// Timestamp
    pub timestamp: DateTime<Utc>,
    /// Resolution status
    pub resolved: bool,
}

/// Types of compliance violations
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViolationType {
    /// Spread too wide
    SpreadViolation,
    /// Quote time below minimum
    QuoteTimeViolation,
    /// Position limit exceeded
    PositionLimitViolation,
    /// Loss limit exceeded
    LossLimitViolation,
    /// Rate limit exceeded
    RateLimitViolation,
    /// Other violation
    Other,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mm_tier_base_rebate() {
        assert_eq!(MMTier::Tier1.base_rebate_bps(), 25.0);
        assert_eq!(MMTier::Tier2.base_rebate_bps(), 20.0);
        assert_eq!(MMTier::Tier3.base_rebate_bps(), 15.0);
        assert_eq!(MMTier::Trial.base_rebate_bps(), 10.0);
    }

    #[test]
    fn test_mm_quote_spread() {
        let quote = MMQuote {
            quote_id: Uuid::new_v4(),
            mm_id: "MM-001".to_string(),
            surface_id: "FDA-DRUG-001".to_string(),
            bid_price: 0.60,
            bid_size: 1000,
            ask_price: 0.62,
            ask_size: 1000,
            timestamp: Utc::now(),
            valid_until: Utc::now() + chrono::Duration::minutes(5),
            status: QuoteStatus::Active,
        };

        // Spread = (0.62 - 0.60) / 0.60 * 10000 = 333.33 bps
        assert!((quote.spread_bps() - 333.33).abs() < 1.0);
        assert!((quote.mid_price() - 0.61).abs() < 0.001);
    }

    #[test]
    fn test_position_within_limits() {
        let position = MMPosition {
            mm_id: "MM-001".to_string(),
            surface_id: "TEST".to_string(),
            long_qty: 1000,
            short_qty: 500,
            net_qty: 500,
            avg_entry_price: 0.65,
            current_price: 0.67,
            unrealized_pnl: 100.0,
            realized_pnl: 50.0,
            updated_at: Utc::now(),
        };

        let limits = InventoryLimits {
            max_gross_position: 2000,
            max_net_position: 1000,
            ..Default::default()
        };

        assert!(position.is_within_limits(&limits));

        let strict_limits = InventoryLimits {
            max_gross_position: 1000,
            max_net_position: 200,
            ..Default::default()
        };

        assert!(!position.is_within_limits(&strict_limits));
    }

    #[test]
    fn test_default_quote_bands() {
        let bands = QuoteBands::default();
        assert_eq!(bands.max_spread_bps, 200.0);
        assert_eq!(bands.min_quote_size, 100);
        assert!(bands.improvement_incentive);
    }

    #[test]
    fn test_default_rebate_schedule() {
        let schedule = RebateSchedule::default();
        assert_eq!(schedule.base_rebate_bps, 20.0);
        assert_eq!(schedule.volume_tiers.len(), 3);
        assert_eq!(schedule.performance_bonuses.len(), 2);
    }

    #[test]
    fn test_position_total_pnl() {
        let position = MMPosition {
            mm_id: "MM-001".to_string(),
            surface_id: "TEST".to_string(),
            long_qty: 0,
            short_qty: 0,
            net_qty: 0,
            avg_entry_price: 0.0,
            current_price: 0.0,
            unrealized_pnl: 100.0,
            realized_pnl: 50.0,
            updated_at: Utc::now(),
        };

        assert_eq!(position.total_pnl(), 150.0);
    }
}
