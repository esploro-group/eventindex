use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Message envelope for all inter-module communication
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Envelope<T> {
    /// Unique message ID
    pub id: Uuid,
    /// Timestamp when message was created
    pub timestamp: DateTime<Utc>,
    /// Source module/component
    pub source: String,
    /// Correlation ID for request/response tracking
    pub correlation_id: Option<Uuid>,
    /// Message payload
    pub payload: T,
}

impl<T: Serialize> Envelope<T> {
    pub fn new(source: impl Into<String>, payload: T) -> Self {
        Self {
            id: Uuid::new_v4(),
            timestamp: Utc::now(),
            source: source.into(),
            correlation_id: None,
            payload,
        }
    }

    pub fn with_correlation(mut self, correlation_id: Uuid) -> Self {
        self.correlation_id = Some(correlation_id);
        self
    }

    pub fn reply_to(request_id: Uuid, source: impl Into<String>, payload: T) -> Self {
        Self {
            id: Uuid::new_v4(),
            timestamp: Utc::now(),
            source: source.into(),
            correlation_id: Some(request_id),
            payload,
        }
    }
}

/// Control plane messages (Req/Rep pattern)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ControlMessage {
    // Order lifecycle
    OrderRequest(OrderRequest),
    OrderResponse(OrderResponse),
    OrderCancel(OrderCancelRequest),
    OrderCancelResponse(OrderCancelResponse),

    // Compliance
    ComplianceCheck(ComplianceCheckRequest),
    ComplianceCheckResponse(ComplianceCheckResponse),
    PolicyUpdate(PolicyUpdateRequest),
    PolicyUpdateResponse(PolicyUpdateResponse),

    // System
    HealthCheck(HealthCheckRequest),
    HealthCheckResponse(HealthCheckResponse),
    ModuleRegistration(ModuleRegistrationRequest),
    ModuleRegistrationResponse(ModuleRegistrationResponse),

    // Snapshot
    SnapshotRequest(SnapshotRequest),
    SnapshotResponse(SnapshotResponse),
}

/// Market data messages (Pub/Sub pattern)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MarketDataMessage {
    /// Trade execution notification
    Trade(TradeMessage),
    /// Quote/price update
    Quote(QuoteMessage),
    /// Order book update
    OrderBookUpdate(OrderBookUpdateMessage),
    /// Settlement notification
    Settlement(SettlementMessage),
    /// Position update
    PositionUpdate(PositionUpdateMessage),
}

// ============== Order Messages ==============

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderRequest {
    pub surface_id: String,
    pub hedger_id: String,
    pub side: OrderSide,
    pub order_type: OrderTypeRequest,
    pub quantity: u64,
    pub price: Option<u64>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum OrderSide {
    Buy,
    Sell,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum OrderTypeRequest {
    Market,
    Limit,
    IntervalClaim {
        lower_bound_cents: i64,
        upper_bound_cents: i64,
    },
    EdgeStrike {
        threshold_cents: i64,
        direction: StrikeDirection,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum StrikeDirection {
    Above,
    Below,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderResponse {
    pub order_id: Option<Uuid>,
    pub status: OrderResponseStatus,
    pub message: String,
    pub filled_quantity: u64,
    pub remaining_quantity: u64,
    pub trades: Vec<TradeInfo>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum OrderResponseStatus {
    Accepted,
    Rejected,
    PartiallyFilled,
    Filled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeInfo {
    pub trade_id: Uuid,
    pub price: u64,
    pub quantity: u64,
    pub counterparty: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderCancelRequest {
    pub order_id: Uuid,
    pub hedger_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderCancelResponse {
    pub success: bool,
    pub message: String,
}

// ============== Compliance Messages ==============

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComplianceCheckRequest {
    pub hedger_id: String,
    pub surface_id: String,
    pub action: ComplianceAction,
    pub quantity: u64,
    pub price: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ComplianceAction {
    PlaceOrder,
    CancelOrder,
    ModifyOrder,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComplianceCheckResponse {
    pub allowed: bool,
    pub violations: Vec<String>,
    pub warnings: Vec<String>,
    pub required_attestations: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyUpdateRequest {
    pub policy_version: u32,
    pub policy_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyUpdateResponse {
    pub success: bool,
    pub message: String,
}

// ============== System Messages ==============

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthCheckRequest {
    pub include_details: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthCheckResponse {
    pub module_name: String,
    pub healthy: bool,
    pub message: String,
    pub details: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleRegistrationRequest {
    pub module_name: String,
    pub module_type: ModuleType,
    pub address: String,
    pub capabilities: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ModuleType {
    MarketEngine,
    ComplianceRouter,
    Oracle,
    DataEngine,
    ApiGateway,
    Audit,
    Reporting,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleRegistrationResponse {
    pub success: bool,
    pub assigned_id: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotRequest {
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotResponse {
    pub success: bool,
    pub snapshot_id: Option<String>,
    pub sequence_number: u64,
    pub message: String,
}

// ============== Market Data Messages ==============

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeMessage {
    pub trade_id: Uuid,
    pub surface_id: String,
    pub price: u64,
    pub quantity: u64,
    pub buyer_id: String,
    pub seller_id: String,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuoteMessage {
    pub surface_id: String,
    pub market_key: String,
    pub best_bid: Option<PriceLevel>,
    pub best_ask: Option<PriceLevel>,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriceLevel {
    pub price: u64,
    pub quantity: u64,
    pub order_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderBookUpdateMessage {
    pub surface_id: String,
    pub market_key: String,
    pub update_type: OrderBookUpdateType,
    pub side: OrderSide,
    pub price: u64,
    pub quantity: u64,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum OrderBookUpdateType {
    Add,
    Remove,
    Modify,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettlementMessage {
    pub surface_id: String,
    pub settlement_value: i64,
    pub oracle_source: String,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionUpdateMessage {
    pub hedger_id: String,
    pub surface_id: String,
    pub position_type: String,
    pub quantity: i64,
    pub average_price: i64,
    pub unrealized_pnl: i64,
    pub timestamp: DateTime<Utc>,
}

// ============== Channel Topics ==============

/// Pub/Sub topics for market data channels
pub mod topics {
    /// All trades across all surfaces
    pub const TRADES_ALL: &str = "market.trades.*";
    /// Trades for a specific surface (use format!("market.trades.{}", surface_id))
    pub const TRADES_SURFACE: &str = "market.trades.{}";

    /// All quotes across all surfaces
    pub const QUOTES_ALL: &str = "market.quotes.*";
    /// Quotes for a specific surface
    pub const QUOTES_SURFACE: &str = "market.quotes.{}";

    /// Order book updates
    pub const ORDERBOOK_ALL: &str = "market.orderbook.*";
    pub const ORDERBOOK_SURFACE: &str = "market.orderbook.{}";

    /// Settlement notifications
    pub const SETTLEMENTS: &str = "market.settlements";

    /// Position updates
    pub const POSITIONS_ALL: &str = "positions.*";
    pub const POSITIONS_HEDGER: &str = "positions.{}";

    /// System events
    pub const SYSTEM_HEALTH: &str = "system.health";
    pub const SYSTEM_MODULES: &str = "system.modules";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_envelope_creation() {
        let payload = OrderRequest {
            surface_id: "TEST-SURFACE".to_string(),
            hedger_id: "hedger-1".to_string(),
            side: OrderSide::Buy,
            order_type: OrderTypeRequest::Limit,
            quantity: 100,
            price: Some(5000),
        };

        let envelope = Envelope::new("market-engine", payload);
        assert!(!envelope.id.is_nil());
        assert_eq!(envelope.source, "market-engine");
        assert!(envelope.correlation_id.is_none());
    }

    #[test]
    fn test_envelope_reply() {
        let request_id = Uuid::new_v4();
        let response = OrderResponse {
            order_id: Some(Uuid::new_v4()),
            status: OrderResponseStatus::Accepted,
            message: "Order accepted".to_string(),
            filled_quantity: 0,
            remaining_quantity: 100,
            trades: vec![],
        };

        let envelope = Envelope::reply_to(request_id, "market-engine", response);
        assert_eq!(envelope.correlation_id, Some(request_id));
    }

    #[test]
    fn test_control_message_serialization() {
        let msg = ControlMessage::HealthCheck(HealthCheckRequest {
            include_details: true,
        });

        let bytes = bincode::serialize(&msg).unwrap();
        let decoded: ControlMessage = bincode::deserialize(&bytes).unwrap();

        match decoded {
            ControlMessage::HealthCheck(req) => {
                assert!(req.include_details);
            }
            _ => panic!("Wrong message type"),
        }
    }

    #[test]
    fn test_market_data_serialization() {
        let msg = MarketDataMessage::Trade(TradeMessage {
            trade_id: Uuid::new_v4(),
            surface_id: "TEST".to_string(),
            price: 5000,
            quantity: 10,
            buyer_id: "buyer".to_string(),
            seller_id: "seller".to_string(),
            timestamp: Utc::now(),
        });

        let bytes = bincode::serialize(&msg).unwrap();
        let decoded: MarketDataMessage = bincode::deserialize(&bytes).unwrap();

        match decoded {
            MarketDataMessage::Trade(trade) => {
                assert_eq!(trade.surface_id, "TEST");
                assert_eq!(trade.price, 5000);
            }
            _ => panic!("Wrong message type"),
        }
    }
}
