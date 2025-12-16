use async_trait::async_trait;
use anyhow::Result;

#[derive(Debug, Clone)]
pub struct HealthStatus {
    pub is_healthy: bool,
    pub message: String,
}

#[async_trait]
pub trait Module: Send + Sync {
    fn name(&self) -> &str;
    
    async fn start(&mut self) -> Result<()>;
    
    async fn stop(&mut self) -> Result<()>;
    
    async fn health_check(&self) -> Result<HealthStatus>;
    
    fn is_running(&self) -> bool;
}
