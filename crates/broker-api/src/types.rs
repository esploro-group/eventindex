//! Broker API Types
//!
//! Core data structures for third-party API integration.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Client identifier
pub type ClientId = String;

/// Surface identifier
pub type SurfaceId = String;

/// Hedger identifier
pub type HedgerId = String;

/// Broker API client configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrokerAPIClient {
    /// Unique client ID
    pub client_id: ClientId,
    /// Client name
    pub name: String,
    /// API key (for display, masked)
    pub api_key_prefix: String,
    /// API key hash
    pub api_key_hash: String,
    /// Allowed surfaces
    pub allowed_surfaces: Vec<SurfaceId>,
    /// Rate limits
    pub rate_limits: ClientRateLimits,
    /// Webhook endpoints
    pub webhook_endpoints: Vec<WebhookEndpoint>,
    /// Permissions
    pub permissions: ClientPermissions,
    /// Status
    pub status: ClientStatus,
    /// API version
    pub api_version: String,
    /// Created at
    pub created_at: DateTime<Utc>,
    /// Updated at
    pub updated_at: DateTime<Utc>,
    /// Last activity
    pub last_activity: Option<DateTime<Utc>>,
}

/// Client rate limits
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientRateLimits {
    /// Requests per second
    pub requests_per_second: u32,
    /// Requests per minute
    pub requests_per_minute: u32,
    /// Orders per minute
    pub orders_per_minute: u32,
    /// Concurrent connections
    pub max_connections: u32,
    /// Burst allowance
    pub burst_size: u32,
}

impl Default for ClientRateLimits {
    fn default() -> Self {
        Self {
            requests_per_second: 10,
            requests_per_minute: 300,
            orders_per_minute: 60,
            max_connections: 5,
            burst_size: 20,
        }
    }
}

/// Webhook endpoint configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebhookEndpoint {
    /// Endpoint ID
    pub endpoint_id: Uuid,
    /// URL
    pub url: String,
    /// Events to subscribe
    pub events: Vec<WebhookEvent>,
    /// Secret for verification
    pub secret_hash: String,
    /// Enabled
    pub enabled: bool,
    /// Retry configuration
    pub retry_config: WebhookRetryConfig,
    /// Last delivery status
    pub last_status: Option<WebhookDeliveryStatus>,
}

/// Webhook event types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WebhookEvent {
    /// Order created
    OrderCreated,
    /// Order filled
    OrderFilled,
    /// Order cancelled
    OrderCancelled,
    /// Order rejected
    OrderRejected,
    /// Trade executed
    TradeExecuted,
    /// Position updated
    PositionUpdated,
    /// Market data update
    MarketDataUpdate,
    /// Surface resolved
    SurfaceResolved,
    /// Account balance changed
    BalanceChanged,
}

/// Webhook retry configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebhookRetryConfig {
    /// Maximum retries
    pub max_retries: u32,
    /// Initial delay (seconds)
    pub initial_delay_secs: u32,
    /// Max delay (seconds)
    pub max_delay_secs: u32,
    /// Exponential backoff
    pub exponential_backoff: bool,
}

impl Default for WebhookRetryConfig {
    fn default() -> Self {
        Self {
            max_retries: 3,
            initial_delay_secs: 5,
            max_delay_secs: 300,
            exponential_backoff: true,
        }
    }
}

/// Webhook delivery status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WebhookDeliveryStatus {
    Success,
    Failed,
    Pending,
    Retrying,
}

/// Client permissions
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientPermissions {
    /// Can read market data
    pub read_market_data: bool,
    /// Can place orders
    pub place_orders: bool,
    /// Can cancel orders
    pub cancel_orders: bool,
    /// Can view portfolio
    pub view_portfolio: bool,
    /// Can stream data
    pub stream_data: bool,
    /// Can access historical data
    pub historical_data: bool,
    /// Can manage webhooks
    pub manage_webhooks: bool,
}

impl Default for ClientPermissions {
    fn default() -> Self {
        Self {
            read_market_data: true,
            place_orders: true,
            cancel_orders: true,
            view_portfolio: true,
            stream_data: true,
            historical_data: true,
            manage_webhooks: true,
        }
    }
}

/// Client status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientStatus {
    Active,
    Suspended,
    PendingApproval,
    Inactive,
    Revoked,
}

/// Order request from API
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderRequest {
    /// Client reference ID
    pub client_ref_id: String,
    /// Surface ID
    pub surface_id: SurfaceId,
    /// Hedger ID
    pub hedger_id: HedgerId,
    /// Order side
    pub side: OrderSide,
    /// Order type
    pub order_type: APIOrderType,
    /// Quantity
    pub quantity: u64,
    /// Price (for limit orders)
    pub price: Option<f64>,
    /// Time in force
    pub time_in_force: TimeInForce,
    /// Metadata
    pub metadata: Option<serde_json::Value>,
}

/// Order side
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderSide {
    Buy,
    Sell,
}

/// API order types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum APIOrderType {
    Market,
    Limit,
    Stop,
    StopLimit,
}

/// Time in force
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeInForce {
    GTC,
    Day,
    IOC,
    FOK,
}

/// Order response
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderResponse {
    /// Order ID
    pub order_id: Uuid,
    /// Client reference ID
    pub client_ref_id: String,
    /// Status
    pub status: APIOrderStatus,
    /// Filled quantity
    pub filled_quantity: u64,
    /// Average fill price
    pub avg_fill_price: Option<f64>,
    /// Message
    pub message: Option<String>,
    /// Created at
    pub created_at: DateTime<Utc>,
}

/// API order status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum APIOrderStatus {
    Accepted,
    Rejected,
    Pending,
    Working,
    PartiallyFilled,
    Filled,
    Cancelled,
    Expired,
}

/// Surface information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Surface {
    /// Surface ID
    pub surface_id: SurfaceId,
    /// Name
    pub name: String,
    /// Category
    pub category: String,
    /// Description
    pub description: String,
    /// Resolution date
    pub resolution_date: Option<DateTime<Utc>>,
    /// Status
    pub status: SurfaceStatus,
    /// Trading enabled
    pub trading_enabled: bool,
    /// Metadata
    pub metadata: serde_json::Value,
}

/// Surface status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SurfaceStatus {
    Trading,
    Halted,
    Resolved,
    Cancelled,
}

/// Portfolio information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Portfolio {
    /// Hedger ID
    pub hedger_id: HedgerId,
    /// Positions
    pub positions: Vec<Position>,
    /// Total value
    pub total_value: f64,
    /// Unrealized P&L
    pub unrealized_pnl: f64,
    /// Realized P&L
    pub realized_pnl: f64,
    /// As of timestamp
    pub as_of: DateTime<Utc>,
}

/// Position
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    /// Surface ID
    pub surface_id: SurfaceId,
    /// Quantity
    pub quantity: i64,
    /// Average entry price
    pub avg_entry_price: f64,
    /// Current price
    pub current_price: f64,
    /// Unrealized P&L
    pub unrealized_pnl: f64,
    /// Last updated
    pub updated_at: DateTime<Utc>,
}

/// Market data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketData {
    /// Surface ID
    pub surface_id: SurfaceId,
    /// Best bid
    pub bid: Option<f64>,
    /// Bid size
    pub bid_size: Option<u64>,
    /// Best ask
    pub ask: Option<f64>,
    /// Ask size
    pub ask_size: Option<u64>,
    /// Last trade price
    pub last_price: Option<f64>,
    /// Volume
    pub volume: u64,
    /// Timestamp
    pub timestamp: DateTime<Utc>,
}

/// Webhook payload
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebhookPayload {
    /// Event ID
    pub event_id: Uuid,
    /// Event type
    pub event_type: WebhookEvent,
    /// Timestamp
    pub timestamp: DateTime<Utc>,
    /// Payload data
    pub data: serde_json::Value,
    /// Signature
    pub signature: String,
}

/// API error
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct APIError {
    /// Error code
    pub code: String,
    /// Error message
    pub message: String,
    /// Details
    pub details: Option<serde_json::Value>,
    /// Request ID
    pub request_id: Uuid,
}

/// API usage metrics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageMetrics {
    /// Client ID
    pub client_id: ClientId,
    /// Period start
    pub period_start: DateTime<Utc>,
    /// Period end
    pub period_end: DateTime<Utc>,
    /// Total requests
    pub total_requests: u64,
    /// Successful requests
    pub successful_requests: u64,
    /// Failed requests
    pub failed_requests: u64,
    /// Orders placed
    pub orders_placed: u64,
    /// Volume traded
    pub volume_traded: u64,
    /// Webhook deliveries
    pub webhook_deliveries: u64,
    /// Average latency (ms)
    pub avg_latency_ms: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_rate_limits() {
        let limits = ClientRateLimits::default();
        assert_eq!(limits.requests_per_second, 10);
        assert_eq!(limits.orders_per_minute, 60);
    }

    #[test]
    fn test_default_permissions() {
        let perms = ClientPermissions::default();
        assert!(perms.read_market_data);
        assert!(perms.place_orders);
        assert!(perms.stream_data);
    }

    #[test]
    fn test_order_request_serialization() {
        let request = OrderRequest {
            client_ref_id: "REF-001".to_string(),
            surface_id: "FDA-DRUG-001".to_string(),
            hedger_id: "HEDGER-001".to_string(),
            side: OrderSide::Buy,
            order_type: APIOrderType::Limit,
            quantity: 1000,
            price: Some(0.65),
            time_in_force: TimeInForce::Day,
            metadata: None,
        };

        let json = serde_json::to_string(&request).unwrap();
        assert!(json.contains("FDA-DRUG-001"));

        let parsed: OrderRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.quantity, 1000);
    }

    #[test]
    fn test_webhook_retry_config() {
        let config = WebhookRetryConfig::default();
        assert_eq!(config.max_retries, 3);
        assert!(config.exponential_backoff);
    }
}
