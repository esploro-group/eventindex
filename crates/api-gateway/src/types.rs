//! Terminal API types for CFO/CRO dashboard
//!
//! Provides data structures for:
//! - Portfolio views and position tracking
//! - CRR (Calendar-Risk Reduction) metrics
//! - Routing controls
//! - Real-time updates

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// User role for access control
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UserRole {
    /// Chief Financial Officer - full portfolio access
    CFO,
    /// Chief Risk Officer - full compliance and risk access
    CRO,
    /// Treasury team member
    Treasury,
    /// FP&A analyst
    FPAnalyst,
    /// Compliance officer
    Compliance,
    /// Read-only observer
    Observer,
}

impl UserRole {
    pub fn can_trade(&self) -> bool {
        matches!(self, UserRole::CFO | UserRole::Treasury)
    }

    pub fn can_modify_routing(&self) -> bool {
        matches!(self, UserRole::CFO | UserRole::CRO)
    }

    pub fn can_view_compliance(&self) -> bool {
        matches!(self, UserRole::CFO | UserRole::CRO | UserRole::Compliance)
    }
}

/// Authenticated user session
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserSession {
    pub session_id: Uuid,
    pub user_id: String,
    pub hedger_id: String,
    pub role: UserRole,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

/// Portfolio view for terminal display
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortfolioView {
    /// Hedger identifier
    pub hedger_id: String,
    /// Portfolio name/description
    pub name: String,
    /// All surface positions
    pub surfaces: Vec<SurfacePosition>,
    /// Unhedged risk exposures
    pub unhedged_exposures: Vec<UnhedgedExposure>,
    /// CRR dashboard metrics
    pub crr_metrics: CRRDashboard,
    /// Routing control settings
    pub routing_controls: RoutingControls,
    /// Last update timestamp
    pub last_updated: DateTime<Utc>,
}

/// Position in a specific surface
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfacePosition {
    /// Surface identifier
    pub surface_id: String,
    /// Surface name
    pub surface_name: String,
    /// Surface category
    pub category: SurfaceCategory,
    /// Net position (positive = long, negative = short)
    pub net_position: i64,
    /// Notional value
    pub notional_value: f64,
    /// Average entry price
    pub average_price: f64,
    /// Current market price
    pub current_price: f64,
    /// Unrealized P&L
    pub unrealized_pnl: f64,
    /// Realized P&L
    pub realized_pnl: f64,
    /// Hedged exposure percentage
    pub hedge_ratio: f64,
    /// Position status
    pub status: PositionStatus,
    /// Expected resolution date
    pub expected_resolution: Option<DateTime<Utc>>,
}

/// Surface category for grouping
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SurfaceCategory {
    Regulatory,
    Macro,
    Infrastructure,
    Commodity,
    Corporate,
    Technology,
}

impl SurfaceCategory {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Regulatory => "Regulatory",
            Self::Macro => "Macro",
            Self::Infrastructure => "Infrastructure",
            Self::Commodity => "Commodity",
            Self::Corporate => "Corporate",
            Self::Technology => "Technology",
        }
    }
}

/// Position status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PositionStatus {
    /// Position is active and trading
    Active,
    /// Surface is awaiting resolution
    PendingResolution,
    /// Position has been resolved and settled
    Settled,
    /// Position is suspended
    Suspended,
}

/// Unhedged exposure requiring attention
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnhedgedExposure {
    /// Exposure identifier
    pub exposure_id: String,
    /// Description of the exposure
    pub description: String,
    /// Risk category
    pub category: SurfaceCategory,
    /// Estimated impact if unhedged (in dollars)
    pub estimated_impact: f64,
    /// Probability of occurrence (0-1)
    pub probability: f64,
    /// Expected risk date
    pub risk_date: Option<DateTime<Utc>>,
    /// Recommended hedge surface (if available)
    pub recommended_surface: Option<String>,
    /// Priority level
    pub priority: ExposurePriority,
}

/// Exposure priority for triage
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExposurePriority {
    Critical,
    High,
    Medium,
    Low,
}

/// Calendar-Risk Reduction dashboard metrics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CRRDashboard {
    /// Overall calendar risk reduction percentage
    pub calendar_risk_reduction: f64,
    /// Budget variance protected (dollars)
    pub budget_variance_protected: f64,
    /// Comparison of hedged vs unhedged scenarios
    pub hedged_vs_unhedged: HedgeComparison,
    /// Performance by surface
    pub surface_performance: Vec<SurfaceMetrics>,
    /// Risk timeline (upcoming events)
    pub risk_timeline: Vec<TimelineEvent>,
    /// Historical CRR trend
    pub crr_trend: Vec<CRRDataPoint>,
}

/// Comparison between hedged and unhedged scenarios
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HedgeComparison {
    /// Total exposure if unhedged
    pub unhedged_exposure: f64,
    /// Total exposure with current hedges
    pub hedged_exposure: f64,
    /// Net reduction amount
    pub reduction_amount: f64,
    /// Reduction percentage
    pub reduction_pct: f64,
    /// Cost of hedging
    pub hedge_cost: f64,
    /// Net benefit (reduction - cost)
    pub net_benefit: f64,
}

/// Performance metrics for a surface
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceMetrics {
    /// Surface identifier
    pub surface_id: String,
    /// Surface name
    pub surface_name: String,
    /// Total P&L
    pub total_pnl: f64,
    /// Win rate (percentage of profitable trades)
    pub win_rate: f64,
    /// Number of trades
    pub trade_count: u32,
    /// Average hold time (hours)
    pub avg_hold_time_hours: f64,
    /// Contribution to CRR
    pub crr_contribution: f64,
}

/// Event on the risk timeline
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineEvent {
    /// Event identifier
    pub event_id: String,
    /// Associated surface
    pub surface_id: String,
    /// Event name
    pub name: String,
    /// Expected date
    pub expected_date: DateTime<Utc>,
    /// Event type
    pub event_type: TimelineEventType,
    /// Hedged status
    pub is_hedged: bool,
    /// Estimated impact
    pub estimated_impact: f64,
}

/// Timeline event types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimelineEventType {
    /// Regulatory decision (FDA, EPA, etc.)
    RegulatoryDecision,
    /// Economic data release (CPI, jobs, etc.)
    MacroRelease,
    /// Infrastructure event (outage window, etc.)
    InfrastructureEvent,
    /// Surface resolution/settlement
    SurfaceResolution,
    /// Position expiration
    PositionExpiration,
}

/// Historical CRR data point for trending
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CRRDataPoint {
    pub date: DateTime<Utc>,
    pub crr_value: f64,
    pub hedged_exposure: f64,
    pub total_exposure: f64,
}

/// Routing controls for exposure management
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingControls {
    /// Allow routing to external venues
    pub venue_routing_enabled: bool,
    /// Maximum notional per order
    pub max_order_notional: f64,
    /// Maximum daily notional
    pub max_daily_notional: f64,
    /// Current daily notional used
    pub daily_notional_used: f64,
    /// Auto-hedge settings
    pub auto_hedge_config: AutoHedgeConfig,
    /// Approved venues
    pub approved_venues: Vec<ApprovedVenue>,
}

/// Auto-hedge configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoHedgeConfig {
    /// Auto-hedge enabled
    pub enabled: bool,
    /// Minimum exposure to trigger auto-hedge
    pub trigger_threshold: f64,
    /// Maximum auto-hedge size
    pub max_auto_size: f64,
    /// Surfaces eligible for auto-hedge
    pub eligible_surfaces: Vec<String>,
}

/// Approved venue for routing
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovedVenue {
    pub venue_id: String,
    pub venue_name: String,
    pub venue_type: VenueType,
    pub enabled: bool,
    pub daily_limit: f64,
    pub daily_used: f64,
}

/// Venue type classification
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VenueType {
    /// Designated Contract Market
    DCM,
    /// Swap Execution Facility
    SEF,
    /// Internal matching only
    Internal,
}

/// Order request from terminal
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderRequest {
    /// Surface to trade
    pub surface_id: String,
    /// Buy or sell
    pub side: OrderSide,
    /// Order type
    pub order_type: TerminalOrderType,
    /// Quantity
    pub quantity: u64,
    /// Limit price (for limit orders)
    pub price: Option<f64>,
    /// Time in force
    pub time_in_force: TimeInForce,
    /// Routing preference
    pub routing: RoutingPreference,
}

/// Order side
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderSide {
    Buy,
    Sell,
}

/// Order types available in terminal
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TerminalOrderType {
    Market,
    Limit,
    StopLimit { stop_price: f64 },
}

/// Time in force options
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeInForce {
    /// Good till cancelled
    GTC,
    /// Day order
    Day,
    /// Immediate or cancel
    IOC,
    /// Fill or kill
    FOK,
}

/// Routing preference for orders
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RoutingPreference {
    /// Internal matching only
    InternalOnly,
    /// Best execution across all venues
    BestExecution,
    /// Specific venue
    SpecificVenue { venue_id: String },
}

/// Order response from system
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderResponse {
    pub order_id: Uuid,
    pub status: OrderResponseStatus,
    pub filled_quantity: u64,
    pub average_price: Option<f64>,
    pub message: Option<String>,
    pub timestamp: DateTime<Utc>,
}

/// Order response status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderResponseStatus {
    Accepted,
    Filled,
    PartiallyFilled,
    Rejected,
    Cancelled,
}

/// WebSocket message types
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
#[allow(clippy::large_enum_variant)]
pub enum WebSocketMessage {
    /// Portfolio update
    PortfolioUpdate(PortfolioView),
    /// Position update
    PositionUpdate(SurfacePosition),
    /// CRR metrics update
    CRRUpdate(CRRDashboard),
    /// Market data update
    MarketDataUpdate(MarketDataSnapshot),
    /// Order status update
    OrderUpdate(OrderResponse),
    /// Alert notification
    Alert(AlertMessage),
    /// Heartbeat
    Heartbeat { timestamp: DateTime<Utc> },
}

/// Market data snapshot for a surface
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketDataSnapshot {
    pub surface_id: String,
    pub best_bid: Option<f64>,
    pub best_ask: Option<f64>,
    pub last_price: Option<f64>,
    pub volume_24h: u64,
    pub implied_probability: Option<f64>,
    pub timestamp: DateTime<Utc>,
}

/// Alert message for notifications
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertMessage {
    pub alert_id: Uuid,
    pub severity: AlertSeverity,
    pub title: String,
    pub message: String,
    pub surface_id: Option<String>,
    pub timestamp: DateTime<Utc>,
}

/// Alert severity levels
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlertSeverity {
    Info,
    Warning,
    Error,
    Critical,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_user_role_permissions() {
        assert!(UserRole::CFO.can_trade());
        assert!(UserRole::Treasury.can_trade());
        assert!(!UserRole::Observer.can_trade());

        assert!(UserRole::CFO.can_modify_routing());
        assert!(UserRole::CRO.can_modify_routing());
        assert!(!UserRole::FPAnalyst.can_modify_routing());

        assert!(UserRole::Compliance.can_view_compliance());
        assert!(!UserRole::Treasury.can_view_compliance());
    }

    #[test]
    fn test_hedge_comparison() {
        let comparison = HedgeComparison {
            unhedged_exposure: 1_000_000.0,
            hedged_exposure: 300_000.0,
            reduction_amount: 700_000.0,
            reduction_pct: 70.0,
            hedge_cost: 50_000.0,
            net_benefit: 650_000.0,
        };

        assert_eq!(comparison.reduction_pct, 70.0);
        assert_eq!(comparison.net_benefit, 650_000.0);
    }

    #[test]
    fn test_websocket_message_serialization() {
        let msg = WebSocketMessage::Heartbeat {
            timestamp: Utc::now(),
        };
        let json = serde_json::to_string(&msg).unwrap();
        assert!(json.contains("Heartbeat"));
    }
}
