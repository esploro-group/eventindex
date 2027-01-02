use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Base trait that all modules must implement
#[allow(dead_code)]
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

#[allow(dead_code)]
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

/// Adapts a crate-level [`eventindex_shared::Module`] (which takes `&mut self`)
/// to the orchestrator's [`Module`] trait (which takes `&self`).
#[allow(dead_code)]
pub struct SharedModuleAdapter<M> {
    name: String,
    inner: tokio::sync::Mutex<M>,
}

#[allow(dead_code)]
impl<M: eventindex_shared::Module + 'static> SharedModuleAdapter<M> {
    pub fn new(inner: M) -> Self {
        Self {
            name: inner.name().to_string(),
            inner: tokio::sync::Mutex::new(inner),
        }
    }

    pub fn boxed(inner: M) -> Box<dyn Module> {
        Box::new(Self::new(inner))
    }
}

#[async_trait]
impl<M: eventindex_shared::Module + 'static> Module for SharedModuleAdapter<M> {
    async fn start(&self) -> Result<()> {
        self.inner.lock().await.start().await
    }

    async fn stop(&self) -> Result<()> {
        self.inner.lock().await.stop().await
    }

    async fn health_check(&self) -> Result<ModuleStatus> {
        let status = self.inner.lock().await.health_check().await?;
        Ok(if status.is_healthy {
            ModuleStatus::Healthy
        } else {
            ModuleStatus::Unhealthy
        })
    }

    async fn handle_message(&self, _message: ModuleMessage) -> Result<()> {
        // Crate-level modules do not consume orchestrator messages yet.
        Ok(())
    }

    fn name(&self) -> &str {
        &self.name
    }
}

/// Adapts the market engine's own lifecycle trait to the orchestrator's [`Module`].
#[cfg(feature = "market-engine")]
struct MarketEngineAdapter(market_engine::MarketEngineModule);

#[cfg(feature = "market-engine")]
#[async_trait]
impl Module for MarketEngineAdapter {
    async fn start(&self) -> Result<()> {
        market_engine::EngineModule::start(&self.0).await
    }

    async fn stop(&self) -> Result<()> {
        market_engine::EngineModule::stop(&self.0).await
    }

    async fn health_check(&self) -> Result<ModuleStatus> {
        Ok(
            match market_engine::EngineModule::health_check(&self.0).await? {
                market_engine::EngineModuleStatus::Healthy => ModuleStatus::Healthy,
                market_engine::EngineModuleStatus::Degraded => ModuleStatus::Degraded,
                market_engine::EngineModuleStatus::Unhealthy => ModuleStatus::Unhealthy,
            },
        )
    }

    async fn handle_message(&self, _message: ModuleMessage) -> Result<()> {
        Ok(())
    }

    fn name(&self) -> &str {
        market_engine::EngineModule::name(&self.0)
    }
}

/// Build the compliance router with the policy defaults extended by
/// `[modules.compliance_router]` from the configuration file.
#[cfg(feature = "compliance-router")]
pub fn build_compliance_router(
    config: &crate::config::Config,
) -> Result<compliance_router::ComplianceRouter> {
    let mut policy = compliance_router::PolicyGraph::new();
    if let Some(c) = &config.modules.compliance_router {
        policy.block_taxonomies(&c.blocked_taxonomies);
        policy
            .block_retail_jurisdictions(&c.blocked_jurisdictions)
            .map_err(|e| anyhow::anyhow!("[modules.compliance_router] {e}"))?;
    }
    Ok(compliance_router::ComplianceRouter::with_policy(policy))
}

/// Registry for creating module instances
pub struct ModuleRegistry;

#[allow(unused_variables)]
impl ModuleRegistry {
    pub fn new() -> Self {
        Self
    }

    #[cfg(feature = "market-engine")]
    pub async fn create_market_engine(
        &self,
        config: std::sync::Arc<crate::config::Config>,
        key_manager: std::sync::Arc<eventindex_shared::KeyManager>,
    ) -> Result<Box<dyn Module>> {
        let engine_config = config
            .modules
            .market_engine
            .as_ref()
            .map(|c| market_engine::MarketEngineConfig {
                tick_size: c.tick_size,
                min_order_quantity: c.min_order_quantity,
                max_order_quantity: c.max_order_quantity,
                order_timeout_secs: c.order_timeout_secs,
                matching_interval_ms: c.matching_interval_ms,
            })
            .unwrap_or_default();
        let module = market_engine::MarketEngineModule::new(engine_config, key_manager).await?;
        Ok(Box::new(MarketEngineAdapter(module)))
    }

    #[cfg(feature = "compliance-router")]
    pub async fn create_compliance_router(
        &self,
        config: std::sync::Arc<crate::config::Config>,
        key_manager: std::sync::Arc<eventindex_shared::KeyManager>,
    ) -> Result<Box<dyn Module>> {
        Ok(SharedModuleAdapter::boxed(build_compliance_router(
            &config,
        )?))
    }

    #[cfg(feature = "oracle")]
    pub async fn create_oracle(
        &self,
        config: std::sync::Arc<crate::config::Config>,
        key_manager: std::sync::Arc<eventindex_shared::KeyManager>,
    ) -> Result<Box<dyn Module>> {
        let mut publishers = oracle::PublisherRegistry::new();
        if let Some(oracle_config) = config.modules.oracle.as_ref() {
            for (source_id, source) in &oracle_config.feed_sources {
                let role = if source.first_party_adjudicator {
                    oracle::PublisherRole::FirstPartyAdjudicator
                } else {
                    oracle::PublisherRole::Standard
                };
                for key in &source.publisher_keys {
                    publishers
                        .register_hex(source_id.clone(), key, role)
                        .map_err(|e| {
                            anyhow::anyhow!(
                                "modules.oracle.feed_sources.{source_id}.publisher_keys: {e}"
                            )
                        })?;
                }
            }
        }
        let oracle_config = oracle::OracleConfig {
            publishers,
            ..Default::default()
        };
        Ok(SharedModuleAdapter::boxed(oracle::Oracle::with_config(
            oracle_config,
        )))
    }

    #[cfg(feature = "data-engine")]
    pub async fn create_data_engine(
        &self,
        config: std::sync::Arc<crate::config::Config>,
        key_manager: std::sync::Arc<eventindex_shared::KeyManager>,
    ) -> Result<Box<dyn Module>> {
        Ok(SharedModuleAdapter::boxed(data_engine::DataEngine::new()))
    }

    #[cfg(feature = "api-gateway")]
    pub async fn create_api_gateway(
        &self,
        config: std::sync::Arc<crate::config::Config>,
        key_manager: std::sync::Arc<eventindex_shared::KeyManager>,
    ) -> Result<Box<dyn Module>> {
        Ok(SharedModuleAdapter::boxed(api_gateway::ApiGateway::new()))
    }

    #[cfg(feature = "audit")]
    pub async fn create_audit(
        &self,
        config: std::sync::Arc<crate::config::Config>,
        key_manager: std::sync::Arc<eventindex_shared::KeyManager>,
    ) -> Result<Box<dyn Module>> {
        Ok(SharedModuleAdapter::boxed(build_audit(&key_manager)?))
    }

    #[cfg(feature = "reporting")]
    pub async fn create_reporting(
        &self,
        config: std::sync::Arc<crate::config::Config>,
        key_manager: std::sync::Arc<eventindex_shared::KeyManager>,
    ) -> Result<Box<dyn Module>> {
        Ok(SharedModuleAdapter::boxed(reporting::ReportingModule::new()))
    }
}

/// The audit module signs with the `audit` key and also trusts the audit
/// keys retired by earlier rotations.
#[cfg(feature = "audit")]
fn build_audit(key_manager: &eventindex_shared::KeyManager) -> Result<audit::Audit> {
    let keypair = key_manager.get_keypair("audit")?;
    Ok(audit::Audit::new()
        .with_signing_key(keypair.signing_key.clone())
        .with_trusted_keys(key_manager.retired_verifying_keys("audit")?.iter().copied()))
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

    #[cfg(feature = "compliance-router")]
    #[test]
    fn compliance_router_uses_configured_blocks() {
        let mut config = crate::config::Config::default();
        let c = config.modules.compliance_router.as_mut().unwrap();
        c.blocked_taxonomies = vec!["Lottery".to_string(), "crime".to_string()];
        c.blocked_jurisdictions = vec!["GB".to_string(), "NZ".to_string()];

        let router = build_compliance_router(&config).unwrap();
        // Configured taxonomies are blocked on top of the defaults.
        assert!(!router.is_taxonomy_allowed("lottery"));
        assert!(!router.is_taxonomy_allowed("crime"));
        assert!(!router.is_taxonomy_allowed("sports"));
        assert!(router.is_taxonomy_allowed("macro"));
        // Configured jurisdictions block retail but keep institutional access.
        assert!(!router.is_jurisdiction_allowed("NZ", true));
        assert!(router.is_jurisdiction_allowed("NZ", false));
        assert!(!router.is_jurisdiction_allowed("GB", true));

        // Without the config entry, lottery is not blocked by the defaults.
        config.modules.compliance_router = None;
        let router = build_compliance_router(&config).unwrap();
        assert!(router.is_taxonomy_allowed("lottery"));
    }

    #[cfg(feature = "compliance-router")]
    #[test]
    fn compliance_router_rejects_non_iso_jurisdictions() {
        let mut config = crate::config::Config::default();
        config
            .modules
            .compliance_router
            .as_mut()
            .unwrap()
            .blocked_jurisdictions = vec!["UK".to_string()];
        let err = build_compliance_router(&config).err().unwrap().to_string();
        assert!(err.contains("GB"), "{err}");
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
