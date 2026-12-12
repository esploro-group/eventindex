//! Messaging infrastructure for EventIndex
//!
//! This crate provides async-nng based messaging patterns:
//! - Request/Reply for control plane operations
//! - Pub/Sub for market data distribution
//! - Module registry for service discovery
//!
//! # Example
//!
//! ```ignore
//! use messaging::{ChannelBuilder, ControlMessage, HealthCheckRequest};
//!
//! // Create a request client
//! let client = ChannelBuilder::new()
//!     .with_timeout(5000)
//!     .build_req_client("tcp://127.0.0.1:5555")?;
//!
//! // Send a health check request
//! let request = ControlMessage::HealthCheck(HealthCheckRequest {
//!     include_details: true,
//! });
//! let response = client.send_control(request)?;
//! ```

pub mod channels;
pub mod registry;
pub mod types;

pub use channels::*;
pub use registry::*;
pub use types::*;

use anyhow::Result;
use async_trait::async_trait;
use eventindex_shared::{HealthStatus, Module};
use std::sync::Arc;
use tracing::info;

/// Messaging module that manages the communication infrastructure
pub struct MessagingModule {
    name: String,
    running: bool,
    registry: Arc<ModuleRegistry>,
    config: MessagingConfig,
}

/// Configuration for the messaging module
#[derive(Debug, Clone)]
pub struct MessagingConfig {
    /// Address for the control plane (Req/Rep)
    pub control_address: String,
    /// Address for market data (Pub/Sub)
    pub market_data_address: String,
    /// Address for the registry service
    pub registry_address: String,
    /// Channel configuration
    pub channel_config: ChannelConfig,
}

impl Default for MessagingConfig {
    fn default() -> Self {
        Self {
            control_address: "tcp://127.0.0.1:5555".to_string(),
            market_data_address: "tcp://127.0.0.1:5556".to_string(),
            registry_address: "tcp://127.0.0.1:5557".to_string(),
            channel_config: ChannelConfig::default(),
        }
    }
}

impl MessagingModule {
    pub fn new(config: MessagingConfig) -> Self {
        Self {
            name: "messaging".to_string(),
            running: false,
            registry: Arc::new(ModuleRegistry::new()),
            config,
        }
    }

    /// Get reference to the module registry
    pub fn registry(&self) -> Arc<ModuleRegistry> {
        Arc::clone(&self.registry)
    }

    /// Get the messaging configuration
    pub fn config(&self) -> &MessagingConfig {
        &self.config
    }

    /// Create a service locator for this messaging instance
    pub fn service_locator(&self) -> ServiceLocator {
        ServiceLocator::new(Arc::clone(&self.registry))
    }

    /// Create a new request client for control plane
    pub fn create_control_client(&self) -> Result<ReqClient> {
        ReqClient::new(
            &self.config.control_address,
            self.config.channel_config.clone(),
        )
    }

    /// Create a new reply server for control plane
    pub fn create_control_server(&self) -> Result<RepServer> {
        RepServer::new(
            &self.config.control_address,
            self.config.channel_config.clone(),
        )
    }

    /// Create a new publisher for market data
    pub fn create_market_data_publisher(&self) -> Result<Publisher> {
        Publisher::new(
            &self.config.market_data_address,
            self.config.channel_config.clone(),
        )
    }

    /// Create a new subscriber for market data
    pub fn create_market_data_subscriber(&self) -> Result<Subscriber> {
        Subscriber::new(
            &self.config.market_data_address,
            self.config.channel_config.clone(),
        )
    }
}

impl Default for MessagingModule {
    fn default() -> Self {
        Self::new(MessagingConfig::default())
    }
}

#[async_trait]
impl Module for MessagingModule {
    fn name(&self) -> &str {
        &self.name
    }

    async fn start(&mut self) -> Result<()> {
        info!("Starting Messaging module");
        self.running = true;
        Ok(())
    }

    async fn stop(&mut self) -> Result<()> {
        info!("Stopping Messaging module");
        self.running = false;
        Ok(())
    }

    async fn health_check(&self) -> Result<HealthStatus> {
        let stats = self.registry.stats().await;

        if self.running {
            Ok(HealthStatus {
                is_healthy: true,
                message: format!(
                    "Messaging is running. Registry: {} modules ({} healthy)",
                    stats.total_modules, stats.healthy_modules
                ),
            })
        } else {
            Ok(HealthStatus {
                is_healthy: false,
                message: "Messaging is stopped".to_string(),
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
    async fn test_messaging_module_lifecycle() {
        let mut module = MessagingModule::default();

        assert!(!module.is_running());

        module.start().await.unwrap();
        assert!(module.is_running());

        let health = module.health_check().await.unwrap();
        assert!(health.is_healthy);

        module.stop().await.unwrap();
        assert!(!module.is_running());
    }

    #[tokio::test]
    async fn test_registry_integration() {
        let module = MessagingModule::default();
        let registry = module.registry();

        // Register a test module
        registry
            .register(ModuleRegistrationRequest {
                module_name: "test-market".to_string(),
                module_type: ModuleType::MarketEngine,
                address: "tcp://127.0.0.1:5555".to_string(),
                capabilities: vec!["matching".to_string()],
            })
            .await
            .unwrap();

        // Verify through service locator
        let locator = module.service_locator();
        let address = locator.locate(ModuleType::MarketEngine).await;
        assert_eq!(address, Some("tcp://127.0.0.1:5555".to_string()));
    }
}
