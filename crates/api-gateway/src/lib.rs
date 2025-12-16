use async_trait::async_trait;
use anyhow::Result;
use eventindex_shared::{Module, HealthStatus};
use tracing::{info, warn};

pub struct ApiGateway {
    name: String,
    running: bool,
}

impl ApiGateway {
    pub fn new() -> Self {
        Self {
            name: "api-gateway".to_string(),
            running: false,
        }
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
        info!("Starting API Gateway module");
        self.running = true;
        Ok(())
    }
    
    async fn stop(&mut self) -> Result<()> {
        info!("Stopping API Gateway module");
        self.running = false;
        Ok(())
    }
    
    async fn health_check(&self) -> Result<HealthStatus> {
        if self.running {
            Ok(HealthStatus {
                is_healthy: true,
                message: "API Gateway is running".to_string(),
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
