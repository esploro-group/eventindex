//! Venue Gateway - DCM/SEF connectivity with FIX protocol support
//!
//! This crate provides venue connectivity infrastructure for trading operations:
//! - FIX protocol implementation for DCM/SEF venues
//! - Multi-venue adapter pattern (FIX, REST, WebSocket, Proprietary)
//! - Smart order routing with compliance checks
//! - Market data feed normalization
//! - Position reconciliation and settlement
//!
//! # Architecture
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────────┐
//! │                    Venue Gateway Module                          │
//! ├─────────────────────────────────────────────────────────────────┤
//! │  ┌─────────────┐  ┌─────────────┐  ┌─────────────────────────┐ │
//! │  │ Order Router │  │ Market Data │  │   Position Manager      │ │
//! │  │             │  │ Normalizer  │  │                         │ │
//! │  └──────┬──────┘  └──────┬──────┘  └───────────┬─────────────┘ │
//! │         │                │                     │               │
//! │  ┌──────┴────────────────┴─────────────────────┴──────────────┐│
//! │  │                    Compliance Layer                        ││
//! │  │  (Position Limits, Rate Limits, Jurisdiction, MNPI)        ││
//! │  └──────┬────────────────┬─────────────────────┬──────────────┘│
//! │         │                │                     │               │
//! │  ┌──────┴──────┐  ┌──────┴──────┐  ┌──────────┴──────────┐   │
//! │  │ FIX Adapter │  │ REST Adapter│  │ WebSocket Adapter   │   │
//! │  │  (4.2/4.4)  │  │             │  │                     │   │
//! │  └──────┬──────┘  └──────┬──────┘  └──────────┬──────────┘   │
//! │         │                │                     │               │
//! └─────────┼────────────────┼─────────────────────┼───────────────┘
//!           │                │                     │
//!     ┌─────┴─────┐    ┌─────┴─────┐        ┌─────┴─────┐
//!     │   DCM/SEF │    │   REST    │        │  WebSocket│
//!     │   Venues  │    │   Venues  │        │   Feeds   │
//!     └───────────┘    └───────────┘        └───────────┘
//! ```

pub mod adapter;
pub mod market_data;
pub mod router;
pub mod types;

pub use adapter::{
    FIXAdapter, OrderCancelResult, OrderSubmitResult, PositionDiscrepancy, RESTAdapter,
    VenueAdapter,
};
pub use market_data::{MarketDataNormalizer, NormalizedQuote, NormalizedTrade};
pub use router::{ComplianceChecker, OrderRouter, RouteResult};
pub use types::*;

use anyhow::Result;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{info, warn};

/// Venue Gateway Module - manages all venue connections
pub struct VenueGatewayModule {
    /// Venue adapters by venue ID
    adapters: Arc<RwLock<HashMap<VenueId, Arc<dyn VenueAdapter>>>>,
    /// Order router for smart routing
    router: Arc<OrderRouter>,
    /// Market data normalizer
    market_data: Arc<MarketDataNormalizer>,
    /// Module configuration
    config: VenueGatewayConfig,
    /// Module status
    status: Arc<RwLock<ModuleStatus>>,
}

/// Configuration for the Venue Gateway Module
#[derive(Debug, Clone)]
pub struct VenueGatewayConfig {
    /// Maximum concurrent connections per venue
    pub max_connections_per_venue: usize,
    /// Connection timeout in seconds
    pub connection_timeout_secs: u64,
    /// Heartbeat interval in seconds
    pub heartbeat_interval_secs: u64,
    /// Enable automatic reconnection
    pub auto_reconnect: bool,
    /// Maximum reconnection attempts
    pub max_reconnect_attempts: u32,
    /// Enable market data normalization
    pub normalize_market_data: bool,
    /// Enable compliance checks
    pub compliance_enabled: bool,
    /// Enable position reconciliation
    pub reconciliation_enabled: bool,
    /// Reconciliation interval in seconds
    pub reconciliation_interval_secs: u64,
}

impl Default for VenueGatewayConfig {
    fn default() -> Self {
        Self {
            max_connections_per_venue: 5,
            connection_timeout_secs: 30,
            heartbeat_interval_secs: 30,
            auto_reconnect: true,
            max_reconnect_attempts: 3,
            normalize_market_data: true,
            compliance_enabled: true,
            reconciliation_enabled: true,
            reconciliation_interval_secs: 60,
        }
    }
}

/// Status of the venue gateway module
#[derive(Debug, Clone, PartialEq)]
pub enum ModuleStatus {
    /// Module is initializing
    Initializing,
    /// Module is running normally
    Running,
    /// Module is degraded (some venues unavailable)
    Degraded { unavailable_venues: Vec<VenueId> },
    /// Module is stopped
    Stopped,
    /// Module encountered an error
    Error { message: String },
}

impl VenueGatewayModule {
    /// Create a new venue gateway module
    pub fn new(config: VenueGatewayConfig) -> Self {
        let adapters = Arc::new(RwLock::new(HashMap::new()));
        let router = Arc::new(OrderRouter::new());
        let market_data = Arc::new(MarketDataNormalizer::new());

        Self {
            adapters,
            router,
            market_data,
            config,
            status: Arc::new(RwLock::new(ModuleStatus::Initializing)),
        }
    }

    /// Start the venue gateway module
    pub async fn start(&self) -> Result<()> {
        info!("Starting Venue Gateway Module");

        // Connect to all registered venues
        let adapters = self.adapters.read().await;
        let unavailable = Vec::<String>::new();

        for (venue_id, _adapter) in adapters.iter() {
            // Note: In production, we would call adapter.connect() here
            // For now, we just track the venue
            info!("Initializing venue connection: {}", venue_id);
        }

        // Update status
        let mut status = self.status.write().await;
        if unavailable.is_empty() {
            *status = ModuleStatus::Running;
        } else {
            *status = ModuleStatus::Degraded {
                unavailable_venues: unavailable,
            };
        }

        Ok(())
    }

    /// Stop the venue gateway module
    pub async fn stop(&self) -> Result<()> {
        info!("Stopping Venue Gateway Module");

        // Disconnect from all venues
        let adapters = self.adapters.read().await;
        for (venue_id, _adapter) in adapters.iter() {
            // Note: In production, we would call adapter.disconnect() here
            info!("Disconnecting from venue: {}", venue_id);
        }

        let mut status = self.status.write().await;
        *status = ModuleStatus::Stopped;

        Ok(())
    }

    /// Register a venue adapter
    pub async fn register_adapter(&self, adapter: Arc<dyn VenueAdapter>) -> Result<()> {
        let venue_id = adapter.venue_id().to_string();
        info!("Registering venue adapter: {}", venue_id);

        let mut adapters = self.adapters.write().await;
        adapters.insert(venue_id.clone(), adapter);

        // Also register with the router
        // self.router.register_venue(venue_id, adapter.clone()).await?;

        Ok(())
    }

    /// Get a venue adapter by ID
    pub async fn get_adapter(&self, venue_id: &str) -> Option<Arc<dyn VenueAdapter>> {
        let adapters = self.adapters.read().await;
        adapters.get(venue_id).cloned()
    }

    /// Get all connected venues
    pub async fn connected_venues(&self) -> Vec<VenueId> {
        let adapters = self.adapters.read().await;
        adapters
            .iter()
            .filter(|(_, adapter)| adapter.is_connected())
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Get the order router
    pub fn router(&self) -> &Arc<OrderRouter> {
        &self.router
    }

    /// Get the market data normalizer
    pub fn market_data(&self) -> &Arc<MarketDataNormalizer> {
        &self.market_data
    }

    /// Get module status
    pub async fn status(&self) -> ModuleStatus {
        self.status.read().await.clone()
    }

    /// Get module configuration
    pub fn config(&self) -> &VenueGatewayConfig {
        &self.config
    }

    /// Submit an order through the router
    pub async fn submit_order(&self, order: VenueOrder) -> Result<RouteResult> {
        self.router.route_order(order).await
    }

    /// Cancel an order
    pub async fn cancel_order(&self, order_id: OrderId) -> Result<OrderCancelResult> {
        self.router.cancel_order(order_id).await
    }

    /// Get normalized market data quote
    pub async fn get_quote(&self, surface_id: &str) -> Option<NormalizedQuote> {
        self.market_data.get_quote(surface_id).await
    }

    /// Run position reconciliation across all venues
    pub async fn reconcile_positions(&self) -> Result<ReconciliationSummary> {
        let adapters = self.adapters.read().await;
        let mut summary = ReconciliationSummary::default();

        for (venue_id, adapter) in adapters.iter() {
            match adapter.reconcile_positions().await {
                Ok(result) => {
                    summary.venues_reconciled += 1;
                    summary.total_positions += result.matched.len();
                    if !result.discrepancies.is_empty() {
                        summary
                            .discrepancies
                            .insert(venue_id.clone(), result.discrepancies);
                    }
                }
                Err(e) => {
                    warn!("Failed to reconcile positions for {}: {}", venue_id, e);
                    summary.venues_failed += 1;
                    summary.errors.push(format!("{}: {}", venue_id, e));
                }
            }
        }

        Ok(summary)
    }
}

/// Summary of position reconciliation across venues
#[derive(Debug, Default)]
pub struct ReconciliationSummary {
    /// Number of venues successfully reconciled
    pub venues_reconciled: usize,
    /// Number of venues that failed reconciliation
    pub venues_failed: usize,
    /// Total positions reconciled
    pub total_positions: usize,
    /// Discrepancies by venue
    pub discrepancies: HashMap<VenueId, Vec<PositionDiscrepancy>>,
    /// Errors encountered
    pub errors: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_venue_gateway_module_creation() {
        let config = VenueGatewayConfig::default();
        let module = VenueGatewayModule::new(config);

        assert!(matches!(module.status().await, ModuleStatus::Initializing));
    }

    #[tokio::test]
    async fn test_venue_gateway_start_stop() {
        let config = VenueGatewayConfig::default();
        let module = VenueGatewayModule::new(config);

        module.start().await.unwrap();
        assert!(matches!(module.status().await, ModuleStatus::Running));

        module.stop().await.unwrap();
        assert!(matches!(module.status().await, ModuleStatus::Stopped));
    }

    #[tokio::test]
    async fn test_connected_venues_empty() {
        let config = VenueGatewayConfig::default();
        let module = VenueGatewayModule::new(config);

        let venues = module.connected_venues().await;
        assert!(venues.is_empty());
    }

    #[test]
    fn test_config_defaults() {
        let config = VenueGatewayConfig::default();

        assert_eq!(config.max_connections_per_venue, 5);
        assert_eq!(config.connection_timeout_secs, 30);
        assert!(config.auto_reconnect);
        assert!(config.compliance_enabled);
    }
}
