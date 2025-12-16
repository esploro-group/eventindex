use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::config::Config;
use eventindex_shared::{EventIndexError, KeyManager};

/// Base trait that all modules must implement
#[async_trait]
pub trait Module: Send + Sync {
    /// Start the module
    async fn start(&self) -> Result<()>;

    /// Stop the module gracefully
    async fn stop(&self) -> Result<()>;

    /// Check health status of the module
    async fn health_check(&self) -> Result<ModuleStatus>;

    /// Handle inter-module messages
    async fn handle_message(&self, message: ModuleMessage) -> Result<()>;

    /// Get module name
    fn name(&self) -> &str;

    /// Get module version
    fn version(&self) -> &str {
        "0.1.0"
    }
}

/// Module health status
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ModuleStatus {
    Healthy,
    Degraded,
    Unhealthy,
}

/// Inter-module message structure
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleMessage {
    pub id: Uuid,
    pub source: String,
    pub target: Option<String>, // None for broadcast
    pub message_type: ModuleMessageType,
    pub payload: serde_json::Value,
    pub timestamp: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ModuleMessageType {
    // Control messages
    Start,
    Stop,
    HealthCheck,
    Configure,
    
    // Data messages
    OrderPlaced,
    OrderCancelled,
    Trade,
    Quote,
    Settlement,
    
    // Compliance messages
    PolicyUpdate,
    ComplianceCheck,
    
    // Oracle messages
    FeedUpdate,
    ResolutionUpdate,
    
    // Audit messages
    AuditEvent,
    
    // Custom message types
    Custom(String),
}

impl ModuleMessage {
    pub fn new(
        source: impl Into<String>,
        target: Option<String>,
        message_type: ModuleMessageType,
        payload: serde_json::Value,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            source: source.into(),
            target,
            message_type,
            payload,
            timestamp: chrono::Utc::now(),
        }
    }

    pub fn broadcast(
        source: impl Into<String>,
        message_type: ModuleMessageType,
        payload: serde_json::Value,
    ) -> Self {
        Self::new(source, None, message_type, payload)
    }

    pub fn targeted(
        source: impl Into<String>,
        target: impl Into<String>,
        message_type: ModuleMessageType,
        payload: serde_json::Value,
    ) -> Self {
        Self::new(source, Some(target.into()), message_type, payload)
    }
}

/// Registry for creating module instances
pub struct ModuleRegistry;

impl ModuleRegistry {
    pub fn new() -> Self {
        Self
    }

    #[cfg(feature = "market-engine")]
    pub async fn create_market_engine(
        &self,
        config: Arc<Config>,
        key_manager: Arc<KeyManager>,
    ) -> Result<Box<dyn Module>> {
        use market_engine::MarketEngineModule;
        Ok(Box::new(MarketEngineModule::new(config, key_manager).await?))
    }

    #[cfg(feature = "compliance-router")]
    pub async fn create_compliance_router(
        &self,
        config: Arc<Config>,
        key_manager: Arc<KeyManager>,
    ) -> Result<Box<dyn Module>> {
        use compliance_router::ComplianceRouterModule;
        Ok(Box::new(ComplianceRouterModule::new(config, key_manager).await?))
    }

    #[cfg(feature = "oracle")]
    pub async fn create_oracle(
        &self,
        config: Arc<Config>,
        key_manager: Arc<KeyManager>,
    ) -> Result<Box<dyn Module>> {
        use oracle::OracleModule;
        Ok(Box::new(OracleModule::new(config, key_manager).await?))
    }

    #[cfg(feature = "data-engine")]
    pub async fn create_data_engine(
        &self,
        config: Arc<Config>,
        key_manager: Arc<KeyManager>,
    ) -> Result<Box<dyn Module>> {
        use data_engine::DataEngineModule;
        Ok(Box::new(DataEngineModule::new(config, key_manager).await?))
    }

    #[cfg(feature = "api-gateway")]
    pub async fn create_api_gateway(
        &self,
        config: Arc<Config>,
        key_manager: Arc<KeyManager>,
    ) -> Result<Box<dyn Module>> {
        use api_gateway::ApiGatewayModule;
        Ok(Box::new(ApiGatewayModule::new(config, key_manager).await?))
    }

    #[cfg(feature = "audit")]
    pub async fn create_audit(
        &self,
        config: Arc<Config>,
        key_manager: Arc<KeyManager>,
    ) -> Result<Box<dyn Module>> {
        use audit::AuditModule;
        Ok(Box::new(AuditModule::new(config, key_manager).await?))
    }

    #[cfg(feature = "reporting")]
    pub async fn create_reporting(
        &self,
        config: Arc<Config>,
        key_manager: Arc<KeyManager>,
    ) -> Result<Box<dyn Module>> {
        use reporting::ReportingModule;
        Ok(Box::new(ReportingModule::new(config, key_manager).await?))
    }
}

/// Mock module for testing
#[cfg(test)]
pub struct MockModule {
    name: String,
    status: ModuleStatus,
}

#[cfg(test)]
impl MockModule {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            status: ModuleStatus::Healthy,
        }
    }

    pub fn set_status(&mut self, status: ModuleStatus) {
        self.status = status;
    }
}

#[cfg(test)]
#[async_trait]
impl Module for MockModule {
    async fn start(&self) -> Result<()> {
        Ok(())
    }

    async fn stop(&self) -> Result<()> {
        Ok(())
    }

    async fn health_check(&self) -> Result<ModuleStatus> {
        Ok(self.status.clone())
    }

    async fn handle_message(&self, _message: ModuleMessage) -> Result<()> {
        Ok(())
    }

    fn name(&self) -> &str {
        &self.name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_module_message_creation() {
        let msg = ModuleMessage::new(
            "test-source",
            Some("test-target".to_string()),
            ModuleMessageType::HealthCheck,
            serde_json::json!({"test": "data"}),
        );

        assert_eq!(msg.source, "test-source");
        assert_eq!(msg.target, Some("test-target".to_string()));
        assert!(matches!(msg.message_type, ModuleMessageType::HealthCheck));
    }

    #[test]
    fn test_broadcast_message() {
        let msg = ModuleMessage::broadcast(
            "broadcaster",
            ModuleMessageType::Stop,
            serde_json::json!({}),
        );

        assert_eq!(msg.source, "broadcaster");
        assert_eq!(msg.target, None);
    }

    #[tokio::test]
    async fn test_mock_module() {
        let mut mock = MockModule::new("test-module");
        
        assert_eq!(mock.name(), "test-module");
        assert_eq!(mock.health_check().await.unwrap(), ModuleStatus::Healthy);
        
        mock.set_status(ModuleStatus::Degraded);
        assert_eq!(mock.health_check().await.unwrap(), ModuleStatus::Degraded);
        
        assert!(mock.start().await.is_ok());
        assert!(mock.stop().await.is_ok());
    }
}
