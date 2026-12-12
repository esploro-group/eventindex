//! MM Capital Program
//!
//! Market Maker capital program management including:
//! - MM onboarding and tier management
//! - Quote band enforcement
//! - Inventory monitoring and risk limits
//! - Performance-based rebate engine
//! - Spread credit mechanics
//! - Real-time P&L tracking
//!
//! # Architecture
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────────┐
//! │                    MM Capital Program                            │
//! ├─────────────────────────────────────────────────────────────────┤
//! │  ┌─────────────────┐  ┌─────────────────┐  ┌─────────────────┐ │
//! │  │  MM Onboarding  │  │  Quote Monitor  │  │   Telemetry     │ │
//! │  │  & Tier Mgmt    │  │                 │  │   Dashboard     │ │
//! │  └────────┬────────┘  └────────┬────────┘  └────────┬────────┘ │
//! │           │                    │                    │          │
//! │  ┌────────┴────────────────────┴────────────────────┴────────┐ │
//! │  │                    Capital Program Core                    │ │
//! │  │  (Limits | Rebates | Performance | Risk Management)        │ │
//! │  └────────┬────────────────────┬────────────────────┬────────┘ │
//! │           │                    │                    │          │
//! │  ┌────────┴────────┐  ┌────────┴────────┐  ┌───────┴────────┐ │
//! │  │ Rebate Engine   │  │    Inventory    │  │  Performance   │ │
//! │  │                 │  │    Manager      │  │   Scorecard    │ │
//! │  └─────────────────┘  └─────────────────┘  └────────────────┘ │
//! └─────────────────────────────────────────────────────────────────┘
//! ```

pub mod inventory;
pub mod rebate;
pub mod types;

pub use inventory::{InventoryManager, PositionCheckResult, PositionUpdate, TotalExposure};
pub use rebate::{DailyRebateSummary, FillRebate, RebateEngine};
pub use types::*;

use anyhow::Result;
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{info, warn};

/// MM Capital Program - central coordinator for market maker management
pub struct MMCapitalProgram {
    /// Registered market makers
    market_makers: Arc<RwLock<HashMap<MMId, MarketMakerProgram>>>,
    /// Rebate engine
    rebate_engine: Arc<RebateEngine>,
    /// Inventory manager
    inventory_manager: Arc<InventoryManager>,
    /// Program configuration
    config: ProgramConfig,
    /// Program status
    status: Arc<RwLock<ProgramStatus>>,
}

/// Program configuration
#[derive(Debug, Clone)]
pub struct ProgramConfig {
    /// Enable real-time monitoring
    pub real_time_monitoring: bool,
    /// Enable automatic tier adjustments
    pub auto_tier_adjustment: bool,
    /// Minimum days for tier evaluation
    pub tier_evaluation_days: u32,
    /// Enable compliance enforcement
    pub compliance_enforcement: bool,
    /// Maximum market makers
    pub max_market_makers: usize,
}

impl Default for ProgramConfig {
    fn default() -> Self {
        Self {
            real_time_monitoring: true,
            auto_tier_adjustment: true,
            tier_evaluation_days: 30,
            compliance_enforcement: true,
            max_market_makers: 100,
        }
    }
}

/// Program status
#[derive(Debug, Clone, PartialEq)]
pub enum ProgramStatus {
    Initializing,
    Running,
    Paused,
    Maintenance,
}

impl MMCapitalProgram {
    /// Create a new MM Capital Program
    pub fn new(config: ProgramConfig) -> Self {
        Self {
            market_makers: Arc::new(RwLock::new(HashMap::new())),
            rebate_engine: Arc::new(RebateEngine::new()),
            inventory_manager: Arc::new(InventoryManager::new()),
            config,
            status: Arc::new(RwLock::new(ProgramStatus::Initializing)),
        }
    }

    /// Start the program
    pub async fn start(&self) -> Result<()> {
        info!("Starting MM Capital Program");
        let mut status = self.status.write().await;
        *status = ProgramStatus::Running;
        Ok(())
    }

    /// Stop the program
    pub async fn stop(&self) -> Result<()> {
        info!("Stopping MM Capital Program");
        let mut status = self.status.write().await;
        *status = ProgramStatus::Paused;
        Ok(())
    }

    /// Get program status
    pub async fn status(&self) -> ProgramStatus {
        self.status.read().await.clone()
    }

    /// Register a new market maker
    pub async fn register_market_maker(&self, program: MarketMakerProgram) -> Result<()> {
        // Check capacity
        let count = self.market_makers.read().await.len();
        if count >= self.config.max_market_makers {
            anyhow::bail!(
                "Maximum market makers ({}) reached",
                self.config.max_market_makers
            );
        }

        let mm_id = program.mm_id.clone();

        // Register with rebate engine
        self.rebate_engine
            .register_schedule(&mm_id, program.rebate_schedule.clone())
            .await;

        // Register with inventory manager
        self.inventory_manager
            .register_limits(&mm_id, program.inventory_limits.clone())
            .await;

        // Store program
        let mut mms = self.market_makers.write().await;
        mms.insert(mm_id.clone(), program);

        info!(mm_id = %mm_id, "Registered market maker");

        Ok(())
    }

    /// Update market maker tier
    pub async fn update_tier(&self, mm_id: &str, new_tier: MMTier) -> Result<()> {
        let mut mms = self.market_makers.write().await;
        let mm = mms
            .get_mut(mm_id)
            .ok_or_else(|| anyhow::anyhow!("Market maker not found: {}", mm_id))?;

        let old_tier = mm.tier;
        mm.tier = new_tier;
        mm.updated_at = Utc::now();

        // Update quote bands based on new tier
        mm.quote_bands.max_spread_bps = new_tier.max_spread_bps();
        mm.quote_bands.min_quote_time_pct = new_tier.min_quote_time();

        // Update rebate schedule
        mm.rebate_schedule.base_rebate_bps = new_tier.base_rebate_bps();

        // Re-register with rebate engine
        self.rebate_engine
            .register_schedule(mm_id, mm.rebate_schedule.clone())
            .await;

        info!(
            mm_id = %mm_id,
            old_tier = ?old_tier,
            new_tier = ?new_tier,
            "Updated market maker tier"
        );

        Ok(())
    }

    /// Update market maker status
    pub async fn update_status(&self, mm_id: &str, new_status: MMStatus) -> Result<()> {
        let mut mms = self.market_makers.write().await;
        let mm = mms
            .get_mut(mm_id)
            .ok_or_else(|| anyhow::anyhow!("Market maker not found: {}", mm_id))?;

        mm.status = new_status;
        mm.updated_at = Utc::now();

        info!(mm_id = %mm_id, status = ?new_status, "Updated market maker status");

        Ok(())
    }

    /// Get market maker
    pub async fn get_market_maker(&self, mm_id: &str) -> Option<MarketMakerProgram> {
        let mms = self.market_makers.read().await;
        mms.get(mm_id).cloned()
    }

    /// Get all active market makers
    pub async fn get_active_market_makers(&self) -> Vec<MarketMakerProgram> {
        let mms = self.market_makers.read().await;
        mms.values()
            .filter(|mm| mm.status == MMStatus::Active)
            .cloned()
            .collect()
    }

    /// Process a fill for an MM
    pub async fn process_fill(&self, fill: MMFill) -> Result<FillResult> {
        // Check MM is active
        let mm_status = {
            let mms = self.market_makers.read().await;
            mms.get(&fill.mm_id).map(|m| m.status)
        };

        match mm_status {
            Some(MMStatus::Active) => {}
            Some(status) => {
                warn!(mm_id = %fill.mm_id, status = ?status, "Fill rejected: MM not active");
                anyhow::bail!("Market maker {} is not active", fill.mm_id);
            }
            None => {
                anyhow::bail!("Market maker not found: {}", fill.mm_id);
            }
        }

        // Update inventory
        let position_update = PositionUpdate {
            mm_id: fill.mm_id.clone(),
            surface_id: fill.surface_id.clone(),
            side: fill.side,
            quantity: fill.quantity,
            price: fill.price,
            timestamp: fill.timestamp,
        };

        let position_check = self
            .inventory_manager
            .update_position(position_update)
            .await?;

        // Process rebate
        let rebate = self.rebate_engine.process_fill(fill.clone()).await?;

        // Check for limit breaches
        if position_check.has_breach() {
            if self.config.compliance_enforcement {
                warn!(
                    mm_id = %fill.mm_id,
                    "Position limit breach detected, MM may be suspended"
                );
            }
        }

        Ok(FillResult {
            fill_id: fill.fill_id,
            mm_id: fill.mm_id,
            rebate,
            position_check,
        })
    }

    /// Get rebate engine
    pub fn rebate_engine(&self) -> &Arc<RebateEngine> {
        &self.rebate_engine
    }

    /// Get inventory manager
    pub fn inventory_manager(&self) -> &Arc<InventoryManager> {
        &self.inventory_manager
    }

    /// Generate daily summary for an MM
    pub async fn generate_daily_summary(
        &self,
        mm_id: &str,
        date: chrono::NaiveDate,
    ) -> Result<MMDailyPerformance> {
        let _mm = self
            .get_market_maker(mm_id)
            .await
            .ok_or_else(|| anyhow::anyhow!("Market maker not found: {}", mm_id))?;

        let rebate_summary = self
            .rebate_engine
            .calculate_daily_rebates(mm_id, date)
            .await?;
        let exposure = self.inventory_manager.calculate_total_exposure(mm_id).await;

        Ok(MMDailyPerformance {
            mm_id: mm_id.to_string(),
            date,
            total_volume: rebate_summary.total_volume,
            total_notional: rebate_summary.total_notional,
            trade_count: rebate_summary.total_volume as u32, // Simplified
            avg_spread_bps: rebate_summary.avg_spread_bps,
            quote_time_pct: rebate_summary.quote_time_pct,
            fill_ratio: 0.0, // Would need quote data
            total_pnl: exposure.total_pnl,
            total_rebates: rebate_summary.total_rebates,
            total_spread_credits: rebate_summary.spread_credits,
            violations: vec![],
        })
    }

    /// Get program statistics
    pub async fn get_statistics(&self) -> ProgramStatistics {
        let mms = self.market_makers.read().await;

        let total_mms = mms.len();
        let active_mms = mms
            .values()
            .filter(|m| m.status == MMStatus::Active)
            .count();
        let tier_counts = mms.values().fold(HashMap::new(), |mut acc, m| {
            *acc.entry(m.tier).or_insert(0) += 1;
            acc
        });

        ProgramStatistics {
            total_market_makers: total_mms,
            active_market_makers: active_mms,
            tier_distribution: tier_counts,
            program_status: self.status.read().await.clone(),
            timestamp: Utc::now(),
        }
    }
}

impl Default for MMCapitalProgram {
    fn default() -> Self {
        Self::new(ProgramConfig::default())
    }
}

/// Result of processing a fill
#[derive(Debug, Clone)]
pub struct FillResult {
    pub fill_id: uuid::Uuid,
    pub mm_id: MMId,
    pub rebate: FillRebate,
    pub position_check: PositionCheckResult,
}

/// Program statistics
#[derive(Debug, Clone)]
pub struct ProgramStatistics {
    pub total_market_makers: usize,
    pub active_market_makers: usize,
    pub tier_distribution: HashMap<MMTier, usize>,
    pub program_status: ProgramStatus,
    pub timestamp: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_mm_program(mm_id: &str, tier: MMTier) -> MarketMakerProgram {
        MarketMakerProgram {
            mm_id: mm_id.to_string(),
            name: format!("Test MM {}", mm_id),
            tier,
            approved_surfaces: vec!["TEST-SURFACE".to_string()],
            quote_bands: QuoteBands::default(),
            inventory_limits: InventoryLimits::default(),
            rebate_schedule: RebateSchedule::default(),
            telemetry_config: TelemetryConfig::default(),
            status: MMStatus::Active,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    fn create_test_fill(mm_id: &str) -> MMFill {
        MMFill {
            fill_id: uuid::Uuid::new_v4(),
            mm_id: mm_id.to_string(),
            surface_id: "TEST-SURFACE".to_string(),
            side: FillSide::Bought,
            price: 0.65,
            quantity: 1000,
            notional: 650.0,
            spread_at_fill_bps: 150.0,
            rebate_earned: 0.0,
            spread_credit: 0.0,
            timestamp: Utc::now(),
        }
    }

    #[tokio::test]
    async fn test_program_creation() {
        let program = MMCapitalProgram::new(ProgramConfig::default());
        assert_eq!(program.status().await, ProgramStatus::Initializing);
    }

    #[tokio::test]
    async fn test_program_start_stop() {
        let program = MMCapitalProgram::new(ProgramConfig::default());

        program.start().await.unwrap();
        assert_eq!(program.status().await, ProgramStatus::Running);

        program.stop().await.unwrap();
        assert_eq!(program.status().await, ProgramStatus::Paused);
    }

    #[tokio::test]
    async fn test_register_market_maker() {
        let program = MMCapitalProgram::new(ProgramConfig::default());
        program.start().await.unwrap();

        let mm = create_test_mm_program("MM-001", MMTier::Tier2);
        program.register_market_maker(mm).await.unwrap();

        let retrieved = program.get_market_maker("MM-001").await.unwrap();
        assert_eq!(retrieved.mm_id, "MM-001");
        assert_eq!(retrieved.tier, MMTier::Tier2);
    }

    #[tokio::test]
    async fn test_update_tier() {
        let program = MMCapitalProgram::new(ProgramConfig::default());
        program.start().await.unwrap();

        let mm = create_test_mm_program("MM-001", MMTier::Tier3);
        program.register_market_maker(mm).await.unwrap();

        program.update_tier("MM-001", MMTier::Tier1).await.unwrap();

        let updated = program.get_market_maker("MM-001").await.unwrap();
        assert_eq!(updated.tier, MMTier::Tier1);
        assert_eq!(updated.rebate_schedule.base_rebate_bps, 25.0);
    }

    #[tokio::test]
    async fn test_process_fill() {
        let program = MMCapitalProgram::new(ProgramConfig::default());
        program.start().await.unwrap();

        let mm = create_test_mm_program("MM-001", MMTier::Tier2);
        program.register_market_maker(mm).await.unwrap();

        let fill = create_test_fill("MM-001");
        let result = program.process_fill(fill).await.unwrap();

        assert!(!result.position_check.has_breach());
        assert!(result.rebate.total > 0.0);
    }

    #[tokio::test]
    async fn test_process_fill_inactive_mm() {
        let program = MMCapitalProgram::new(ProgramConfig::default());
        program.start().await.unwrap();

        let mut mm = create_test_mm_program("MM-001", MMTier::Tier2);
        mm.status = MMStatus::Suspended;
        program.register_market_maker(mm).await.unwrap();

        let fill = create_test_fill("MM-001");
        let result = program.process_fill(fill).await;

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_get_statistics() {
        let program = MMCapitalProgram::new(ProgramConfig::default());
        program.start().await.unwrap();

        program
            .register_market_maker(create_test_mm_program("MM-001", MMTier::Tier1))
            .await
            .unwrap();
        program
            .register_market_maker(create_test_mm_program("MM-002", MMTier::Tier2))
            .await
            .unwrap();

        let stats = program.get_statistics().await;
        assert_eq!(stats.total_market_makers, 2);
        assert_eq!(stats.active_market_makers, 2);
    }

    #[tokio::test]
    async fn test_max_market_makers() {
        let config = ProgramConfig {
            max_market_makers: 1,
            ..Default::default()
        };
        let program = MMCapitalProgram::new(config);
        program.start().await.unwrap();

        program
            .register_market_maker(create_test_mm_program("MM-001", MMTier::Tier1))
            .await
            .unwrap();

        let result = program
            .register_market_maker(create_test_mm_program("MM-002", MMTier::Tier2))
            .await;

        assert!(result.is_err());
    }
}
