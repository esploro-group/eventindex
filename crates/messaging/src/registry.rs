use crate::types::*;
use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{debug, info, warn};

/// Registered module information
#[derive(Debug, Clone)]
pub struct RegisteredModule {
    pub name: String,
    pub module_type: ModuleType,
    pub address: String,
    pub capabilities: Vec<String>,
    pub registered_at: DateTime<Utc>,
    pub last_heartbeat: DateTime<Utc>,
    pub healthy: bool,
}

/// Module registry for service discovery
pub struct ModuleRegistry {
    modules: Arc<RwLock<HashMap<String, RegisteredModule>>>,
    /// Health check timeout in seconds
    health_timeout_seconds: i64,
}

impl ModuleRegistry {
    pub fn new() -> Self {
        Self {
            modules: Arc::new(RwLock::new(HashMap::new())),
            health_timeout_seconds: 30,
        }
    }

    pub fn with_health_timeout(mut self, timeout_seconds: i64) -> Self {
        self.health_timeout_seconds = timeout_seconds;
        self
    }

    /// Register a new module
    pub async fn register(
        &self,
        request: ModuleRegistrationRequest,
    ) -> Result<ModuleRegistrationResponse> {
        let mut modules = self.modules.write().await;

        // Check if module already exists
        if modules.contains_key(&request.module_name) {
            return Ok(ModuleRegistrationResponse {
                success: false,
                assigned_id: None,
                message: format!("Module '{}' already registered", request.module_name),
            });
        }

        let now = Utc::now();
        let module = RegisteredModule {
            name: request.module_name.clone(),
            module_type: request.module_type,
            address: request.address.clone(),
            capabilities: request.capabilities.clone(),
            registered_at: now,
            last_heartbeat: now,
            healthy: true,
        };

        let assigned_id = format!("{}_{}", request.module_name, uuid::Uuid::new_v4());
        modules.insert(request.module_name.clone(), module);

        info!(
            module = %request.module_name,
            address = %request.address,
            "Module registered"
        );

        Ok(ModuleRegistrationResponse {
            success: true,
            assigned_id: Some(assigned_id),
            message: "Module registered successfully".to_string(),
        })
    }

    /// Unregister a module
    pub async fn unregister(&self, module_name: &str) -> Result<()> {
        let mut modules = self.modules.write().await;

        if modules.remove(module_name).is_some() {
            info!(module = %module_name, "Module unregistered");
            Ok(())
        } else {
            Err(anyhow!("Module '{}' not found", module_name))
        }
    }

    /// Update heartbeat for a module
    pub async fn heartbeat(&self, module_name: &str) -> Result<()> {
        let mut modules = self.modules.write().await;

        if let Some(module) = modules.get_mut(module_name) {
            module.last_heartbeat = Utc::now();
            module.healthy = true;
            debug!(module = %module_name, "Heartbeat received");
            Ok(())
        } else {
            Err(anyhow!("Module '{}' not found", module_name))
        }
    }

    /// Update module health status
    pub async fn update_health(&self, module_name: &str, healthy: bool) -> Result<()> {
        let mut modules = self.modules.write().await;

        if let Some(module) = modules.get_mut(module_name) {
            module.healthy = healthy;
            module.last_heartbeat = Utc::now();
            Ok(())
        } else {
            Err(anyhow!("Module '{}' not found", module_name))
        }
    }

    /// Get a module by name
    pub async fn get(&self, module_name: &str) -> Option<RegisteredModule> {
        self.modules.read().await.get(module_name).cloned()
    }

    /// Get module by type (returns first matching)
    pub async fn get_by_type(&self, module_type: ModuleType) -> Option<RegisteredModule> {
        self.modules
            .read()
            .await
            .values()
            .find(|m| m.module_type == module_type && m.healthy)
            .cloned()
    }

    /// Get all modules of a type
    pub async fn get_all_by_type(&self, module_type: ModuleType) -> Vec<RegisteredModule> {
        self.modules
            .read()
            .await
            .values()
            .filter(|m| m.module_type == module_type)
            .cloned()
            .collect()
    }

    /// Get all healthy modules
    pub async fn get_healthy(&self) -> Vec<RegisteredModule> {
        self.modules
            .read()
            .await
            .values()
            .filter(|m| m.healthy)
            .cloned()
            .collect()
    }

    /// Get all registered modules
    pub async fn list(&self) -> Vec<RegisteredModule> {
        self.modules.read().await.values().cloned().collect()
    }

    /// Find modules by capability
    pub async fn find_by_capability(&self, capability: &str) -> Vec<RegisteredModule> {
        self.modules
            .read()
            .await
            .values()
            .filter(|m| m.capabilities.iter().any(|c| c == capability))
            .cloned()
            .collect()
    }

    /// Check for stale modules (no heartbeat within timeout)
    pub async fn check_stale(&self) -> Vec<String> {
        let now = Utc::now();
        let mut stale = Vec::new();

        let mut modules = self.modules.write().await;
        for (name, module) in modules.iter_mut() {
            let elapsed = now.signed_duration_since(module.last_heartbeat);
            if elapsed.num_seconds() > self.health_timeout_seconds {
                if module.healthy {
                    module.healthy = false;
                    warn!(
                        module = %name,
                        elapsed_seconds = elapsed.num_seconds(),
                        "Module marked unhealthy (stale)"
                    );
                }
                stale.push(name.clone());
            }
        }

        stale
    }

    /// Remove stale modules
    pub async fn remove_stale(&self) -> Vec<String> {
        let stale = self.check_stale().await;

        let mut modules = self.modules.write().await;
        for name in &stale {
            modules.remove(name);
            info!(module = %name, "Stale module removed");
        }

        stale
    }

    /// Get registry statistics
    pub async fn stats(&self) -> RegistryStats {
        let modules = self.modules.read().await;
        let total = modules.len();
        let healthy = modules.values().filter(|m| m.healthy).count();

        RegistryStats {
            total_modules: total,
            healthy_modules: healthy,
            unhealthy_modules: total - healthy,
        }
    }
}

impl Default for ModuleRegistry {
    fn default() -> Self {
        Self::new()
    }
}

/// Registry statistics
#[derive(Debug, Clone)]
pub struct RegistryStats {
    pub total_modules: usize,
    pub healthy_modules: usize,
    pub unhealthy_modules: usize,
}

/// Service locator for finding and connecting to modules
pub struct ServiceLocator {
    registry: Arc<ModuleRegistry>,
}

impl ServiceLocator {
    pub fn new(registry: Arc<ModuleRegistry>) -> Self {
        Self { registry }
    }

    /// Get the address for a module type (load balances if multiple)
    pub async fn locate(&self, module_type: ModuleType) -> Option<String> {
        self.registry
            .get_by_type(module_type)
            .await
            .map(|m| m.address)
    }

    /// Get all addresses for a module type
    pub async fn locate_all(&self, module_type: ModuleType) -> Vec<String> {
        self.registry
            .get_all_by_type(module_type)
            .await
            .into_iter()
            .filter(|m| m.healthy)
            .map(|m| m.address)
            .collect()
    }

    /// Find a module with specific capability
    pub async fn locate_by_capability(&self, capability: &str) -> Option<String> {
        self.registry
            .find_by_capability(capability)
            .await
            .into_iter()
            .find(|m| m.healthy)
            .map(|m| m.address)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_module_registration() {
        let registry = ModuleRegistry::new();

        let request = ModuleRegistrationRequest {
            module_name: "market-engine".to_string(),
            module_type: ModuleType::MarketEngine,
            address: "tcp://127.0.0.1:5555".to_string(),
            capabilities: vec!["matching".to_string(), "orderbook".to_string()],
        };

        let response = registry.register(request).await.unwrap();
        assert!(response.success);
        assert!(response.assigned_id.is_some());

        // Check module was registered
        let module = registry.get("market-engine").await.unwrap();
        assert_eq!(module.module_type, ModuleType::MarketEngine);
        assert!(module.healthy);
    }

    #[tokio::test]
    async fn test_duplicate_registration() {
        let registry = ModuleRegistry::new();

        let request = ModuleRegistrationRequest {
            module_name: "market-engine".to_string(),
            module_type: ModuleType::MarketEngine,
            address: "tcp://127.0.0.1:5555".to_string(),
            capabilities: vec![],
        };

        // First registration should succeed
        let response = registry.register(request.clone()).await.unwrap();
        assert!(response.success);

        // Second registration should fail
        let response = registry.register(request).await.unwrap();
        assert!(!response.success);
    }

    #[tokio::test]
    async fn test_get_by_type() {
        let registry = ModuleRegistry::new();

        // Register multiple modules
        registry
            .register(ModuleRegistrationRequest {
                module_name: "market-1".to_string(),
                module_type: ModuleType::MarketEngine,
                address: "tcp://127.0.0.1:5555".to_string(),
                capabilities: vec![],
            })
            .await
            .unwrap();

        registry
            .register(ModuleRegistrationRequest {
                module_name: "compliance-1".to_string(),
                module_type: ModuleType::ComplianceRouter,
                address: "tcp://127.0.0.1:5556".to_string(),
                capabilities: vec![],
            })
            .await
            .unwrap();

        // Find by type
        let market = registry.get_by_type(ModuleType::MarketEngine).await;
        assert!(market.is_some());
        assert_eq!(market.unwrap().name, "market-1");

        let compliance = registry.get_by_type(ModuleType::ComplianceRouter).await;
        assert!(compliance.is_some());
    }

    #[tokio::test]
    async fn test_find_by_capability() {
        let registry = ModuleRegistry::new();

        registry
            .register(ModuleRegistrationRequest {
                module_name: "market-engine".to_string(),
                module_type: ModuleType::MarketEngine,
                address: "tcp://127.0.0.1:5555".to_string(),
                capabilities: vec!["matching".to_string(), "orderbook".to_string()],
            })
            .await
            .unwrap();

        let modules = registry.find_by_capability("matching").await;
        assert_eq!(modules.len(), 1);
        assert_eq!(modules[0].name, "market-engine");

        let modules = registry.find_by_capability("unknown").await;
        assert!(modules.is_empty());
    }

    #[tokio::test]
    async fn test_heartbeat_and_health() {
        let registry = ModuleRegistry::new();

        registry
            .register(ModuleRegistrationRequest {
                module_name: "test-module".to_string(),
                module_type: ModuleType::MarketEngine,
                address: "tcp://127.0.0.1:5555".to_string(),
                capabilities: vec![],
            })
            .await
            .unwrap();

        // Initial state should be healthy
        let module = registry.get("test-module").await.unwrap();
        assert!(module.healthy);

        // Update health to false
        registry.update_health("test-module", false).await.unwrap();
        let module = registry.get("test-module").await.unwrap();
        assert!(!module.healthy);

        // Heartbeat should set healthy back to true
        registry.heartbeat("test-module").await.unwrap();
        let module = registry.get("test-module").await.unwrap();
        assert!(module.healthy);
    }

    #[tokio::test]
    async fn test_service_locator() {
        let registry = Arc::new(ModuleRegistry::new());

        registry
            .register(ModuleRegistrationRequest {
                module_name: "market-engine".to_string(),
                module_type: ModuleType::MarketEngine,
                address: "tcp://127.0.0.1:5555".to_string(),
                capabilities: vec!["matching".to_string()],
            })
            .await
            .unwrap();

        let locator = ServiceLocator::new(registry);

        // Locate by type
        let address = locator.locate(ModuleType::MarketEngine).await;
        assert_eq!(address, Some("tcp://127.0.0.1:5555".to_string()));

        // Locate by capability
        let address = locator.locate_by_capability("matching").await;
        assert_eq!(address, Some("tcp://127.0.0.1:5555".to_string()));

        // Unknown type returns None
        let address = locator.locate(ModuleType::Oracle).await;
        assert!(address.is_none());
    }

    #[tokio::test]
    async fn test_registry_stats() {
        let registry = ModuleRegistry::new();

        registry
            .register(ModuleRegistrationRequest {
                module_name: "module-1".to_string(),
                module_type: ModuleType::MarketEngine,
                address: "tcp://127.0.0.1:5555".to_string(),
                capabilities: vec![],
            })
            .await
            .unwrap();

        registry
            .register(ModuleRegistrationRequest {
                module_name: "module-2".to_string(),
                module_type: ModuleType::ComplianceRouter,
                address: "tcp://127.0.0.1:5556".to_string(),
                capabilities: vec![],
            })
            .await
            .unwrap();

        // Mark one unhealthy
        registry.update_health("module-2", false).await.unwrap();

        let stats = registry.stats().await;
        assert_eq!(stats.total_modules, 2);
        assert_eq!(stats.healthy_modules, 1);
        assert_eq!(stats.unhealthy_modules, 1);
    }
}
