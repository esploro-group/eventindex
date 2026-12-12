//! Broker API Distribution
//!
//! Third-party API integration system including:
//! - RESTful API management
//! - Authentication and authorization
//! - Rate limiting and throttling
//! - Webhook system for real-time updates
//! - API versioning and documentation
//! - Partner integration testing
//!
//! # Architecture
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────────┐
//! │                    Broker API Distribution                       │
//! ├─────────────────────────────────────────────────────────────────┤
//! │  ┌─────────────────┐  ┌─────────────────┐  ┌─────────────────┐ │
//! │  │ API Gateway     │  │ Rate Limiter    │  │   Webhook       │ │
//! │  │                 │  │                 │  │   Manager       │ │
//! │  └────────┬────────┘  └────────┬────────┘  └────────┬────────┘ │
//! │           │                    │                    │          │
//! │  ┌────────┴────────────────────┴────────────────────┴────────┐ │
//! │  │                    Client Manager                          │ │
//! │  │  (Auth | Permissions | Usage | Monitoring)                 │ │
//! │  └────────┬────────────────────┬────────────────────┬────────┘ │
//! │           │                    │                    │          │
//! │  ┌────────┴────────┐  ┌────────┴────────┐  ┌───────┴────────┐ │
//! │  │ Order Service   │  │  Market Data    │  │   Portfolio    │ │
//! │  │                 │  │  Service        │  │   Service      │ │
//! │  └─────────────────┘  └─────────────────┘  └────────────────┘ │
//! └─────────────────────────────────────────────────────────────────┘
//! ```

pub mod types;

pub use types::*;

use anyhow::Result;
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::info;

/// Broker API Manager
pub struct BrokerAPIManager {
    /// Registered clients
    clients: Arc<RwLock<HashMap<ClientId, BrokerAPIClient>>>,
    /// Rate limiters by client
    rate_limiters: Arc<RwLock<HashMap<ClientId, RateLimiter>>>,
    /// Webhook manager
    webhook_manager: Arc<WebhookManager>,
    /// Usage tracking
    usage: Arc<RwLock<HashMap<ClientId, UsageMetrics>>>,
    /// Configuration
    config: BrokerAPIConfig,
}

/// Broker API configuration
#[derive(Debug, Clone)]
pub struct BrokerAPIConfig {
    /// Maximum clients
    pub max_clients: usize,
    /// Default rate limits
    pub default_rate_limits: ClientRateLimits,
    /// Enable webhook delivery
    pub webhooks_enabled: bool,
    /// API version
    pub api_version: String,
    /// Enable usage tracking
    pub usage_tracking: bool,
}

impl Default for BrokerAPIConfig {
    fn default() -> Self {
        Self {
            max_clients: 1000,
            default_rate_limits: ClientRateLimits::default(),
            webhooks_enabled: true,
            api_version: "v1".to_string(),
            usage_tracking: true,
        }
    }
}

/// Simple rate limiter
#[allow(dead_code)]
pub struct RateLimiter {
    /// Client ID
    client_id: ClientId,
    /// Request timestamps
    requests: Vec<DateTime<Utc>>,
    /// Limits
    limits: ClientRateLimits,
}

impl RateLimiter {
    /// Create new rate limiter
    pub fn new(client_id: &str, limits: ClientRateLimits) -> Self {
        Self {
            client_id: client_id.to_string(),
            requests: Vec::new(),
            limits,
        }
    }

    /// Check if request is allowed
    pub fn check_request(&mut self) -> RateLimitResult {
        let now = Utc::now();
        let one_second_ago = now - chrono::Duration::seconds(1);
        let one_minute_ago = now - chrono::Duration::minutes(1);

        // Clean old requests
        self.requests.retain(|t| *t > one_minute_ago);

        // Check per-second limit
        let recent_second = self
            .requests
            .iter()
            .filter(|t| **t > one_second_ago)
            .count();
        if recent_second >= self.limits.requests_per_second as usize {
            return RateLimitResult::Exceeded {
                limit: self.limits.requests_per_second,
                retry_after_secs: 1,
            };
        }

        // Check per-minute limit
        if self.requests.len() >= self.limits.requests_per_minute as usize {
            return RateLimitResult::Exceeded {
                limit: self.limits.requests_per_minute,
                retry_after_secs: 60,
            };
        }

        // Allow and record
        self.requests.push(now);
        RateLimitResult::Allowed {
            remaining: self.limits.requests_per_minute as usize - self.requests.len(),
        }
    }
}

/// Rate limit check result
#[derive(Debug, Clone)]
pub enum RateLimitResult {
    Allowed { remaining: usize },
    Exceeded { limit: u32, retry_after_secs: u32 },
}

/// Webhook manager
pub struct WebhookManager {
    /// Pending deliveries
    pending: Arc<RwLock<Vec<PendingDelivery>>>,
    /// Delivery history
    history: Arc<RwLock<Vec<DeliveryRecord>>>,
}

/// Pending webhook delivery
#[derive(Debug, Clone)]
pub struct PendingDelivery {
    pub delivery_id: uuid::Uuid,
    pub endpoint_id: uuid::Uuid,
    pub client_id: ClientId,
    pub payload: WebhookPayload,
    pub attempt: u32,
    pub next_attempt: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

/// Delivery record
#[derive(Debug, Clone)]
pub struct DeliveryRecord {
    pub delivery_id: uuid::Uuid,
    pub endpoint_id: uuid::Uuid,
    pub client_id: ClientId,
    pub event_type: WebhookEvent,
    pub status: WebhookDeliveryStatus,
    pub attempts: u32,
    pub delivered_at: Option<DateTime<Utc>>,
    pub error: Option<String>,
}

impl WebhookManager {
    /// Create new webhook manager
    pub fn new() -> Self {
        Self {
            pending: Arc::new(RwLock::new(Vec::new())),
            history: Arc::new(RwLock::new(Vec::new())),
        }
    }

    /// Queue webhook delivery
    pub async fn queue_delivery(&self, delivery: PendingDelivery) {
        let mut pending = self.pending.write().await;
        pending.push(delivery);
    }

    /// Get pending deliveries
    pub async fn get_pending(&self) -> Vec<PendingDelivery> {
        let pending = self.pending.read().await;
        pending.clone()
    }

    /// Record delivery result
    pub async fn record_delivery(
        &self,
        delivery_id: uuid::Uuid,
        success: bool,
        error: Option<String>,
    ) {
        let mut pending = self.pending.write().await;
        if let Some(pos) = pending.iter().position(|d| d.delivery_id == delivery_id) {
            let delivery = pending.remove(pos);

            let mut history = self.history.write().await;
            history.push(DeliveryRecord {
                delivery_id,
                endpoint_id: delivery.endpoint_id,
                client_id: delivery.client_id,
                event_type: delivery.payload.event_type,
                status: if success {
                    WebhookDeliveryStatus::Success
                } else {
                    WebhookDeliveryStatus::Failed
                },
                attempts: delivery.attempt,
                delivered_at: if success { Some(Utc::now()) } else { None },
                error,
            });
        }
    }

    /// Get delivery history for client
    pub async fn get_history(&self, client_id: &str, limit: usize) -> Vec<DeliveryRecord> {
        let history = self.history.read().await;
        history
            .iter()
            .filter(|r| r.client_id == client_id)
            .rev()
            .take(limit)
            .cloned()
            .collect()
    }
}

impl Default for WebhookManager {
    fn default() -> Self {
        Self::new()
    }
}

impl BrokerAPIManager {
    /// Create new broker API manager
    pub fn new(config: BrokerAPIConfig) -> Self {
        Self {
            clients: Arc::new(RwLock::new(HashMap::new())),
            rate_limiters: Arc::new(RwLock::new(HashMap::new())),
            webhook_manager: Arc::new(WebhookManager::new()),
            usage: Arc::new(RwLock::new(HashMap::new())),
            config,
        }
    }

    /// Register a new client
    pub async fn register_client(&self, client: BrokerAPIClient) -> Result<()> {
        let count = self.clients.read().await.len();
        if count >= self.config.max_clients {
            anyhow::bail!("Maximum clients ({}) reached", self.config.max_clients);
        }

        let client_id = client.client_id.clone();

        // Create rate limiter
        let rate_limiter = RateLimiter::new(&client_id, client.rate_limits.clone());
        let mut limiters = self.rate_limiters.write().await;
        limiters.insert(client_id.clone(), rate_limiter);

        // Initialize usage metrics
        if self.config.usage_tracking {
            let mut usage = self.usage.write().await;
            usage.insert(
                client_id.clone(),
                UsageMetrics {
                    client_id: client_id.clone(),
                    period_start: Utc::now(),
                    period_end: Utc::now(),
                    total_requests: 0,
                    successful_requests: 0,
                    failed_requests: 0,
                    orders_placed: 0,
                    volume_traded: 0,
                    webhook_deliveries: 0,
                    avg_latency_ms: 0.0,
                },
            );
        }

        // Store client
        let mut clients = self.clients.write().await;
        clients.insert(client_id.clone(), client);

        info!(client_id = %client_id, "Registered broker API client");

        Ok(())
    }

    /// Get client
    pub async fn get_client(&self, client_id: &str) -> Option<BrokerAPIClient> {
        let clients = self.clients.read().await;
        clients.get(client_id).cloned()
    }

    /// Validate API key
    pub async fn validate_api_key(&self, api_key: &str) -> Option<BrokerAPIClient> {
        let clients = self.clients.read().await;

        // In production, use proper hashing
        let key_hash = format!("hash_{}", api_key);

        for client in clients.values() {
            if client.api_key_hash == key_hash && client.status == ClientStatus::Active {
                return Some(client.clone());
            }
        }

        None
    }

    /// Check rate limit
    pub async fn check_rate_limit(&self, client_id: &str) -> RateLimitResult {
        let mut limiters = self.rate_limiters.write().await;
        match limiters.get_mut(client_id) {
            Some(limiter) => limiter.check_request(),
            None => RateLimitResult::Exceeded {
                limit: 0,
                retry_after_secs: 60,
            },
        }
    }

    /// Check permission
    pub async fn check_permission(&self, client_id: &str, permission: &str) -> bool {
        let clients = self.clients.read().await;
        if let Some(client) = clients.get(client_id) {
            match permission {
                "read_market_data" => client.permissions.read_market_data,
                "place_orders" => client.permissions.place_orders,
                "cancel_orders" => client.permissions.cancel_orders,
                "view_portfolio" => client.permissions.view_portfolio,
                "stream_data" => client.permissions.stream_data,
                "historical_data" => client.permissions.historical_data,
                "manage_webhooks" => client.permissions.manage_webhooks,
                _ => false,
            }
        } else {
            false
        }
    }

    /// Check surface access
    pub async fn check_surface_access(&self, client_id: &str, surface_id: &str) -> bool {
        let clients = self.clients.read().await;
        if let Some(client) = clients.get(client_id) {
            client.allowed_surfaces.contains(&surface_id.to_string())
        } else {
            false
        }
    }

    /// Record request
    pub async fn record_request(&self, client_id: &str, success: bool, latency_ms: f64) {
        if !self.config.usage_tracking {
            return;
        }

        let mut usage = self.usage.write().await;
        if let Some(metrics) = usage.get_mut(client_id) {
            metrics.total_requests += 1;
            if success {
                metrics.successful_requests += 1;
            } else {
                metrics.failed_requests += 1;
            }

            // Update rolling average latency
            let n = metrics.total_requests as f64;
            metrics.avg_latency_ms = ((n - 1.0) * metrics.avg_latency_ms + latency_ms) / n;
            metrics.period_end = Utc::now();
        }
    }

    /// Record order
    pub async fn record_order(&self, client_id: &str, volume: u64) {
        if !self.config.usage_tracking {
            return;
        }

        let mut usage = self.usage.write().await;
        if let Some(metrics) = usage.get_mut(client_id) {
            metrics.orders_placed += 1;
            metrics.volume_traded += volume;
        }
    }

    /// Send webhook
    pub async fn send_webhook(
        &self,
        client_id: &str,
        event: WebhookEvent,
        data: serde_json::Value,
    ) -> Result<()> {
        if !self.config.webhooks_enabled {
            return Ok(());
        }

        let clients = self.clients.read().await;
        let client = clients
            .get(client_id)
            .ok_or_else(|| anyhow::anyhow!("Client not found: {}", client_id))?;

        for endpoint in &client.webhook_endpoints {
            if endpoint.enabled && endpoint.events.contains(&event) {
                let payload = WebhookPayload {
                    event_id: uuid::Uuid::new_v4(),
                    event_type: event,
                    timestamp: Utc::now(),
                    data: data.clone(),
                    signature: self.generate_signature(&data, &endpoint.secret_hash),
                };

                let delivery = PendingDelivery {
                    delivery_id: uuid::Uuid::new_v4(),
                    endpoint_id: endpoint.endpoint_id,
                    client_id: client_id.to_string(),
                    payload,
                    attempt: 1,
                    next_attempt: Utc::now(),
                    created_at: Utc::now(),
                };

                self.webhook_manager.queue_delivery(delivery).await;
            }
        }

        Ok(())
    }

    /// Generate webhook signature
    fn generate_signature(&self, _data: &serde_json::Value, _secret: &str) -> String {
        // In production, use HMAC-SHA256
        format!("sig_{}", uuid::Uuid::new_v4())
    }

    /// Get webhook manager
    pub fn webhook_manager(&self) -> &Arc<WebhookManager> {
        &self.webhook_manager
    }

    /// Get usage metrics
    pub async fn get_usage_metrics(&self, client_id: &str) -> Option<UsageMetrics> {
        let usage = self.usage.read().await;
        usage.get(client_id).cloned()
    }

    /// Update client status
    pub async fn update_client_status(&self, client_id: &str, status: ClientStatus) -> Result<()> {
        let mut clients = self.clients.write().await;
        let client = clients
            .get_mut(client_id)
            .ok_or_else(|| anyhow::anyhow!("Client not found: {}", client_id))?;

        client.status = status;
        client.updated_at = Utc::now();

        info!(client_id = %client_id, status = ?status, "Updated client status");

        Ok(())
    }

    /// Add webhook endpoint
    pub async fn add_webhook_endpoint(
        &self,
        client_id: &str,
        endpoint: WebhookEndpoint,
    ) -> Result<()> {
        let mut clients = self.clients.write().await;
        let client = clients
            .get_mut(client_id)
            .ok_or_else(|| anyhow::anyhow!("Client not found: {}", client_id))?;

        client.webhook_endpoints.push(endpoint);
        client.updated_at = Utc::now();

        Ok(())
    }

    /// Get all clients
    pub async fn get_all_clients(&self) -> Vec<BrokerAPIClient> {
        let clients = self.clients.read().await;
        clients.values().cloned().collect()
    }

    /// Get API documentation
    pub fn get_api_docs(&self) -> APIDocumentation {
        APIDocumentation {
            version: self.config.api_version.clone(),
            endpoints: vec![
                EndpointDoc {
                    method: "GET".to_string(),
                    path: "/v1/surfaces".to_string(),
                    description: "List available surfaces".to_string(),
                    permission: "read_market_data".to_string(),
                },
                EndpointDoc {
                    method: "GET".to_string(),
                    path: "/v1/surfaces/{id}".to_string(),
                    description: "Get surface details".to_string(),
                    permission: "read_market_data".to_string(),
                },
                EndpointDoc {
                    method: "GET".to_string(),
                    path: "/v1/market-data/{surface_id}".to_string(),
                    description: "Get market data for surface".to_string(),
                    permission: "read_market_data".to_string(),
                },
                EndpointDoc {
                    method: "POST".to_string(),
                    path: "/v1/orders".to_string(),
                    description: "Place a new order".to_string(),
                    permission: "place_orders".to_string(),
                },
                EndpointDoc {
                    method: "DELETE".to_string(),
                    path: "/v1/orders/{id}".to_string(),
                    description: "Cancel an order".to_string(),
                    permission: "cancel_orders".to_string(),
                },
                EndpointDoc {
                    method: "GET".to_string(),
                    path: "/v1/portfolio".to_string(),
                    description: "Get portfolio positions".to_string(),
                    permission: "view_portfolio".to_string(),
                },
            ],
            rate_limits: self.config.default_rate_limits.clone(),
        }
    }
}

impl Default for BrokerAPIManager {
    fn default() -> Self {
        Self::new(BrokerAPIConfig::default())
    }
}

/// API documentation
#[derive(Debug, Clone)]
pub struct APIDocumentation {
    pub version: String,
    pub endpoints: Vec<EndpointDoc>,
    pub rate_limits: ClientRateLimits,
}

/// Endpoint documentation
#[derive(Debug, Clone)]
pub struct EndpointDoc {
    pub method: String,
    pub path: String,
    pub description: String,
    pub permission: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_client(id: &str) -> BrokerAPIClient {
        BrokerAPIClient {
            client_id: id.to_string(),
            name: "Test Client".to_string(),
            api_key_prefix: "test_".to_string(),
            api_key_hash: format!("hash_test_key_{}", id),
            allowed_surfaces: vec!["SURFACE-001".to_string(), "SURFACE-002".to_string()],
            rate_limits: ClientRateLimits::default(),
            webhook_endpoints: vec![],
            permissions: ClientPermissions::default(),
            status: ClientStatus::Active,
            api_version: "v1".to_string(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            last_activity: None,
        }
    }

    #[tokio::test]
    async fn test_manager_creation() {
        let manager = BrokerAPIManager::new(BrokerAPIConfig::default());
        let clients = manager.get_all_clients().await;
        assert!(clients.is_empty());
    }

    #[tokio::test]
    async fn test_register_client() {
        let manager = BrokerAPIManager::new(BrokerAPIConfig::default());
        let client = create_test_client("CLIENT-001");

        manager.register_client(client).await.unwrap();

        let retrieved = manager.get_client("CLIENT-001").await.unwrap();
        assert_eq!(retrieved.client_id, "CLIENT-001");
    }

    #[tokio::test]
    async fn test_validate_api_key() {
        let manager = BrokerAPIManager::new(BrokerAPIConfig::default());
        let client = create_test_client("CLIENT-001");
        manager.register_client(client).await.unwrap();

        let validated = manager.validate_api_key("test_key_CLIENT-001").await;
        assert!(validated.is_some());

        let invalid = manager.validate_api_key("invalid_key").await;
        assert!(invalid.is_none());
    }

    #[tokio::test]
    async fn test_check_permission() {
        let manager = BrokerAPIManager::new(BrokerAPIConfig::default());
        let client = create_test_client("CLIENT-001");
        manager.register_client(client).await.unwrap();

        assert!(
            manager
                .check_permission("CLIENT-001", "read_market_data")
                .await
        );
        assert!(manager.check_permission("CLIENT-001", "place_orders").await);
        assert!(!manager.check_permission("CLIENT-001", "admin").await);
    }

    #[tokio::test]
    async fn test_check_surface_access() {
        let manager = BrokerAPIManager::new(BrokerAPIConfig::default());
        let client = create_test_client("CLIENT-001");
        manager.register_client(client).await.unwrap();

        assert!(
            manager
                .check_surface_access("CLIENT-001", "SURFACE-001")
                .await
        );
        assert!(
            !manager
                .check_surface_access("CLIENT-001", "SURFACE-999")
                .await
        );
    }

    #[tokio::test]
    async fn test_rate_limiter() {
        let limits = ClientRateLimits {
            requests_per_second: 2,
            requests_per_minute: 5,
            ..Default::default()
        };

        let mut limiter = RateLimiter::new("test", limits);

        // First 2 should pass
        assert!(matches!(
            limiter.check_request(),
            RateLimitResult::Allowed { .. }
        ));
        assert!(matches!(
            limiter.check_request(),
            RateLimitResult::Allowed { .. }
        ));

        // 3rd should be rate limited
        assert!(matches!(
            limiter.check_request(),
            RateLimitResult::Exceeded { .. }
        ));
    }

    #[tokio::test]
    async fn test_record_request() {
        let manager = BrokerAPIManager::new(BrokerAPIConfig::default());
        let client = create_test_client("CLIENT-001");
        manager.register_client(client).await.unwrap();

        manager.record_request("CLIENT-001", true, 50.0).await;
        manager.record_request("CLIENT-001", true, 100.0).await;
        manager.record_request("CLIENT-001", false, 200.0).await;

        let metrics = manager.get_usage_metrics("CLIENT-001").await.unwrap();
        assert_eq!(metrics.total_requests, 3);
        assert_eq!(metrics.successful_requests, 2);
        assert_eq!(metrics.failed_requests, 1);
    }

    #[tokio::test]
    async fn test_webhook_manager() {
        let manager = WebhookManager::new();

        let delivery = PendingDelivery {
            delivery_id: uuid::Uuid::new_v4(),
            endpoint_id: uuid::Uuid::new_v4(),
            client_id: "CLIENT-001".to_string(),
            payload: WebhookPayload {
                event_id: uuid::Uuid::new_v4(),
                event_type: WebhookEvent::OrderFilled,
                timestamp: Utc::now(),
                data: serde_json::json!({}),
                signature: "sig".to_string(),
            },
            attempt: 1,
            next_attempt: Utc::now(),
            created_at: Utc::now(),
        };

        manager.queue_delivery(delivery.clone()).await;

        let pending = manager.get_pending().await;
        assert_eq!(pending.len(), 1);

        manager
            .record_delivery(delivery.delivery_id, true, None)
            .await;

        let pending = manager.get_pending().await;
        assert!(pending.is_empty());

        let history = manager.get_history("CLIENT-001", 10).await;
        assert_eq!(history.len(), 1);
    }

    #[tokio::test]
    async fn test_api_docs() {
        let manager = BrokerAPIManager::new(BrokerAPIConfig::default());
        let docs = manager.get_api_docs();

        assert_eq!(docs.version, "v1");
        assert!(!docs.endpoints.is_empty());
    }

    #[tokio::test]
    async fn test_update_client_status() {
        let manager = BrokerAPIManager::new(BrokerAPIConfig::default());
        let client = create_test_client("CLIENT-001");
        manager.register_client(client).await.unwrap();

        manager
            .update_client_status("CLIENT-001", ClientStatus::Suspended)
            .await
            .unwrap();

        let updated = manager.get_client("CLIENT-001").await.unwrap();
        assert_eq!(updated.status, ClientStatus::Suspended);
    }
}
