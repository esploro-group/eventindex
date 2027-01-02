use anyhow::{anyhow, Result};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc, RwLock};
use tokio::time::{interval, Duration};
use tracing::{debug, error, info, warn};

use crate::config::Config;
use crate::keys;
use crate::modules::{Module, ModuleMessage, ModuleRegistry, ModuleStatus};
use eventindex_shared::KeyManager;

/// Central orchestrator that manages all modules and inter-module communication
#[allow(dead_code)]
pub struct Orchestrator {
    config: Arc<Config>,
    modules: Arc<RwLock<HashMap<String, Box<dyn Module>>>>,
    module_registry: ModuleRegistry,
    message_bus: MessageBus,
    key_manager: Arc<KeyManager>,
    shutdown_tx: broadcast::Sender<()>,
    enabled_features: Vec<String>,
}

/// Inter-module message bus using async-nng
#[allow(dead_code)]
pub struct MessageBus {
    control_sender: mpsc::Sender<ModuleMessage>,
    control_receiver: Arc<RwLock<mpsc::Receiver<ModuleMessage>>>,
    broadcast_sender: broadcast::Sender<ModuleMessage>,
}

impl Orchestrator {
    pub async fn new(config: Config, enabled_features: Vec<String>) -> Result<Self> {
        info!(
            "Initializing EventIndex orchestrator with features: {:?}",
            enabled_features
        );

        // Signing keys: from the keystore, or from a seed for tests. A
        // keystore error stops start-up rather than signing with a fresh key.
        let (key_manager, _) =
            keys::load_key_manager(&config.crypto, std::env::var(keys::SEED_ENV).ok())?;
        let key_manager = Arc::new(key_manager);

        // Initialize message bus
        let (control_tx, control_rx) = mpsc::channel(1000);
        let (broadcast_tx, _) = broadcast::channel(1000);

        let message_bus = MessageBus {
            control_sender: control_tx,
            control_receiver: Arc::new(RwLock::new(control_rx)),
            broadcast_sender: broadcast_tx,
        };

        // Initialize shutdown channel
        let (shutdown_tx, _) = broadcast::channel(1);

        // Create module registry
        let module_registry = ModuleRegistry::new();

        let orchestrator = Self {
            config: Arc::new(config),
            modules: Arc::new(RwLock::new(HashMap::new())),
            module_registry,
            message_bus,
            key_manager,
            shutdown_tx,
            enabled_features,
        };

        // Initialize enabled modules
        orchestrator.initialize_modules().await?;

        Ok(orchestrator)
    }

    async fn initialize_modules(&self) -> Result<()> {
        let modules = self.modules.write().await;
        #[allow(unused_mut)]
        let mut modules = modules;

        for feature in &self.enabled_features {
            match feature.as_str() {
                "orchestrator" => {
                    // Orchestrator is always enabled
                    continue;
                }
                #[cfg(feature = "market-engine")]
                "market-engine" => {
                    info!("Initializing market engine module");
                    let module = self
                        .module_registry
                        .create_market_engine(self.config.clone(), self.key_manager.clone())
                        .await?;
                    modules.insert("market-engine".to_string(), module);
                }
                #[cfg(feature = "compliance-router")]
                "compliance-router" => {
                    info!("Initializing compliance router module");
                    let module = self
                        .module_registry
                        .create_compliance_router(self.config.clone(), self.key_manager.clone())
                        .await?;
                    modules.insert("compliance-router".to_string(), module);
                }
                #[cfg(feature = "oracle")]
                "oracle" => {
                    info!("Initializing oracle module");
                    let module = self
                        .module_registry
                        .create_oracle(self.config.clone(), self.key_manager.clone())
                        .await?;
                    modules.insert("oracle".to_string(), module);
                }
                #[cfg(feature = "data-engine")]
                "data-engine" => {
                    info!("Initializing data engine module");
                    let module = self
                        .module_registry
                        .create_data_engine(self.config.clone(), self.key_manager.clone())
                        .await?;
                    modules.insert("data-engine".to_string(), module);
                }
                #[cfg(feature = "api-gateway")]
                "api-gateway" => {
                    info!("Initializing API gateway module");
                    let module = self
                        .module_registry
                        .create_api_gateway(self.config.clone(), self.key_manager.clone())
                        .await?;
                    modules.insert("api-gateway".to_string(), module);
                }
                #[cfg(feature = "audit")]
                "audit" => {
                    info!("Initializing audit module");
                    let module = self
                        .module_registry
                        .create_audit(self.config.clone(), self.key_manager.clone())
                        .await?;
                    modules.insert("audit".to_string(), module);
                }
                #[cfg(feature = "reporting")]
                "reporting" => {
                    info!("Initializing reporting module");
                    let module = self
                        .module_registry
                        .create_reporting(self.config.clone(), self.key_manager.clone())
                        .await?;
                    modules.insert("reporting".to_string(), module);
                }
                unknown => {
                    warn!("Unknown feature: {}", unknown);
                }
            }
        }

        info!("Initialized {} modules", modules.len());
        Ok(())
    }

    pub async fn run(self) -> Result<()> {
        info!("Starting EventIndex orchestrator");

        // Start all modules
        self.start_modules().await?;

        // Start health check task
        let health_check_handle = self.spawn_health_check_task();

        // Start message routing task
        let message_routing_handle = self.spawn_message_routing_task();

        // Wait for shutdown signal
        let mut shutdown_rx = self.shutdown_tx.subscribe();

        // Setup Ctrl+C handler
        let shutdown_tx = self.shutdown_tx.clone();
        tokio::spawn(async move {
            tokio::signal::ctrl_c()
                .await
                .expect("Failed to listen for Ctrl+C");
            info!("Received shutdown signal");
            let _ = shutdown_tx.send(());
        });

        // Wait for shutdown
        let _ = shutdown_rx.recv().await;
        info!("Shutting down orchestrator");

        // Stop modules gracefully
        self.stop_modules().await?;

        // Cancel background tasks
        health_check_handle.abort();
        message_routing_handle.abort();

        info!("EventIndex orchestrator stopped");
        Ok(())
    }

    async fn start_modules(&self) -> Result<()> {
        let modules = self.modules.read().await;

        for (name, module) in modules.iter() {
            info!("Starting module: {}", name);
            match module.start().await {
                Ok(_) => info!("Module {} started successfully", name),
                Err(e) => {
                    error!("Failed to start module {}: {}", name, e);
                    return Err(e);
                }
            }
        }

        Ok(())
    }

    async fn stop_modules(&self) -> Result<()> {
        let modules = self.modules.read().await;

        for (name, module) in modules.iter() {
            info!("Stopping module: {}", name);
            match module.stop().await {
                Ok(_) => info!("Module {} stopped successfully", name),
                Err(e) => warn!("Error stopping module {}: {}", name, e),
            }
        }

        Ok(())
    }

    fn spawn_health_check_task(&self) -> tokio::task::JoinHandle<()> {
        let modules = self.modules.clone();
        let interval_secs = self.config.system.health_check_interval_secs;
        let mut shutdown_rx = self.shutdown_tx.subscribe();

        tokio::spawn(async move {
            let mut interval = interval(Duration::from_secs(interval_secs));

            loop {
                tokio::select! {
                    _ = interval.tick() => {
                        Self::perform_health_check(&modules).await;
                    }
                    _ = shutdown_rx.recv() => {
                        debug!("Health check task shutting down");
                        break;
                    }
                }
            }
        })
    }

    async fn perform_health_check(modules: &Arc<RwLock<HashMap<String, Box<dyn Module>>>>) {
        let modules = modules.read().await;
        let mut unhealthy_modules = Vec::new();

        for (name, module) in modules.iter() {
            match module.health_check().await {
                Ok(status) => match status {
                    ModuleStatus::Healthy => {
                        debug!("Module {} is healthy", name);
                    }
                    ModuleStatus::Degraded => {
                        warn!("Module {} is degraded", name);
                    }
                    ModuleStatus::Unhealthy => {
                        error!("Module {} is unhealthy", name);
                        unhealthy_modules.push(name);
                    }
                },
                Err(e) => {
                    error!("Health check failed for module {}: {}", name, e);
                    unhealthy_modules.push(name);
                }
            }
        }

        if !unhealthy_modules.is_empty() {
            warn!("Unhealthy modules detected: {:?}", unhealthy_modules);
            // TODO: Implement recovery strategies
        }
    }

    fn spawn_message_routing_task(&self) -> tokio::task::JoinHandle<()> {
        let control_receiver = self.message_bus.control_receiver.clone();
        let modules = self.modules.clone();
        let mut shutdown_rx = self.shutdown_tx.subscribe();

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    message = async {
                        let mut rx = control_receiver.write().await;
                        rx.recv().await
                    } => {
                        if let Some(msg) = message {
                            Self::route_message(&modules, msg).await;
                        }
                    }
                    _ = shutdown_rx.recv() => {
                        debug!("Message routing task shutting down");
                        break;
                    }
                }
            }
        })
    }

    async fn route_message(
        modules: &Arc<RwLock<HashMap<String, Box<dyn Module>>>>,
        message: ModuleMessage,
    ) {
        let modules = modules.read().await;

        // Route message to appropriate module(s)
        match message.target.clone() {
            Some(target) => {
                if let Some(module) = modules.get(&target) {
                    if let Err(e) = module.handle_message(message).await {
                        error!("Module {} failed to handle message: {}", target, e);
                    }
                } else {
                    warn!("Message target module not found: {}", target);
                }
            }
            None => {
                // Broadcast to all modules
                for (name, module) in modules.iter() {
                    if let Err(e) = module.handle_message(message.clone()).await {
                        warn!("Module {} failed to handle broadcast message: {}", name, e);
                    }
                }
            }
        }
    }

    /// Send a message to a specific module
    #[allow(dead_code)]
    pub async fn send_message(&self, message: ModuleMessage) -> Result<()> {
        self.message_bus
            .control_sender
            .send(message)
            .await
            .map_err(|e| anyhow!("Failed to send message: {}", e))
    }

    /// Broadcast a message to all modules
    #[allow(dead_code)]
    pub async fn broadcast_message(&self, message: ModuleMessage) -> Result<()> {
        self.message_bus
            .broadcast_sender
            .send(message)
            .map_err(|e| anyhow!("Failed to broadcast message: {}", e))?;

        Ok(())
    }

    /// Get status of all modules
    #[allow(dead_code)]
    pub async fn get_module_status(&self) -> HashMap<String, ModuleStatus> {
        let modules = self.modules.read().await;
        let mut status = HashMap::new();

        for (name, module) in modules.iter() {
            let module_status = module
                .health_check()
                .await
                .unwrap_or(ModuleStatus::Unhealthy);
            status.insert(name.clone(), module_status);
        }

        status
    }

    /// The signing keys modules were given.
    #[allow(dead_code)]
    pub fn key_manager(&self) -> &Arc<KeyManager> {
        &self.key_manager
    }

    /// Gracefully shutdown the orchestrator
    #[allow(dead_code)]
    pub async fn shutdown(&self) -> Result<()> {
        info!("Initiating graceful shutdown");
        let _ = self.shutdown_tx.send(());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn test_config(dir: &tempfile::TempDir) -> Config {
        let mut config = Config::default();
        config.crypto.keystore_path = dir.path().join("keys").to_string_lossy().into_owned();
        config
    }

    #[tokio::test]
    async fn test_orchestrator_initialization() {
        let dir = tempfile::tempdir().unwrap();
        let features = vec!["orchestrator".to_string()];

        let orchestrator = Orchestrator::new(test_config(&dir), features).await;
        assert!(orchestrator.is_ok());
    }

    #[tokio::test]
    async fn test_health_check() {
        let dir = tempfile::tempdir().unwrap();
        let features = vec!["orchestrator".to_string()];

        let orchestrator = Orchestrator::new(test_config(&dir), features)
            .await
            .unwrap();
        let status = orchestrator.get_module_status().await;
        assert!(status.is_empty()); // No modules enabled except orchestrator
    }

    #[tokio::test]
    async fn restart_with_same_keystore_reuses_keys() {
        let dir = tempfile::tempdir().unwrap();
        let features = vec!["orchestrator".to_string()];
        let first = Orchestrator::new(test_config(&dir), features.clone())
            .await
            .unwrap();
        let first_keys = first.key_manager().clone();
        drop(first);
        let second = Orchestrator::new(test_config(&dir), features)
            .await
            .unwrap();
        for domain in eventindex_shared::KEY_DOMAINS {
            assert_eq!(
                first_keys.get_keypair(domain).unwrap().public_key_bytes(),
                second
                    .key_manager()
                    .get_keypair(domain)
                    .unwrap()
                    .public_key_bytes()
            );
        }
    }
}
