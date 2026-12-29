use anyhow::Result;
use async_trait::async_trait;
use eventindex_shared::{HealthStatus, Module};
use std::collections::HashMap;
use std::sync::Mutex;
use tracing::info;

// Module exports
pub mod clusters;
pub mod scripting;
pub mod types;
pub mod validation;

pub use scripting::*;
pub use types::*;
pub use validation::*;

/// Configuration for the liquidity module
#[derive(Debug, Clone)]
pub struct LiquidityConfig {
    /// Default quote bands
    pub default_bands: QuoteBands,
    /// Default inventory limits
    pub default_limits: InventoryLimits,
    /// Surveillance thresholds
    pub surveillance_thresholds: SurveillanceThresholds,
    /// Enable surveillance
    pub enable_surveillance: bool,
}

impl Default for LiquidityConfig {
    fn default() -> Self {
        Self {
            default_bands: QuoteBands::default(),
            default_limits: InventoryLimits::default(),
            surveillance_thresholds: SurveillanceThresholds::default(),
            enable_surveillance: true,
        }
    }
}

/// Market Maker program registration
#[derive(Debug, Clone)]
pub struct MarketMakerProgram {
    /// Market maker ID
    pub maker_id: MakerId,
    /// Market maker name
    pub name: String,
    /// Tier level
    pub tier: MMTier,
    /// Approved surfaces
    pub approved_surfaces: Vec<SurfaceId>,
    /// Quote bands for this MM
    pub quote_bands: QuoteBands,
    /// Inventory limits
    pub inventory_limits: InventoryLimits,
    /// Rebate schedule
    pub rebate_schedule: RebateSchedule,
    /// Whether the MM is active
    pub active: bool,
    /// Lua strategy script (if any)
    pub strategy_script: Option<String>,
}

impl MarketMakerProgram {
    pub fn new(maker_id: &str, name: &str, tier: MMTier) -> Self {
        Self {
            maker_id: maker_id.to_string(),
            name: name.to_string(),
            tier,
            approved_surfaces: Vec::new(),
            quote_bands: QuoteBands::default(),
            inventory_limits: InventoryLimits::default(),
            rebate_schedule: RebateSchedule::for_tier(tier),
            active: true,
            strategy_script: None,
        }
    }

    pub fn with_surfaces(mut self, surfaces: Vec<SurfaceId>) -> Self {
        self.approved_surfaces = surfaces;
        self
    }

    pub fn with_strategy(mut self, script: String) -> Self {
        self.strategy_script = Some(script);
        self
    }
}

/// Liquidity module for market maker management
pub struct LiquidityModule {
    name: String,
    running: bool,
    config: LiquidityConfig,
    /// Registered market makers
    market_makers: HashMap<MakerId, MarketMakerProgram>,
    /// Quote validator
    validator: QuoteValidator,
    /// Inventory monitor
    inventory_monitor: Mutex<InventoryMonitor>,
    /// Market surveillance
    surveillance: Mutex<MarketSurveillance>,
    /// Lua engines per MM (for those with scripts) - wrapped in Mutex for thread safety
    lua_engines: Mutex<HashMap<MakerId, LuaMMEngine>>,
    /// Performance metrics per MM
    metrics: HashMap<MakerId, MMMetrics>,
}

impl LiquidityModule {
    pub fn new() -> Self {
        Self::with_config(LiquidityConfig::default())
    }

    pub fn with_config(config: LiquidityConfig) -> Self {
        Self {
            name: "liquidity".to_string(),
            running: false,
            validator: QuoteValidator::new(config.default_bands.clone()),
            inventory_monitor: Mutex::new(InventoryMonitor::new()),
            surveillance: Mutex::new(MarketSurveillance::new(
                config.surveillance_thresholds.clone(),
            )),
            config,
            market_makers: HashMap::new(),
            lua_engines: Mutex::new(HashMap::new()),
            metrics: HashMap::new(),
        }
    }

    /// Register a market maker
    pub fn register_market_maker(&mut self, program: MarketMakerProgram) -> Result<()> {
        let maker_id = program.maker_id.clone();

        // Set up inventory limits
        {
            let mut monitor = self.inventory_monitor.lock().unwrap();
            monitor.set_limits(&maker_id, program.inventory_limits.clone());
        }

        // Initialize Lua engine if strategy provided
        if let Some(ref script) = program.strategy_script {
            let mut engine = LuaMMEngine::new()?;
            engine.load_strategy(&format!("{}_strategy", maker_id), script)?;
            let mut engines = self.lua_engines.lock().unwrap();
            engines.insert(maker_id.clone(), engine);
        }

        // Initialize metrics
        self.metrics.insert(maker_id.clone(), MMMetrics::default());

        info!(maker_id = %maker_id, tier = ?program.tier, "Registered market maker");
        self.market_makers.insert(maker_id, program);

        Ok(())
    }

    /// Deactivate a market maker
    pub fn deactivate_market_maker(&mut self, maker_id: &str) {
        if let Some(mm) = self.market_makers.get_mut(maker_id) {
            mm.active = false;
            info!(maker_id = %maker_id, "Deactivated market maker");
        }
    }

    /// Get a market maker program
    pub fn get_market_maker(&self, maker_id: &str) -> Option<&MarketMakerProgram> {
        self.market_makers.get(maker_id)
    }

    /// Request quotes from a market maker
    pub fn request_quotes(
        &self,
        maker_id: &str,
        request: &MakerQuoteRequest,
    ) -> Result<MakerQuoteResponse> {
        let mm = self
            .market_makers
            .get(maker_id)
            .ok_or_else(|| anyhow::anyhow!("Market maker not found: {}", maker_id))?;

        if !mm.active {
            return Err(anyhow::anyhow!("Market maker is not active: {}", maker_id));
        }

        // Check if surface is approved
        if !mm.approved_surfaces.contains(&request.surface_id) {
            return Err(anyhow::anyhow!(
                "Market maker {} not approved for surface {}",
                maker_id,
                request.surface_id
            ));
        }

        // Generate quotes using Lua engine if available
        let quotes = {
            let engines = self.lua_engines.lock().unwrap();
            if let Some(engine) = engines.get(maker_id) {
                engine.generate_quotes(request)?
            } else {
                // Return empty quotes if no strategy
                Vec::new()
            }
        };

        Ok(MakerQuoteResponse {
            request_id: request.request_id.clone(),
            maker_id: maker_id.to_string(),
            quotes,
            inventory_bounds: InventoryBounds::default(),
            quote_bands: mm.quote_bands.clone(),
            timestamp: chrono::Utc::now(),
            valid_for_ms: 1000, // 1 second validity
        })
    }

    /// Validate a quote response
    pub fn validate_quotes(
        &self,
        response: &MakerQuoteResponse,
        reference_prices: &HashMap<IntervalRange, f64>,
    ) -> Vec<QuoteValidation> {
        self.validator.validate_response(response, reference_prices)
    }

    /// Record a quote for surveillance
    pub fn record_quote(&self, maker_id: &str, quote: Quote) {
        if self.config.enable_surveillance {
            let mut surveillance = self.surveillance.lock().unwrap();
            surveillance.record_quote(maker_id, quote);
        }
    }

    /// Record a quote cancellation
    pub fn record_cancellation(&self, maker_id: &str, quote_id: &str) {
        if self.config.enable_surveillance {
            let mut surveillance = self.surveillance.lock().unwrap();
            surveillance.record_cancellation(maker_id, quote_id);
        }
    }

    /// Record a trade
    pub fn record_trade(&self, buyer_id: &str, seller_id: &str, price: f64, quantity: u64) {
        if self.config.enable_surveillance {
            let mut surveillance = self.surveillance.lock().unwrap();
            surveillance.record_trade(buyer_id, seller_id, price, quantity);
        }
    }

    /// Update inventory for a market maker
    pub fn update_inventory(&self, maker_id: &str, inventory: InventoryState) {
        let mut monitor = self.inventory_monitor.lock().unwrap();
        monitor.update_inventory(maker_id, inventory);
    }

    /// Check if a trade would exceed limits
    pub fn check_trade_limits(
        &self,
        maker_id: &str,
        interval: &IntervalRange,
        quantity: i64,
        notional: f64,
    ) -> Result<()> {
        let monitor = self.inventory_monitor.lock().unwrap();
        monitor
            .check_trade(maker_id, interval, quantity, notional)
            .map_err(|e| anyhow::anyhow!("{}", e))
    }

    /// Get surveillance alerts
    pub fn get_alerts(&self) -> Vec<SurveillanceAlert> {
        let surveillance = self.surveillance.lock().unwrap();
        surveillance.get_all_alerts()
    }

    /// Get makers near their limits
    pub fn get_limit_warnings(&self, threshold_pct: f64) -> Vec<(MakerId, String)> {
        let monitor = self.inventory_monitor.lock().unwrap();
        monitor.makers_near_limits(threshold_pct)
    }

    /// Calculate rebate for a market maker
    pub fn calculate_rebate(&self, maker_id: &str, volume: u64) -> Option<f64> {
        let mm = self.market_makers.get(maker_id)?;
        let metrics = self.metrics.get(maker_id)?;
        Some(mm.rebate_schedule.calculate_rebate(volume, metrics))
    }

    /// Get all active market makers
    pub fn active_market_makers(&self) -> Vec<&MarketMakerProgram> {
        self.market_makers.values().filter(|mm| mm.active).collect()
    }

    /// Get market maker count by tier
    pub fn mm_count_by_tier(&self) -> HashMap<MMTier, usize> {
        let mut counts = HashMap::new();
        for mm in self.market_makers.values().filter(|m| m.active) {
            *counts.entry(mm.tier).or_insert(0) += 1;
        }
        counts
    }
}

impl Default for LiquidityModule {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Module for LiquidityModule {
    fn name(&self) -> &str {
        &self.name
    }

    async fn start(&mut self) -> Result<()> {
        info!("Starting Liquidity module");
        self.running = true;
        info!(
            mm_count = self.market_makers.len(),
            "Liquidity module started"
        );
        Ok(())
    }

    async fn stop(&mut self) -> Result<()> {
        info!("Stopping Liquidity module");
        self.running = false;
        info!("Liquidity module stopped");
        Ok(())
    }

    async fn health_check(&self) -> Result<HealthStatus> {
        if self.running {
            let active_mms = self.market_makers.values().filter(|m| m.active).count();
            let surveillance = self.surveillance.lock().unwrap();
            let alerts = surveillance.get_all_alerts();
            let critical_alerts = alerts
                .iter()
                .filter(|a| a.severity == AlertSeverity::Critical)
                .count();

            let message = if critical_alerts > 0 {
                format!(
                    "Liquidity running: {} active MMs, {} CRITICAL alerts",
                    active_mms, critical_alerts
                )
            } else {
                format!("Liquidity running: {} active MMs", active_mms)
            };

            Ok(HealthStatus {
                is_healthy: critical_alerts == 0,
                message,
            })
        } else {
            Ok(HealthStatus {
                is_healthy: false,
                message: "Liquidity module is stopped".to_string(),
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

    #[test]
    fn test_register_market_maker() {
        let mut module = LiquidityModule::new();

        let program = MarketMakerProgram::new("mm1", "Test MM", MMTier::Primary)
            .with_surfaces(vec!["SURFACE-1".to_string()]);

        module.register_market_maker(program).unwrap();

        assert!(module.get_market_maker("mm1").is_some());
        assert_eq!(module.active_market_makers().len(), 1);
    }

    #[test]
    fn test_deactivate_market_maker() {
        let mut module = LiquidityModule::new();

        let program = MarketMakerProgram::new("mm1", "Test MM", MMTier::Primary);
        module.register_market_maker(program).unwrap();

        assert_eq!(module.active_market_makers().len(), 1);

        module.deactivate_market_maker("mm1");
        assert_eq!(module.active_market_makers().len(), 0);
    }

    #[test]
    fn test_request_quotes_with_strategy() {
        let mut module = LiquidityModule::new();

        let program = MarketMakerProgram::new("mm1", "Test MM", MMTier::Primary)
            .with_surfaces(vec!["SURFACE-1".to_string()])
            .with_strategy(scripting::strategies::SIMPLE_MM.to_string());

        module.register_market_maker(program).unwrap();

        let request = MakerQuoteRequest {
            request_id: "req-1".to_string(),
            surface_id: "SURFACE-1".to_string(),
            interval_ranges: vec![IntervalRange::new(0, 25)],
            edge_strikes: vec![],
            current_inventory: InventoryState::default(),
            market_state: MarketState {
                best_bids: HashMap::new(),
                best_asks: HashMap::new(),
                last_trades: vec![],
                implied_probability: Some(0.5),
                volatility: Some(0.1),
                time_to_resolution: None,
                daily_volume: 10000,
                open_interest: 50000,
                timestamp: chrono::Utc::now(),
            },
            timestamp: chrono::Utc::now(),
        };

        let response = module.request_quotes("mm1", &request).unwrap();
        assert!(!response.quotes.is_empty());
    }

    #[test]
    fn test_surface_approval_check() {
        let mut module = LiquidityModule::new();

        let program = MarketMakerProgram::new("mm1", "Test MM", MMTier::Primary)
            .with_surfaces(vec!["SURFACE-1".to_string()]);

        module.register_market_maker(program).unwrap();

        let request = MakerQuoteRequest {
            request_id: "req-1".to_string(),
            surface_id: "SURFACE-2".to_string(), // Not approved
            interval_ranges: vec![IntervalRange::new(0, 25)],
            edge_strikes: vec![],
            current_inventory: InventoryState::default(),
            market_state: MarketState {
                best_bids: HashMap::new(),
                best_asks: HashMap::new(),
                last_trades: vec![],
                implied_probability: Some(0.5),
                volatility: None,
                time_to_resolution: None,
                daily_volume: 0,
                open_interest: 0,
                timestamp: chrono::Utc::now(),
            },
            timestamp: chrono::Utc::now(),
        };

        let result = module.request_quotes("mm1", &request);
        assert!(result.is_err());
    }

    #[test]
    fn test_mm_count_by_tier() {
        let mut module = LiquidityModule::new();

        module
            .register_market_maker(MarketMakerProgram::new("mm1", "Primary 1", MMTier::Primary))
            .unwrap();
        module
            .register_market_maker(MarketMakerProgram::new("mm2", "Primary 2", MMTier::Primary))
            .unwrap();
        module
            .register_market_maker(MarketMakerProgram::new(
                "mm3",
                "Secondary",
                MMTier::Secondary,
            ))
            .unwrap();

        let counts = module.mm_count_by_tier();
        assert_eq!(counts.get(&MMTier::Primary), Some(&2));
        assert_eq!(counts.get(&MMTier::Secondary), Some(&1));
    }

    #[test]
    fn test_rebate_calculation() {
        let mut module = LiquidityModule::new();

        let program = MarketMakerProgram::new("mm1", "Test MM", MMTier::Primary);
        module.register_market_maker(program).unwrap();

        let rebate = module.calculate_rebate("mm1", 100_000);
        assert!(rebate.is_some());
        assert!(rebate.unwrap() >= 20.0); // At least base rebate
    }
}
