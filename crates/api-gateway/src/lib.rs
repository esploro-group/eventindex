//! API Gateway - CFO/CRO Terminal Backend
//!
//! Provides the HTTP/WebSocket API for the EventIndex terminal, including:
//! - Portfolio management and position tracking
//! - CRR (Calendar-Risk Reduction) metrics
//! - Order submission and management
//! - Real-time updates via WebSocket
//! - Bearer-token authentication and role-based access control

use anyhow::Result;
use async_trait::async_trait;
use eventindex_shared::{HealthStatus, Module};
use std::sync::Arc;
use tracing::info;

pub mod analytics_handlers;
pub mod auth;
pub mod events;
pub mod handlers;
pub mod portfolio;
pub mod router;
pub mod types;

pub use analytics_handlers::AnalyticsState;
pub use auth::{
    AuthConfigError, AuthError, AuthInfo, Authenticator, PermissionRequirement, Session,
    SessionStore, StaticTokens,
};
pub use events::{EventCalendar, EventsError, ScheduledEvent};
pub use handlers::AppState;
pub use portfolio::{HedgerProfile, PortfolioService};
pub use router::{
    check_bind, create_analytics_router, create_analytics_router_with, create_combined_router,
    create_combined_router_with, create_router, create_router_with, parse_cors_origin, ApiSecurity,
    ServerConfig,
};
pub use types::*;

/// API Gateway configuration
#[derive(Debug, Clone)]
pub struct ApiGatewayConfig {
    /// Server bind host
    pub host: String,
    /// Server bind port
    pub port: u16,
    /// Session timeout in hours
    pub session_timeout_hours: i64,
}

impl Default for ApiGatewayConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 8080,
            session_timeout_hours: 8,
        }
    }
}

/// API Gateway module
pub struct ApiGateway {
    name: String,
    running: bool,
    config: ApiGatewayConfig,
    session_store: Arc<SessionStore>,
}

impl ApiGateway {
    pub fn new() -> Self {
        Self {
            name: "api-gateway".to_string(),
            running: false,
            config: ApiGatewayConfig::default(),
            session_store: Arc::new(SessionStore::new()),
        }
    }

    pub fn with_config(config: ApiGatewayConfig) -> Self {
        Self {
            name: "api-gateway".to_string(),
            running: false,
            config,
            session_store: Arc::new(SessionStore::new()),
        }
    }

    /// Get the session store
    pub fn session_store(&self) -> Arc<SessionStore> {
        Arc::clone(&self.session_store)
    }

    /// Get the server bind address
    pub fn bind_addr(&self) -> String {
        format!("{}:{}", self.config.host, self.config.port)
    }

    /// Create the application router
    pub fn router(&self) -> axum::Router {
        create_router(Arc::new(AppState::new()))
    }
}

impl Default for ApiGateway {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Module for ApiGateway {
    fn name(&self) -> &str {
        &self.name
    }

    async fn start(&mut self) -> Result<()> {
        info!("Starting API Gateway module on {}", self.bind_addr());

        // In a real implementation, we would start the HTTP server here
        // For now, just mark as running
        self.running = true;

        info!("API Gateway module started");
        Ok(())
    }

    async fn stop(&mut self) -> Result<()> {
        info!("Stopping API Gateway module");
        self.running = false;
        info!("API Gateway module stopped");
        Ok(())
    }

    async fn health_check(&self) -> Result<HealthStatus> {
        if self.running {
            Ok(HealthStatus {
                is_healthy: true,
                message: format!("API Gateway running on {}", self.bind_addr()),
            })
        } else {
            Ok(HealthStatus {
                is_healthy: false,
                message: "API Gateway is stopped".to_string(),
            })
        }
    }

    fn is_running(&self) -> bool {
        self.running
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_api_gateway_lifecycle() {
        let mut gateway = ApiGateway::new();

        assert_eq!(gateway.name(), "api-gateway");
        assert!(!gateway.is_running());

        gateway.start().await.unwrap();
        assert!(gateway.is_running());

        let health = gateway.health_check().await.unwrap();
        assert!(health.is_healthy);

        gateway.stop().await.unwrap();
        assert!(!gateway.is_running());
    }

    #[test]
    fn test_config_default() {
        let config = ApiGatewayConfig::default();
        assert_eq!(config.host, "127.0.0.1");
        assert_eq!(config.port, 8080);
    }

    #[test]
    fn test_bind_addr() {
        let gateway = ApiGateway::new();
        assert_eq!(gateway.bind_addr(), "127.0.0.1:8080");
    }
}
