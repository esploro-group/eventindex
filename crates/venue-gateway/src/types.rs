//! Venue Gateway Types
//!
//! Core data structures for venue connectivity, order routing, and market data.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

/// Venue identifier
pub type VenueId = String;

/// Surface identifier
pub type SurfaceId = String;

/// Venue instrument identifier
pub type VenueInstrumentId = String;

/// Order identifier
pub type OrderId = Uuid;

/// Trade identifier
pub type TradeId = Uuid;

/// Hedger identifier
pub type HedgerId = String;

/// Venue gateway configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VenueGateway {
    /// Unique venue identifier
    pub venue_id: VenueId,
    /// Venue display name
    pub name: String,
    /// Venue type (DCM, SEF, etc.)
    pub venue_type: VenueType,
    /// Connectivity configuration
    pub connectivity: VenueConnectivity,
    /// Surface to venue instrument mappings
    pub surface_mappings: HashMap<SurfaceId, VenueInstrumentId>,
    /// Order routing rules
    pub routing_rules: RoutingRules,
    /// Reporting configuration
    pub reporting_hooks: ReportingHooks,
    /// Gateway status
    pub status: GatewayStatus,
    /// Created timestamp
    pub created_at: DateTime<Utc>,
    /// Last updated timestamp
    pub updated_at: DateTime<Utc>,
}

/// Venue types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VenueType {
    /// Designated Contract Market
    DCM,
    /// Swap Execution Facility
    SEF,
    /// Alternative Trading System
    ATS,
    /// Exchange
    Exchange,
    /// OTC
    OTC,
    /// Internal crossing
    Internal,
}

/// Venue connectivity configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum VenueConnectivity {
    /// FIX protocol connectivity
    FIX(FIXConfig),
    /// REST API connectivity
    REST(RESTConfig),
    /// WebSocket connectivity
    WebSocket(WebSocketConfig),
    /// Proprietary protocol
    Proprietary(ProprietaryConfig),
}

/// FIX protocol configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FIXConfig {
    /// FIX version (4.2, 4.4, 5.0, etc.)
    pub version: FIXVersion,
    /// Session configuration
    pub session: FIXSession,
    /// Connection settings
    pub connection: ConnectionSettings,
    /// Message customizations
    pub customizations: Vec<FIXCustomization>,
    /// Heartbeat interval (seconds)
    pub heartbeat_interval: u32,
    /// Enable SSL/TLS
    pub use_ssl: bool,
}

/// FIX protocol versions
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FIXVersion {
    FIX42,
    FIX44,
    FIX50,
    FIX50SP1,
    FIX50SP2,
    FIXT11,
}

/// FIX session configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FIXSession {
    /// Sender CompID
    pub sender_comp_id: String,
    /// Target CompID
    pub target_comp_id: String,
    /// Sender SubID (optional)
    pub sender_sub_id: Option<String>,
    /// Target SubID (optional)
    pub target_sub_id: Option<String>,
    /// Session qualifier
    pub session_qualifier: Option<String>,
    /// Start time (HH:MM:SS)
    pub start_time: String,
    /// End time (HH:MM:SS)
    pub end_time: String,
    /// Timezone
    pub timezone: String,
}

/// Connection settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionSettings {
    /// Primary host
    pub host: String,
    /// Primary port
    pub port: u16,
    /// Backup host (optional)
    pub backup_host: Option<String>,
    /// Backup port (optional)
    pub backup_port: Option<u16>,
    /// Connection timeout (ms)
    pub connect_timeout_ms: u32,
    /// Socket timeout (ms)
    pub socket_timeout_ms: u32,
    /// Reconnect attempts
    pub reconnect_attempts: u32,
    /// Reconnect delay (ms)
    pub reconnect_delay_ms: u32,
}

/// FIX message customization
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FIXCustomization {
    /// Message type
    pub msg_type: String,
    /// Field customizations
    pub fields: HashMap<u32, FieldCustomization>,
}

/// Field customization
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FieldCustomization {
    /// Field name
    pub name: String,
    /// Required
    pub required: bool,
    /// Default value
    pub default_value: Option<String>,
    /// Value mapping
    pub value_mapping: Option<HashMap<String, String>>,
}

/// REST API configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RESTConfig {
    /// Base URL
    pub base_url: String,
    /// Authentication configuration
    pub auth: AuthConfig,
    /// Rate limits
    pub rate_limits: RateLimits,
    /// Request timeout (ms)
    pub timeout_ms: u32,
    /// Retry configuration
    pub retry: RetryConfig,
}

/// WebSocket configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebSocketConfig {
    /// WebSocket endpoint URL
    pub endpoint: String,
    /// Authentication configuration
    pub auth: AuthConfig,
    /// Ping interval (seconds)
    pub ping_interval: u32,
    /// Reconnect configuration
    pub reconnect: ReconnectConfig,
    /// Subscription topics
    pub subscriptions: Vec<String>,
}

/// Proprietary protocol configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProprietaryConfig {
    /// Protocol name
    pub protocol_name: String,
    /// Connection settings
    pub connection: ConnectionSettings,
    /// Custom configuration as JSON
    pub custom_config: serde_json::Value,
}

/// Authentication configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AuthConfig {
    /// No authentication
    None,
    /// API key authentication
    ApiKey { key: String, header_name: String },
    /// Basic authentication
    Basic { username: String, password: String },
    /// OAuth2 authentication
    OAuth2 {
        client_id: String,
        client_secret: String,
        token_url: String,
        scopes: Vec<String>,
    },
    /// JWT authentication
    JWT { token: String },
    /// Certificate authentication
    Certificate {
        cert_path: String,
        key_path: String,
        ca_path: Option<String>,
    },
}

/// Rate limiting configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RateLimits {
    /// Requests per second
    pub requests_per_second: u32,
    /// Requests per minute
    pub requests_per_minute: u32,
    /// Burst limit
    pub burst_limit: u32,
}

/// Retry configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetryConfig {
    /// Maximum retries
    pub max_retries: u32,
    /// Initial backoff (ms)
    pub initial_backoff_ms: u32,
    /// Maximum backoff (ms)
    pub max_backoff_ms: u32,
    /// Backoff multiplier
    pub backoff_multiplier: f64,
}

/// Reconnect configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconnectConfig {
    /// Enable auto-reconnect
    pub enabled: bool,
    /// Maximum attempts
    pub max_attempts: u32,
    /// Delay between attempts (ms)
    pub delay_ms: u32,
}

/// Order routing rules
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingRules {
    /// Default venue for unspecified surfaces
    pub default_venue: Option<VenueId>,
    /// Surface-specific routing
    pub surface_routes: HashMap<SurfaceId, Vec<VenueRoute>>,
    /// Smart order routing enabled
    pub smart_routing: bool,
    /// Routing algorithm
    pub algorithm: RoutingAlgorithm,
    /// Pre-trade compliance checks
    pub compliance_checks: Vec<ComplianceCheck>,
}

/// Venue route configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VenueRoute {
    /// Target venue
    pub venue_id: VenueId,
    /// Priority (lower = higher priority)
    pub priority: u32,
    /// Route weight for load balancing
    pub weight: f64,
    /// Conditions for this route
    pub conditions: Vec<RouteCondition>,
}

/// Route condition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RouteCondition {
    /// Order size threshold
    MinOrderSize(u64),
    MaxOrderSize(u64),
    /// Time-based routing
    TimeWindow {
        start: String,
        end: String,
    },
    /// Order type
    OrderType(VenueOrderType),
    /// Hedger whitelist/blacklist
    HedgerWhitelist(Vec<HedgerId>),
    HedgerBlacklist(Vec<HedgerId>),
}

/// Routing algorithm
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoutingAlgorithm {
    /// Priority-based routing
    Priority,
    /// Round-robin
    RoundRobin,
    /// Weighted random
    WeightedRandom,
    /// Best price
    BestPrice,
    /// Lowest latency
    LowestLatency,
    /// Custom
    Custom,
}

/// Pre-trade compliance check
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComplianceCheck {
    /// Check name
    pub name: String,
    /// Check type
    pub check_type: ComplianceCheckType,
    /// Failure action
    pub on_failure: ComplianceAction,
}

/// Compliance check types
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ComplianceCheckType {
    /// Position limit check
    PositionLimit { max_position: u64 },
    /// Order size limit
    OrderSizeLimit { max_size: u64 },
    /// Notional limit
    NotionalLimit { max_notional: f64 },
    /// Rate limit
    RateLimit { max_orders_per_minute: u32 },
    /// Jurisdiction check
    JurisdictionCheck { allowed: Vec<String> },
    /// MNPI attestation
    MNPIAttestation,
    /// Custom WASM policy
    CustomPolicy { policy_id: String },
}

/// Compliance failure action
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComplianceAction {
    /// Reject the order
    Reject,
    /// Hold for review
    HoldForReview,
    /// Log and continue
    LogAndContinue,
    /// Alert and continue
    AlertAndContinue,
}

/// Reporting hooks configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportingHooks {
    /// Enable trade reporting
    pub trade_reporting: bool,
    /// Enable position reporting
    pub position_reporting: bool,
    /// Reporting destinations
    pub destinations: Vec<ReportingDestination>,
    /// Reporting schedule
    pub schedule: ReportingSchedule,
}

/// Reporting destination
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportingDestination {
    /// Destination name
    pub name: String,
    /// Destination type
    pub destination_type: ReportingDestinationType,
    /// Configuration
    pub config: serde_json::Value,
}

/// Reporting destination types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReportingDestinationType {
    /// CFTC reporting
    CFTC,
    /// SDR (Swap Data Repository)
    SDR,
    /// Internal audit
    InternalAudit,
    /// Webhook
    Webhook,
    /// S3 bucket
    S3,
}

/// Reporting schedule
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ReportingSchedule {
    /// Real-time reporting
    RealTime,
    /// Batch reporting
    Batch { interval_minutes: u32 },
    /// End of day
    EndOfDay { time: String, timezone: String },
    /// Custom schedule
    Custom { cron_expression: String },
}

/// Gateway status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GatewayStatus {
    /// Gateway is active and connected
    Connected,
    /// Gateway is connecting
    Connecting,
    /// Gateway is disconnected
    Disconnected,
    /// Gateway is in error state
    Error,
    /// Gateway is disabled
    Disabled,
    /// Gateway is in maintenance
    Maintenance,
}

/// Order submitted to venue
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VenueOrder {
    /// Internal order ID
    pub order_id: OrderId,
    /// Venue order ID (assigned by venue)
    pub venue_order_id: Option<String>,
    /// Target venue
    pub venue_id: VenueId,
    /// Surface ID
    pub surface_id: SurfaceId,
    /// Venue instrument ID
    pub venue_instrument_id: VenueInstrumentId,
    /// Hedger ID
    pub hedger_id: HedgerId,
    /// Order side
    pub side: OrderSide,
    /// Order type
    pub order_type: VenueOrderType,
    /// Quantity
    pub quantity: u64,
    /// Price (for limit orders)
    pub price: Option<f64>,
    /// Time in force
    pub time_in_force: TimeInForce,
    /// Order status
    pub status: OrderStatus,
    /// Filled quantity
    pub filled_quantity: u64,
    /// Average fill price
    pub avg_fill_price: Option<f64>,
    /// Created timestamp
    pub created_at: DateTime<Utc>,
    /// Last updated timestamp
    pub updated_at: DateTime<Utc>,
    /// Venue timestamps
    pub venue_timestamps: VenueTimestamps,
}

/// Order side
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderSide {
    Buy,
    Sell,
}

/// Venue order types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VenueOrderType {
    /// Market order
    Market,
    /// Limit order
    Limit,
    /// Stop order
    Stop,
    /// Stop limit order
    StopLimit,
    /// Iceberg order
    Iceberg,
    /// Pegged order
    Pegged,
}

/// Time in force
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
    /// Good till date
    GTD { expiry: DateTime<Utc> },
    /// At the open
    AtOpen,
    /// At the close
    AtClose,
}

/// Order status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderStatus {
    /// Order is pending submission
    Pending,
    /// Order submitted to venue
    Submitted,
    /// Order acknowledged by venue
    Acknowledged,
    /// Order partially filled
    PartiallyFilled,
    /// Order fully filled
    Filled,
    /// Order cancelled
    Cancelled,
    /// Order rejected
    Rejected,
    /// Order expired
    Expired,
    /// Order suspended
    Suspended,
}

/// Venue timestamps
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VenueTimestamps {
    /// Sent to venue
    pub sent_at: Option<DateTime<Utc>>,
    /// Acknowledged by venue
    pub ack_at: Option<DateTime<Utc>>,
    /// First fill
    pub first_fill_at: Option<DateTime<Utc>>,
    /// Last fill
    pub last_fill_at: Option<DateTime<Utc>>,
    /// Terminal state (filled/cancelled/rejected)
    pub terminal_at: Option<DateTime<Utc>>,
}

/// Trade execution
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VenueTrade {
    /// Trade ID
    pub trade_id: TradeId,
    /// Venue trade ID
    pub venue_trade_id: String,
    /// Order ID
    pub order_id: OrderId,
    /// Venue ID
    pub venue_id: VenueId,
    /// Surface ID
    pub surface_id: SurfaceId,
    /// Hedger ID
    pub hedger_id: HedgerId,
    /// Trade side
    pub side: OrderSide,
    /// Executed quantity
    pub quantity: u64,
    /// Execution price
    pub price: f64,
    /// Execution timestamp
    pub executed_at: DateTime<Utc>,
    /// Venue execution timestamp
    pub venue_executed_at: DateTime<Utc>,
    /// Settlement status
    pub settlement_status: SettlementStatus,
    /// Fees
    pub fees: TradeFees,
}

/// Settlement status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SettlementStatus {
    /// Pending settlement
    Pending,
    /// Settling
    Settling,
    /// Settled
    Settled,
    /// Failed
    Failed,
}

/// Trade fees
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeFees {
    /// Venue fee
    pub venue_fee: f64,
    /// Clearing fee
    pub clearing_fee: f64,
    /// Exchange fee
    pub exchange_fee: f64,
    /// Regulatory fee
    pub regulatory_fee: f64,
    /// Total fees
    pub total: f64,
    /// Fee currency
    pub currency: String,
}

/// Market data quote
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketDataQuote {
    /// Venue ID
    pub venue_id: VenueId,
    /// Surface ID
    pub surface_id: SurfaceId,
    /// Venue instrument ID
    pub venue_instrument_id: VenueInstrumentId,
    /// Best bid price
    pub bid_price: Option<f64>,
    /// Best bid size
    pub bid_size: Option<u64>,
    /// Best ask price
    pub ask_price: Option<f64>,
    /// Best ask size
    pub ask_size: Option<u64>,
    /// Last trade price
    pub last_price: Option<f64>,
    /// Last trade size
    pub last_size: Option<u64>,
    /// Daily volume
    pub volume: u64,
    /// Open interest
    pub open_interest: Option<u64>,
    /// Quote timestamp
    pub timestamp: DateTime<Utc>,
    /// Venue timestamp
    pub venue_timestamp: DateTime<Utc>,
}

/// Normalized market data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NormalizedMarketData {
    /// Surface ID
    pub surface_id: SurfaceId,
    /// Aggregated quotes from all venues
    pub quotes: Vec<MarketDataQuote>,
    /// Best bid across venues
    pub best_bid: Option<(f64, u64, VenueId)>,
    /// Best ask across venues
    pub best_ask: Option<(f64, u64, VenueId)>,
    /// Implied probability (mid price)
    pub implied_probability: Option<f64>,
    /// Total volume across venues
    pub total_volume: u64,
    /// Timestamp
    pub timestamp: DateTime<Utc>,
}

/// Position for reconciliation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VenuePosition {
    /// Venue ID
    pub venue_id: VenueId,
    /// Surface ID
    pub surface_id: SurfaceId,
    /// Hedger ID
    pub hedger_id: HedgerId,
    /// Long position
    pub long_quantity: u64,
    /// Short position
    pub short_quantity: u64,
    /// Net position
    pub net_quantity: i64,
    /// Average entry price
    pub avg_entry_price: f64,
    /// Unrealized P&L
    pub unrealized_pnl: f64,
    /// Realized P&L
    pub realized_pnl: f64,
    /// Last updated
    pub updated_at: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_venue_gateway_serialization() {
        let gateway = VenueGateway {
            venue_id: "DCM-001".to_string(),
            name: "Test DCM".to_string(),
            venue_type: VenueType::DCM,
            connectivity: VenueConnectivity::FIX(FIXConfig {
                version: FIXVersion::FIX44,
                session: FIXSession {
                    sender_comp_id: "SENDER".to_string(),
                    target_comp_id: "TARGET".to_string(),
                    sender_sub_id: None,
                    target_sub_id: None,
                    session_qualifier: None,
                    start_time: "00:00:00".to_string(),
                    end_time: "23:59:59".to_string(),
                    timezone: "UTC".to_string(),
                },
                connection: ConnectionSettings {
                    host: "fix.venue.com".to_string(),
                    port: 9876,
                    backup_host: None,
                    backup_port: None,
                    connect_timeout_ms: 5000,
                    socket_timeout_ms: 30000,
                    reconnect_attempts: 3,
                    reconnect_delay_ms: 1000,
                },
                customizations: vec![],
                heartbeat_interval: 30,
                use_ssl: true,
            }),
            surface_mappings: HashMap::new(),
            routing_rules: RoutingRules {
                default_venue: None,
                surface_routes: HashMap::new(),
                smart_routing: false,
                algorithm: RoutingAlgorithm::Priority,
                compliance_checks: vec![],
            },
            reporting_hooks: ReportingHooks {
                trade_reporting: true,
                position_reporting: true,
                destinations: vec![],
                schedule: ReportingSchedule::RealTime,
            },
            status: GatewayStatus::Disconnected,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };

        let json = serde_json::to_string(&gateway).unwrap();
        assert!(json.contains("DCM-001"));

        let parsed: VenueGateway = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.venue_id, "DCM-001");
    }

    #[test]
    fn test_order_status_transitions() {
        let statuses = vec![
            OrderStatus::Pending,
            OrderStatus::Submitted,
            OrderStatus::Acknowledged,
            OrderStatus::PartiallyFilled,
            OrderStatus::Filled,
        ];

        for status in statuses {
            let json = serde_json::to_string(&status).unwrap();
            let parsed: OrderStatus = serde_json::from_str(&json).unwrap();
            assert_eq!(status, parsed);
        }
    }

    #[test]
    fn test_normalized_market_data() {
        let data = NormalizedMarketData {
            surface_id: "FDA-DRUG-001".to_string(),
            quotes: vec![],
            best_bid: Some((0.65, 100, "DCM-001".to_string())),
            best_ask: Some((0.67, 150, "SEF-001".to_string())),
            implied_probability: Some(0.66),
            total_volume: 1000,
            timestamp: Utc::now(),
        };

        assert_eq!(data.best_bid.as_ref().unwrap().0, 0.65);
        assert_eq!(data.best_ask.as_ref().unwrap().0, 0.67);
    }

    #[test]
    fn test_routing_algorithm() {
        assert_eq!(
            serde_json::to_string(&RoutingAlgorithm::BestPrice).unwrap(),
            "\"BestPrice\""
        );
    }
}
