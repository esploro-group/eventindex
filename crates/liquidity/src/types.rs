use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Unique identifier for a market maker
pub type MakerId = String;

/// Unique identifier for a quote
pub type QuoteId = String;

/// Surface identifier
pub type SurfaceId = String;

/// Interval range for surfaces (e.g., 0-25, 25-50, etc.)
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct IntervalRange {
    pub lower: u64,
    pub upper: u64,
}

impl IntervalRange {
    pub fn new(lower: u64, upper: u64) -> Self {
        Self { lower, upper }
    }

    pub fn midpoint(&self) -> f64 {
        (self.lower as f64 + self.upper as f64) / 2.0
    }

    pub fn width(&self) -> u64 {
        self.upper - self.lower
    }
}

/// Edge strike for binary outcomes
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EdgeStrike {
    pub strike_value: String,
    pub description: Option<String>,
}

/// Market state snapshot provided to MMs
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketState {
    /// Current best bid price per interval
    pub best_bids: HashMap<IntervalRange, f64>,
    /// Current best ask price per interval
    pub best_asks: HashMap<IntervalRange, f64>,
    /// Recent trade prices
    pub last_trades: Vec<TradeInfo>,
    /// Current implied probability (mid)
    pub implied_probability: Option<f64>,
    /// Market volatility estimate
    pub volatility: Option<f64>,
    /// Time to resolution (if known)
    pub time_to_resolution: Option<i64>,
    /// Total volume traded today
    pub daily_volume: u64,
    /// Open interest
    pub open_interest: u64,
    /// Timestamp
    pub timestamp: DateTime<Utc>,
}

/// Trade information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeInfo {
    pub price: f64,
    pub quantity: u64,
    pub side: TradeSide,
    pub timestamp: DateTime<Utc>,
}

/// Trade side
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TradeSide {
    Buy,
    Sell,
}

/// Inventory state for a market maker
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InventoryState {
    /// Position per interval range
    pub interval_positions: HashMap<IntervalRange, i64>,
    /// Position per edge strike
    pub edge_positions: HashMap<EdgeStrike, i64>,
    /// Total notional exposure
    pub total_notional: f64,
    /// Net delta exposure
    pub net_delta: f64,
    /// Cash balance
    pub cash_balance: f64,
    /// Unrealized PnL
    pub unrealized_pnl: f64,
    /// Realized PnL
    pub realized_pnl: f64,
}

impl InventoryState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Get total position across all intervals
    pub fn total_interval_position(&self) -> i64 {
        self.interval_positions.values().sum()
    }

    /// Get total position across all edge strikes
    pub fn total_edge_position(&self) -> i64 {
        self.edge_positions.values().sum()
    }

    /// Check if within position limits
    pub fn within_limits(&self, limits: &InventoryLimits) -> bool {
        let total_position = self.total_interval_position().unsigned_abs()
            + self.total_edge_position().unsigned_abs();

        total_position <= limits.max_total_position
            && self.total_notional.abs() <= limits.max_notional
            && self.net_delta.abs() <= limits.max_delta
    }
}

/// Inventory limits for a market maker
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryLimits {
    /// Maximum total position (contracts)
    pub max_total_position: u64,
    /// Maximum notional exposure
    pub max_notional: f64,
    /// Maximum delta exposure
    pub max_delta: f64,
    /// Maximum position per surface
    pub max_per_surface: u64,
    /// Maximum position per interval
    pub max_per_interval: u64,
}

impl Default for InventoryLimits {
    fn default() -> Self {
        Self {
            max_total_position: 10_000,
            max_notional: 1_000_000.0,
            max_delta: 100_000.0,
            max_per_surface: 5_000,
            max_per_interval: 1_000,
        }
    }
}

/// Quote request from the system to a market maker
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MakerQuoteRequest {
    /// Request ID
    pub request_id: String,
    /// Surface being quoted
    pub surface_id: SurfaceId,
    /// Intervals to quote
    pub interval_ranges: Vec<IntervalRange>,
    /// Edge strikes to quote
    pub edge_strikes: Vec<EdgeStrike>,
    /// Current inventory state
    pub current_inventory: InventoryState,
    /// Current market state
    pub market_state: MarketState,
    /// Request timestamp
    pub timestamp: DateTime<Utc>,
}

/// Quote response from a market maker
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MakerQuoteResponse {
    /// Request ID being responded to
    pub request_id: String,
    /// Market maker ID
    pub maker_id: MakerId,
    /// Individual quotes
    pub quotes: Vec<Quote>,
    /// Inventory bounds for these quotes
    pub inventory_bounds: InventoryBounds,
    /// Quote bands (spread requirements)
    pub quote_bands: QuoteBands,
    /// Response timestamp
    pub timestamp: DateTime<Utc>,
    /// Validity period in milliseconds
    pub valid_for_ms: u64,
}

/// Individual quote from a market maker
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Quote {
    /// Unique quote ID
    pub quote_id: QuoteId,
    /// What is being quoted
    pub quote_target: QuoteTarget,
    /// Bid price (willing to buy)
    pub bid_price: Option<f64>,
    /// Bid quantity
    pub bid_quantity: Option<u64>,
    /// Ask price (willing to sell)
    pub ask_price: Option<f64>,
    /// Ask quantity
    pub ask_quantity: Option<u64>,
}

impl Quote {
    /// Calculate spread
    pub fn spread(&self) -> Option<f64> {
        match (self.bid_price, self.ask_price) {
            (Some(bid), Some(ask)) => Some(ask - bid),
            _ => None,
        }
    }

    /// Calculate mid price
    pub fn mid_price(&self) -> Option<f64> {
        match (self.bid_price, self.ask_price) {
            (Some(bid), Some(ask)) => Some((bid + ask) / 2.0),
            _ => None,
        }
    }

    /// Check if quote is two-sided
    pub fn is_two_sided(&self) -> bool {
        self.bid_price.is_some()
            && self.ask_price.is_some()
            && self.bid_quantity.is_some()
            && self.ask_quantity.is_some()
    }
}

/// What is being quoted
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuoteTarget {
    Interval(IntervalRange),
    EdgeStrike(EdgeStrike),
}

/// Inventory bounds set by the MM
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryBounds {
    /// Maximum long position willing to take
    pub max_long: i64,
    /// Maximum short position willing to take
    pub max_short: i64,
    /// Target position (for mean reversion)
    pub target_position: i64,
}

impl Default for InventoryBounds {
    fn default() -> Self {
        Self {
            max_long: 1000,
            max_short: -1000,
            target_position: 0,
        }
    }
}

/// Quote bands (spread requirements)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuoteBands {
    /// Minimum spread required (as percentage)
    pub min_spread_pct: f64,
    /// Maximum spread allowed (as percentage)
    pub max_spread_pct: f64,
    /// Minimum quote size
    pub min_quantity: u64,
    /// Price tick size
    pub tick_size: f64,
}

impl Default for QuoteBands {
    fn default() -> Self {
        Self {
            min_spread_pct: 0.5,  // 0.5% minimum spread
            max_spread_pct: 10.0, // 10% maximum spread
            min_quantity: 1,
            tick_size: 0.01,
        }
    }
}

/// Market maker tier (determines privileges and obligations)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MMTier {
    /// Primary market maker - tightest spreads, highest rebates
    Primary,
    /// Secondary market maker - wider spreads allowed
    Secondary,
    /// Supplemental liquidity provider
    Supplemental,
}

impl MMTier {
    /// Get base rebate rate in basis points
    pub fn base_rebate_bps(&self) -> f64 {
        match self {
            MMTier::Primary => 20.0,      // 20 bps
            MMTier::Secondary => 15.0,    // 15 bps
            MMTier::Supplemental => 10.0, // 10 bps
        }
    }

    /// Get required quoting percentage (time at top of book)
    pub fn required_presence_pct(&self) -> f64 {
        match self {
            MMTier::Primary => 80.0,      // 80% of time
            MMTier::Secondary => 60.0,    // 60% of time
            MMTier::Supplemental => 40.0, // 40% of time
        }
    }
}

/// Rebate schedule for market makers
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RebateSchedule {
    /// Base rebate in basis points
    pub base_rebate_bps: f64,
    /// Volume tiers for additional rebates
    pub volume_tiers: Vec<VolumeTier>,
    /// Performance bonuses
    pub performance_bonuses: Vec<PerformanceBonus>,
}

impl RebateSchedule {
    pub fn for_tier(tier: MMTier) -> Self {
        Self {
            base_rebate_bps: tier.base_rebate_bps(),
            volume_tiers: vec![
                VolumeTier {
                    threshold: 100_000,
                    additional_bps: 2.0,
                },
                VolumeTier {
                    threshold: 500_000,
                    additional_bps: 5.0,
                },
                VolumeTier {
                    threshold: 1_000_000,
                    additional_bps: 8.0,
                },
            ],
            performance_bonuses: vec![
                PerformanceBonus {
                    metric: PerformanceMetric::SpreadTightness,
                    threshold: 90.0,
                    bonus_bps: 3.0,
                },
                PerformanceBonus {
                    metric: PerformanceMetric::QuotePresence,
                    threshold: 95.0,
                    bonus_bps: 2.0,
                },
            ],
        }
    }

    /// Calculate total rebate based on volume and performance
    pub fn calculate_rebate(&self, volume: u64, metrics: &MMMetrics) -> f64 {
        let mut total = self.base_rebate_bps;

        // Add volume tier bonus
        for tier in &self.volume_tiers {
            if volume >= tier.threshold {
                total = total.max(self.base_rebate_bps + tier.additional_bps);
            }
        }

        // Add performance bonuses
        for bonus in &self.performance_bonuses {
            let value = match bonus.metric {
                PerformanceMetric::SpreadTightness => metrics.spread_tightness_pct,
                PerformanceMetric::QuotePresence => metrics.quote_presence_pct,
                PerformanceMetric::FillRate => metrics.fill_rate_pct,
            };
            if value >= bonus.threshold {
                total += bonus.bonus_bps;
            }
        }

        total
    }
}

/// Volume tier for rebates
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VolumeTier {
    pub threshold: u64,
    pub additional_bps: f64,
}

/// Performance bonus
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerformanceBonus {
    pub metric: PerformanceMetric,
    pub threshold: f64,
    pub bonus_bps: f64,
}

/// Performance metrics
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PerformanceMetric {
    SpreadTightness,
    QuotePresence,
    FillRate,
}

/// Market maker performance metrics
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MMMetrics {
    /// Percentage of time at tightest spread
    pub spread_tightness_pct: f64,
    /// Percentage of time with active quotes
    pub quote_presence_pct: f64,
    /// Percentage of quotes that resulted in fills
    pub fill_rate_pct: f64,
    /// Total volume provided
    pub total_volume: u64,
    /// Number of quotes submitted
    pub quotes_submitted: u64,
    /// Number of trades executed
    pub trades_executed: u64,
    /// Average spread offered
    pub avg_spread_pct: f64,
    /// Time period for metrics
    pub period_start: DateTime<Utc>,
    pub period_end: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_interval_range() {
        let range = IntervalRange::new(25, 50);
        assert_eq!(range.midpoint(), 37.5);
        assert_eq!(range.width(), 25);
    }

    #[test]
    fn test_quote_spread() {
        let quote = Quote {
            quote_id: "q1".to_string(),
            quote_target: QuoteTarget::Interval(IntervalRange::new(0, 25)),
            bid_price: Some(0.45),
            bid_quantity: Some(100),
            ask_price: Some(0.55),
            ask_quantity: Some(100),
        };

        // Use approximate comparison for floating point
        let spread = quote.spread().unwrap();
        assert!(
            (spread - 0.1).abs() < 0.0001,
            "Expected spread ~0.1, got {}",
            spread
        );
        let mid = quote.mid_price().unwrap();
        assert!((mid - 0.5).abs() < 0.0001, "Expected mid ~0.5, got {}", mid);
        assert!(quote.is_two_sided());
    }

    #[test]
    fn test_inventory_limits() {
        let mut inventory = InventoryState::new();
        inventory
            .interval_positions
            .insert(IntervalRange::new(0, 25), 500);
        inventory
            .interval_positions
            .insert(IntervalRange::new(25, 50), -300);
        inventory.total_notional = 50000.0;
        inventory.net_delta = 10000.0;

        let limits = InventoryLimits::default();
        assert!(inventory.within_limits(&limits));

        // Exceed limits
        inventory.total_notional = 2_000_000.0;
        assert!(!inventory.within_limits(&limits));
    }

    #[test]
    fn test_rebate_calculation() {
        let schedule = RebateSchedule::for_tier(MMTier::Primary);
        let metrics = MMMetrics {
            spread_tightness_pct: 92.0, // Above 90% threshold
            quote_presence_pct: 96.0,   // Above 95% threshold
            fill_rate_pct: 50.0,
            ..Default::default()
        };

        let rebate = schedule.calculate_rebate(600_000, &metrics);
        // Base: 20 + Volume (500k tier): 5 + Spread bonus: 3 + Presence bonus: 2 = 30 bps
        assert!(rebate >= 30.0);
    }

    #[test]
    fn test_mm_tier_requirements() {
        assert_eq!(MMTier::Primary.base_rebate_bps(), 20.0);
        assert_eq!(MMTier::Primary.required_presence_pct(), 80.0);
        assert_eq!(MMTier::Supplemental.base_rebate_bps(), 10.0);
    }
}
