use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// Core identifiers
pub type SurfaceId = String;
pub type OrderId = Uuid;
pub type HedgerId = String;
pub type FeedId = String;
pub type PolicyNodeId = String;

// Order types and structures
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Order {
    pub id: OrderId,
    pub surface_id: SurfaceId,
    pub hedger_id: HedgerId,
    pub side: OrderSide,
    pub order_type: OrderType,
    pub quantity: u64,
    pub price: Option<u64>, // None for market orders, Some(price) for limit
    pub timestamp: DateTime<Utc>,
    pub status: OrderStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum OrderSide {
    Buy,
    Sell,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum OrderType {
    IntervalClaim { range: IntervalRange },
    EdgeStrike { strike: EdgeStrike },
    Market,
    Limit,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct IntervalRange {
    pub lower_bound: f64,
    pub upper_bound: f64,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EdgeStrike {
    pub threshold: f64,
    pub direction: StrikeDirection,
    pub description: String,
}

#[derive(Debug, Clone, Copy, Hash, Eq, PartialEq, Serialize, Deserialize)]
pub enum StrikeDirection {
    Above, // Price goes above threshold
    Below, // Price goes below threshold
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum OrderStatus {
    Pending,
    PartiallyFilled { filled_quantity: u64 },
    Filled,
    Cancelled,
    Rejected { reason: String },
}

// Trade execution
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Trade {
    pub id: Uuid,
    pub surface_id: SurfaceId,
    pub buyer_order_id: OrderId,
    pub seller_order_id: OrderId,
    pub price: u64,
    pub quantity: u64,
    pub timestamp: DateTime<Utc>,
}

// Surface definition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Surface {
    pub id: SurfaceId,
    pub name: String,
    pub description: String,
    pub surface_type: SurfaceType,
    pub interval_ranges: Vec<IntervalRange>,
    pub edge_strikes: Vec<EdgeStrike>,
    pub resolution_standard: ResolutionStandard,
    pub status: SurfaceStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SurfaceType {
    MacroPrint { category: String },
    Regulatory { agency: String },
    Infrastructure { sector: String },
    Weather { region: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolutionStandard {
    pub data_sources: Vec<DataSource>,
    pub primary_source: String,
    pub fallback_sources: Vec<String>,
    pub resolution_deadline: DateTime<Utc>,
    pub dispute_window_hours: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataSource {
    pub name: String,
    pub source_type: DataSourceType,
    pub reliability_score: f64,
    pub endpoint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DataSourceType {
    GovAPI,
    Newswire,
    FirstParty,
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SurfaceStatus {
    Proposed,
    EQCReview,
    Approved,
    Listed,
    Suspended,
    Expired,
}

// Position tracking
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    pub hedger_id: HedgerId,
    pub surface_id: SurfaceId,
    pub position_type: PositionType,
    pub quantity: i64, // Positive for long, negative for short
    pub average_price: f64,
    pub unrealized_pnl: f64,
    pub last_updated: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PositionType {
    IntervalClaim { range: IntervalRange },
    EdgeStrike { strike: EdgeStrike },
}

// Hedger information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hedger {
    pub id: HedgerId,
    pub name: String,
    pub hedger_type: HedgerType,
    pub jurisdiction: String,
    pub tier: HedgerTier,
    pub compliance_status: ComplianceStatus,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum HedgerType {
    Enterprise,
    MarketMaker,
    Institution,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum HedgerTier {
    Tier1, // Bona fide hedgers
    Tier2, // Liquidity providers
    Tier3, // Read-only observers
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ComplianceStatus {
    Approved,
    Pending,
    Suspended,
    Rejected,
}

// Portfolio and risk metrics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Portfolio {
    pub hedger_id: HedgerId,
    pub positions: Vec<Position>,
    pub total_notional: f64,
    pub unrealized_pnl: f64,
    pub calendar_risk_reduction: f64, // CRR metric
    pub last_updated: DateTime<Utc>,
}

// Market data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Quote {
    pub surface_id: SurfaceId,
    pub position_type: PositionType,
    pub bid_price: Option<u64>,
    pub bid_quantity: Option<u64>,
    pub ask_price: Option<u64>,
    pub ask_quantity: Option<u64>,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketData {
    pub surface_id: SurfaceId,
    pub quotes: Vec<Quote>,
    pub last_trade: Option<Trade>,
    pub volume_24h: u64,
    pub timestamp: DateTime<Utc>,
}
