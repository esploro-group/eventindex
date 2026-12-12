//! Venue Adapter Pattern
//!
//! Abstractions for connecting to different venue types (FIX, REST, WebSocket).

use crate::types::*;
use anyhow::Result;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use uuid::Uuid;

/// Venue adapter trait for connecting to different venue types
#[async_trait]
pub trait VenueAdapter: Send + Sync {
    /// Get venue ID
    fn venue_id(&self) -> &str;

    /// Get venue type
    fn venue_type(&self) -> VenueType;

    /// Connect to venue
    async fn connect(&mut self) -> Result<()>;

    /// Disconnect from venue
    async fn disconnect(&mut self) -> Result<()>;

    /// Check if connected
    fn is_connected(&self) -> bool;

    /// Get connection status
    fn status(&self) -> GatewayStatus;

    /// Submit order to venue
    async fn submit_order(&self, order: &VenueOrder) -> Result<OrderSubmitResult>;

    /// Cancel order
    async fn cancel_order(
        &self,
        order_id: OrderId,
        venue_order_id: &str,
    ) -> Result<OrderCancelResult>;

    /// Modify order
    async fn modify_order(
        &self,
        order_id: OrderId,
        venue_order_id: &str,
        modifications: OrderModification,
    ) -> Result<OrderModifyResult>;

    /// Subscribe to market data
    async fn subscribe_market_data(&self, instruments: Vec<VenueInstrumentId>) -> Result<()>;

    /// Unsubscribe from market data
    async fn unsubscribe_market_data(&self, instruments: Vec<VenueInstrumentId>) -> Result<()>;

    /// Get current positions
    async fn get_positions(&self, hedger_id: &str) -> Result<Vec<VenuePosition>>;

    /// Reconcile positions
    async fn reconcile_positions(&self) -> Result<ReconciliationResult>;

    /// Get order status
    async fn get_order_status(
        &self,
        order_id: OrderId,
        venue_order_id: &str,
    ) -> Result<OrderStatus>;

    /// Get trades for order
    async fn get_order_trades(
        &self,
        order_id: OrderId,
        venue_order_id: &str,
    ) -> Result<Vec<VenueTrade>>;
}

/// Order submission result
#[derive(Debug, Clone)]
pub struct OrderSubmitResult {
    /// Internal order ID
    pub order_id: OrderId,
    /// Venue-assigned order ID
    pub venue_order_id: String,
    /// Submission status
    pub status: OrderSubmitStatus,
    /// Rejection reason (if rejected)
    pub rejection_reason: Option<String>,
    /// Venue acknowledgement time
    pub ack_time: Option<DateTime<Utc>>,
}

/// Order submission status
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderSubmitStatus {
    Accepted,
    Rejected,
    Pending,
}

/// Order cancellation result
#[derive(Debug, Clone)]
pub struct OrderCancelResult {
    pub order_id: OrderId,
    pub venue_order_id: String,
    pub status: OrderCancelStatus,
    pub rejection_reason: Option<String>,
}

/// Order cancellation status
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderCancelStatus {
    Cancelled,
    Rejected,
    Pending,
    TooLate,
}

/// Order modification
#[derive(Debug, Clone)]
pub struct OrderModification {
    /// New quantity (optional)
    pub quantity: Option<u64>,
    /// New price (optional)
    pub price: Option<f64>,
    /// New time in force (optional)
    pub time_in_force: Option<TimeInForce>,
}

/// Order modification result
#[derive(Debug, Clone)]
pub struct OrderModifyResult {
    pub order_id: OrderId,
    pub venue_order_id: String,
    pub status: OrderModifyStatus,
    pub rejection_reason: Option<String>,
}

/// Order modification status
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderModifyStatus {
    Modified,
    Rejected,
    Pending,
}

/// Position reconciliation result
#[derive(Debug, Clone)]
pub struct ReconciliationResult {
    /// Reconciliation timestamp
    pub timestamp: DateTime<Utc>,
    /// Positions that match
    pub matched: Vec<PositionMatch>,
    /// Positions with discrepancies
    pub discrepancies: Vec<PositionDiscrepancy>,
    /// Overall status
    pub status: ReconciliationStatus,
}

/// Position match
#[derive(Debug, Clone)]
pub struct PositionMatch {
    pub surface_id: SurfaceId,
    pub hedger_id: HedgerId,
    pub internal_position: i64,
    pub venue_position: i64,
}

/// Position discrepancy
#[derive(Debug, Clone)]
pub struct PositionDiscrepancy {
    pub surface_id: SurfaceId,
    pub hedger_id: HedgerId,
    pub internal_position: i64,
    pub venue_position: i64,
    pub difference: i64,
    pub severity: DiscrepancySeverity,
}

/// Discrepancy severity
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscrepancySeverity {
    Minor,
    Major,
    Critical,
}

/// Reconciliation status
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconciliationStatus {
    Matched,
    MinorDiscrepancies,
    MajorDiscrepancies,
    Failed,
}

/// FIX protocol adapter
pub struct FIXAdapter {
    venue_id: String,
    config: FIXConfig,
    status: GatewayStatus,
    orders: Arc<RwLock<HashMap<OrderId, VenueOrder>>>,
    positions: Arc<RwLock<HashMap<(SurfaceId, HedgerId), VenuePosition>>>,
    sequence_num: Arc<RwLock<u64>>,
}

impl FIXAdapter {
    /// Create a new FIX adapter
    pub fn new(venue_id: &str, config: FIXConfig) -> Self {
        Self {
            venue_id: venue_id.to_string(),
            config,
            status: GatewayStatus::Disconnected,
            orders: Arc::new(RwLock::new(HashMap::new())),
            positions: Arc::new(RwLock::new(HashMap::new())),
            sequence_num: Arc::new(RwLock::new(1)),
        }
    }

    /// Get next sequence number
    async fn next_sequence(&self) -> u64 {
        let mut seq = self.sequence_num.write().await;
        let current = *seq;
        *seq += 1;
        current
    }

    /// Build FIX message (simplified)
    fn build_new_order_single(&self, order: &VenueOrder, seq_num: u64) -> String {
        // Simplified FIX message construction
        // In production, use a proper FIX library
        format!(
            "8=FIX.4.4|9=000|35=D|34={}|49={}|56={}|52={}|11={}|55={}|54={}|38={}|40={}|10=000|",
            seq_num,
            self.config.session.sender_comp_id,
            self.config.session.target_comp_id,
            Utc::now().format("%Y%m%d-%H:%M:%S%.3f"),
            order.order_id,
            order.venue_instrument_id,
            match order.side {
                OrderSide::Buy => "1",
                OrderSide::Sell => "2",
            },
            order.quantity,
            match order.order_type {
                VenueOrderType::Market => "1",
                VenueOrderType::Limit => "2",
                VenueOrderType::Stop => "3",
                VenueOrderType::StopLimit => "4",
                _ => "2",
            }
        )
    }

    /// Build cancel request
    fn build_cancel_request(
        &self,
        order_id: OrderId,
        venue_order_id: &str,
        seq_num: u64,
    ) -> String {
        format!(
            "8=FIX.4.4|9=000|35=F|34={}|49={}|56={}|52={}|41={}|37={}|10=000|",
            seq_num,
            self.config.session.sender_comp_id,
            self.config.session.target_comp_id,
            Utc::now().format("%Y%m%d-%H:%M:%S%.3f"),
            order_id,
            venue_order_id
        )
    }
}

#[async_trait]
impl VenueAdapter for FIXAdapter {
    fn venue_id(&self) -> &str {
        &self.venue_id
    }

    fn venue_type(&self) -> VenueType {
        VenueType::DCM
    }

    async fn connect(&mut self) -> Result<()> {
        self.status = GatewayStatus::Connecting;

        // In production, establish TCP connection and perform FIX logon
        // For now, simulate connection
        tracing::info!(
            venue_id = %self.venue_id,
            host = %self.config.connection.host,
            port = %self.config.connection.port,
            "Connecting to FIX venue"
        );

        self.status = GatewayStatus::Connected;
        Ok(())
    }

    async fn disconnect(&mut self) -> Result<()> {
        // In production, perform FIX logout and close connection
        tracing::info!(venue_id = %self.venue_id, "Disconnecting from FIX venue");
        self.status = GatewayStatus::Disconnected;
        Ok(())
    }

    fn is_connected(&self) -> bool {
        matches!(self.status, GatewayStatus::Connected)
    }

    fn status(&self) -> GatewayStatus {
        self.status
    }

    async fn submit_order(&self, order: &VenueOrder) -> Result<OrderSubmitResult> {
        let seq_num = self.next_sequence().await;
        let _msg = self.build_new_order_single(order, seq_num);

        // In production, send message over FIX connection
        // For now, simulate acceptance
        let venue_order_id = format!("VN{}", Uuid::new_v4().to_string()[..8].to_uppercase());

        // Store order
        let mut orders = self.orders.write().await;
        let mut stored_order = order.clone();
        stored_order.venue_order_id = Some(venue_order_id.clone());
        stored_order.status = OrderStatus::Acknowledged;
        orders.insert(order.order_id, stored_order);

        Ok(OrderSubmitResult {
            order_id: order.order_id,
            venue_order_id,
            status: OrderSubmitStatus::Accepted,
            rejection_reason: None,
            ack_time: Some(Utc::now()),
        })
    }

    async fn cancel_order(
        &self,
        order_id: OrderId,
        venue_order_id: &str,
    ) -> Result<OrderCancelResult> {
        let seq_num = self.next_sequence().await;
        let _msg = self.build_cancel_request(order_id, venue_order_id, seq_num);

        // In production, send cancel request over FIX
        // Update order status
        let mut orders = self.orders.write().await;
        if let Some(order) = orders.get_mut(&order_id) {
            order.status = OrderStatus::Cancelled;
        }

        Ok(OrderCancelResult {
            order_id,
            venue_order_id: venue_order_id.to_string(),
            status: OrderCancelStatus::Cancelled,
            rejection_reason: None,
        })
    }

    async fn modify_order(
        &self,
        order_id: OrderId,
        venue_order_id: &str,
        modifications: OrderModification,
    ) -> Result<OrderModifyResult> {
        // FIX cancel/replace (35=G)
        let mut orders = self.orders.write().await;
        if let Some(order) = orders.get_mut(&order_id) {
            if let Some(qty) = modifications.quantity {
                order.quantity = qty;
            }
            if let Some(price) = modifications.price {
                order.price = Some(price);
            }
        }

        Ok(OrderModifyResult {
            order_id,
            venue_order_id: venue_order_id.to_string(),
            status: OrderModifyStatus::Modified,
            rejection_reason: None,
        })
    }

    async fn subscribe_market_data(&self, instruments: Vec<VenueInstrumentId>) -> Result<()> {
        tracing::info!(
            venue_id = %self.venue_id,
            instruments = ?instruments,
            "Subscribing to market data"
        );
        Ok(())
    }

    async fn unsubscribe_market_data(&self, instruments: Vec<VenueInstrumentId>) -> Result<()> {
        tracing::info!(
            venue_id = %self.venue_id,
            instruments = ?instruments,
            "Unsubscribing from market data"
        );
        Ok(())
    }

    async fn get_positions(&self, hedger_id: &str) -> Result<Vec<VenuePosition>> {
        let positions = self.positions.read().await;
        Ok(positions
            .iter()
            .filter(|((_, hid), _)| hid == hedger_id)
            .map(|(_, pos)| pos.clone())
            .collect())
    }

    async fn reconcile_positions(&self) -> Result<ReconciliationResult> {
        // Simplified reconciliation
        Ok(ReconciliationResult {
            timestamp: Utc::now(),
            matched: vec![],
            discrepancies: vec![],
            status: ReconciliationStatus::Matched,
        })
    }

    async fn get_order_status(
        &self,
        order_id: OrderId,
        _venue_order_id: &str,
    ) -> Result<OrderStatus> {
        let orders = self.orders.read().await;
        Ok(orders
            .get(&order_id)
            .map(|o| o.status)
            .unwrap_or(OrderStatus::Pending))
    }

    async fn get_order_trades(
        &self,
        _order_id: OrderId,
        _venue_order_id: &str,
    ) -> Result<Vec<VenueTrade>> {
        // In production, query venue for execution reports
        Ok(vec![])
    }
}

/// REST API adapter
#[allow(dead_code)]
pub struct RESTAdapter {
    venue_id: String,
    config: RESTConfig,
    status: GatewayStatus,
    orders: Arc<RwLock<HashMap<OrderId, VenueOrder>>>,
}

impl RESTAdapter {
    pub fn new(venue_id: &str, config: RESTConfig) -> Self {
        Self {
            venue_id: venue_id.to_string(),
            config,
            status: GatewayStatus::Disconnected,
            orders: Arc::new(RwLock::new(HashMap::new())),
        }
    }
}

#[async_trait]
impl VenueAdapter for RESTAdapter {
    fn venue_id(&self) -> &str {
        &self.venue_id
    }

    fn venue_type(&self) -> VenueType {
        VenueType::Exchange
    }

    async fn connect(&mut self) -> Result<()> {
        self.status = GatewayStatus::Connected;
        Ok(())
    }

    async fn disconnect(&mut self) -> Result<()> {
        self.status = GatewayStatus::Disconnected;
        Ok(())
    }

    fn is_connected(&self) -> bool {
        matches!(self.status, GatewayStatus::Connected)
    }

    fn status(&self) -> GatewayStatus {
        self.status
    }

    async fn submit_order(&self, order: &VenueOrder) -> Result<OrderSubmitResult> {
        // In production, POST to REST API
        let venue_order_id = format!("REST{}", Uuid::new_v4().to_string()[..8].to_uppercase());

        let mut orders = self.orders.write().await;
        let mut stored_order = order.clone();
        stored_order.venue_order_id = Some(venue_order_id.clone());
        stored_order.status = OrderStatus::Acknowledged;
        orders.insert(order.order_id, stored_order);

        Ok(OrderSubmitResult {
            order_id: order.order_id,
            venue_order_id,
            status: OrderSubmitStatus::Accepted,
            rejection_reason: None,
            ack_time: Some(Utc::now()),
        })
    }

    async fn cancel_order(
        &self,
        order_id: OrderId,
        venue_order_id: &str,
    ) -> Result<OrderCancelResult> {
        let mut orders = self.orders.write().await;
        if let Some(order) = orders.get_mut(&order_id) {
            order.status = OrderStatus::Cancelled;
        }

        Ok(OrderCancelResult {
            order_id,
            venue_order_id: venue_order_id.to_string(),
            status: OrderCancelStatus::Cancelled,
            rejection_reason: None,
        })
    }

    async fn modify_order(
        &self,
        order_id: OrderId,
        venue_order_id: &str,
        modifications: OrderModification,
    ) -> Result<OrderModifyResult> {
        let mut orders = self.orders.write().await;
        if let Some(order) = orders.get_mut(&order_id) {
            if let Some(qty) = modifications.quantity {
                order.quantity = qty;
            }
            if let Some(price) = modifications.price {
                order.price = Some(price);
            }
        }

        Ok(OrderModifyResult {
            order_id,
            venue_order_id: venue_order_id.to_string(),
            status: OrderModifyStatus::Modified,
            rejection_reason: None,
        })
    }

    async fn subscribe_market_data(&self, _instruments: Vec<VenueInstrumentId>) -> Result<()> {
        Ok(())
    }

    async fn unsubscribe_market_data(&self, _instruments: Vec<VenueInstrumentId>) -> Result<()> {
        Ok(())
    }

    async fn get_positions(&self, _hedger_id: &str) -> Result<Vec<VenuePosition>> {
        Ok(vec![])
    }

    async fn reconcile_positions(&self) -> Result<ReconciliationResult> {
        Ok(ReconciliationResult {
            timestamp: Utc::now(),
            matched: vec![],
            discrepancies: vec![],
            status: ReconciliationStatus::Matched,
        })
    }

    async fn get_order_status(
        &self,
        order_id: OrderId,
        _venue_order_id: &str,
    ) -> Result<OrderStatus> {
        let orders = self.orders.read().await;
        Ok(orders
            .get(&order_id)
            .map(|o| o.status)
            .unwrap_or(OrderStatus::Pending))
    }

    async fn get_order_trades(
        &self,
        _order_id: OrderId,
        _venue_order_id: &str,
    ) -> Result<Vec<VenueTrade>> {
        Ok(vec![])
    }
}

/// Adapter factory
pub struct AdapterFactory;

impl AdapterFactory {
    /// Create adapter from venue gateway configuration
    pub fn create(gateway: &VenueGateway) -> Box<dyn VenueAdapter> {
        match &gateway.connectivity {
            VenueConnectivity::FIX(config) => {
                Box::new(FIXAdapter::new(&gateway.venue_id, config.clone()))
            }
            VenueConnectivity::REST(config) => {
                Box::new(RESTAdapter::new(&gateway.venue_id, config.clone()))
            }
            VenueConnectivity::WebSocket(_config) => {
                // Use REST adapter as fallback for WebSocket
                Box::new(RESTAdapter::new(
                    &gateway.venue_id,
                    RESTConfig {
                        base_url: "https://api.venue.com".to_string(),
                        auth: AuthConfig::None,
                        rate_limits: RateLimits {
                            requests_per_second: 10,
                            requests_per_minute: 100,
                            burst_limit: 20,
                        },
                        timeout_ms: 5000,
                        retry: RetryConfig {
                            max_retries: 3,
                            initial_backoff_ms: 100,
                            max_backoff_ms: 5000,
                            backoff_multiplier: 2.0,
                        },
                    },
                ))
            }
            VenueConnectivity::Proprietary(_config) => {
                // Use REST adapter as fallback
                Box::new(RESTAdapter::new(
                    &gateway.venue_id,
                    RESTConfig {
                        base_url: "https://api.venue.com".to_string(),
                        auth: AuthConfig::None,
                        rate_limits: RateLimits {
                            requests_per_second: 10,
                            requests_per_minute: 100,
                            burst_limit: 20,
                        },
                        timeout_ms: 5000,
                        retry: RetryConfig {
                            max_retries: 3,
                            initial_backoff_ms: 100,
                            max_backoff_ms: 5000,
                            backoff_multiplier: 2.0,
                        },
                    },
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_fix_adapter() -> FIXAdapter {
        FIXAdapter::new(
            "TEST-DCM",
            FIXConfig {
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
                    host: "localhost".to_string(),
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
                use_ssl: false,
            },
        )
    }

    fn create_test_order() -> VenueOrder {
        VenueOrder {
            order_id: Uuid::new_v4(),
            venue_order_id: None,
            venue_id: "TEST-DCM".to_string(),
            surface_id: "FDA-DRUG-001".to_string(),
            venue_instrument_id: "FDA-DRUG-001-DCM".to_string(),
            hedger_id: "HEDGER-001".to_string(),
            side: OrderSide::Buy,
            order_type: VenueOrderType::Limit,
            quantity: 100,
            price: Some(0.65),
            time_in_force: TimeInForce::Day,
            status: OrderStatus::Pending,
            filled_quantity: 0,
            avg_fill_price: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            venue_timestamps: VenueTimestamps::default(),
        }
    }

    #[tokio::test]
    async fn test_fix_adapter_connect() {
        let mut adapter = create_test_fix_adapter();

        assert!(!adapter.is_connected());

        adapter.connect().await.unwrap();
        assert!(adapter.is_connected());

        adapter.disconnect().await.unwrap();
        assert!(!adapter.is_connected());
    }

    #[tokio::test]
    async fn test_fix_adapter_submit_order() {
        let mut adapter = create_test_fix_adapter();
        adapter.connect().await.unwrap();

        let order = create_test_order();
        let result = adapter.submit_order(&order).await.unwrap();

        assert_eq!(result.status, OrderSubmitStatus::Accepted);
        assert!(!result.venue_order_id.is_empty());
        assert!(result.ack_time.is_some());
    }

    #[tokio::test]
    async fn test_fix_adapter_cancel_order() {
        let mut adapter = create_test_fix_adapter();
        adapter.connect().await.unwrap();

        let order = create_test_order();
        let submit_result = adapter.submit_order(&order).await.unwrap();

        let cancel_result = adapter
            .cancel_order(order.order_id, &submit_result.venue_order_id)
            .await
            .unwrap();

        assert_eq!(cancel_result.status, OrderCancelStatus::Cancelled);
    }

    #[tokio::test]
    async fn test_fix_adapter_order_status() {
        let mut adapter = create_test_fix_adapter();
        adapter.connect().await.unwrap();

        let order = create_test_order();
        let submit_result = adapter.submit_order(&order).await.unwrap();

        let status = adapter
            .get_order_status(order.order_id, &submit_result.venue_order_id)
            .await
            .unwrap();

        assert_eq!(status, OrderStatus::Acknowledged);
    }

    #[tokio::test]
    async fn test_rest_adapter() {
        let mut adapter = RESTAdapter::new(
            "TEST-EXCHANGE",
            RESTConfig {
                base_url: "https://api.test.com".to_string(),
                auth: AuthConfig::ApiKey {
                    key: "test-key".to_string(),
                    header_name: "X-API-Key".to_string(),
                },
                rate_limits: RateLimits {
                    requests_per_second: 10,
                    requests_per_minute: 100,
                    burst_limit: 20,
                },
                timeout_ms: 5000,
                retry: RetryConfig {
                    max_retries: 3,
                    initial_backoff_ms: 100,
                    max_backoff_ms: 5000,
                    backoff_multiplier: 2.0,
                },
            },
        );

        adapter.connect().await.unwrap();
        assert!(adapter.is_connected());

        let order = create_test_order();
        let result = adapter.submit_order(&order).await.unwrap();
        assert_eq!(result.status, OrderSubmitStatus::Accepted);
    }
}
