//! RWA/Insurance Integration Module
//!
//! Provides parametric insurance and Real World Asset (RWA) integration:
//!
//! - **Parametric Triggers**: Automated trigger conditions based on external data
//! - **External Data Feeds**: NOAA weather, ISO grid, port authority integration
//! - **Claims Processing**: Automated claim generation and payout calculation
//! - **Policy Management**: Insurance policy lifecycle management
//!
//! ## Example
//!
//! ```rust,no_run
//! use rwa_insurance::{TriggerEngine, DataFeedFactory, ParametricTrigger};
//!
//! // Create trigger engine with data feeds
//! let mut engine = TriggerEngine::new();
//! engine.register_feed("noaa", Box::new(DataFeedFactory::create_noaa(None)));
//! engine.register_feed("iso", Box::new(DataFeedFactory::create_iso("ERCOT", None)));
//!
//! // Register and evaluate triggers
//! // let evaluation = engine.evaluate(&trigger).await;
//! ```

use anyhow::Result;
use async_trait::async_trait;
use eventindex_shared::{HealthStatus, Module};
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::info;
use uuid::Uuid;

pub mod data_feeds;
pub mod triggers;
pub mod types;

pub use data_feeds::{
    CustomAPIClient, DataFeedFactory, EventIndexClient, ISOClient, ISOCredentials, NOAAClient,
    PortAuthorityClient,
};
pub use triggers::{DataFeedClient, MockDataFeed, TriggerEngine};
pub use types::*;

/// RWA/Insurance Module configuration
#[derive(Debug, Clone)]
pub struct RWAInsuranceConfig {
    /// Enable NOAA data feed
    pub enable_noaa: bool,
    /// NOAA API token
    pub noaa_api_token: Option<String>,
    /// Enable ISO data feeds
    pub enable_iso: bool,
    /// ISO regions to monitor
    pub iso_regions: Vec<String>,
    /// Enable port data feeds
    pub enable_port: bool,
    /// Ports to monitor
    pub port_ids: Vec<String>,
    /// EventIndex API key
    pub eventindex_api_key: Option<String>,
    /// Trigger evaluation interval (seconds)
    pub evaluation_interval_secs: u64,
}

impl Default for RWAInsuranceConfig {
    fn default() -> Self {
        Self {
            enable_noaa: true,
            noaa_api_token: None,
            enable_iso: true,
            iso_regions: vec!["ERCOT".to_string(), "CAISO".to_string(), "PJM".to_string()],
            enable_port: true,
            port_ids: vec!["USLAX".to_string(), "USLGB".to_string()],
            eventindex_api_key: None,
            evaluation_interval_secs: 300, // 5 minutes
        }
    }
}

/// RWA/Insurance Integration Module
pub struct RWAInsuranceModule {
    name: String,
    running: bool,
    config: RWAInsuranceConfig,
    engine: Arc<RwLock<TriggerEngine>>,
}

impl RWAInsuranceModule {
    /// Create a new RWA/Insurance module
    pub fn new() -> Self {
        Self {
            name: "rwa-insurance".to_string(),
            running: false,
            config: RWAInsuranceConfig::default(),
            engine: Arc::new(RwLock::new(TriggerEngine::new())),
        }
    }

    /// Create with custom configuration
    pub fn with_config(config: RWAInsuranceConfig) -> Self {
        Self {
            name: "rwa-insurance".to_string(),
            running: false,
            config,
            engine: Arc::new(RwLock::new(TriggerEngine::new())),
        }
    }

    /// Get the trigger engine
    pub fn engine(&self) -> Arc<RwLock<TriggerEngine>> {
        self.engine.clone()
    }

    /// Initialize data feeds based on configuration
    async fn initialize_feeds(&self) -> Result<()> {
        let mut engine = self.engine.write().await;

        // Initialize NOAA feed
        if self.config.enable_noaa {
            let noaa = DataFeedFactory::create_noaa(self.config.noaa_api_token.as_deref());
            engine.register_feed("noaa", Box::new(noaa));
            info!("Registered NOAA data feed");
        }

        // Initialize ISO feeds
        if self.config.enable_iso {
            for region in &self.config.iso_regions {
                let iso = DataFeedFactory::create_iso(region, None);
                engine.register_feed("iso", Box::new(iso));
                info!(region = %region, "Registered ISO data feed");
            }
        }

        // Initialize port feeds
        if self.config.enable_port {
            for port_id in &self.config.port_ids {
                let port = DataFeedFactory::create_port(port_id);
                engine.register_feed("port", Box::new(port));
                info!(port = %port_id, "Registered port authority data feed");
            }
        }

        // Initialize EventIndex feed
        let eventindex =
            DataFeedFactory::create_eventindex(self.config.eventindex_api_key.as_deref());
        engine.register_feed("eventindex", Box::new(eventindex));
        info!("Registered EventIndex data feed");

        Ok(())
    }

    /// Register a trigger for monitoring
    pub async fn register_trigger(&self, trigger: ParametricTrigger) {
        let mut engine = self.engine.write().await;
        engine.register_trigger(trigger);
    }

    /// Evaluate a specific trigger
    pub async fn evaluate_trigger(&self, trigger_id: Uuid) -> Result<TriggerEvaluation> {
        let engine = self.engine.read().await;
        engine.evaluate_trigger(trigger_id).await
    }

    /// Create a claim from a trigger evaluation
    pub async fn create_claim(
        &self,
        trigger: &ParametricTrigger,
        evaluation: TriggerEvaluation,
    ) -> Option<Claim> {
        let engine = self.engine.read().await;
        engine.create_claim(trigger, evaluation)
    }
}

impl Default for RWAInsuranceModule {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Module for RWAInsuranceModule {
    fn name(&self) -> &str {
        &self.name
    }

    async fn start(&mut self) -> Result<()> {
        info!("Starting RWA/Insurance module");

        // Initialize data feeds
        self.initialize_feeds().await?;

        self.running = true;
        info!("RWA/Insurance module started");
        Ok(())
    }

    async fn stop(&mut self) -> Result<()> {
        info!("Stopping RWA/Insurance module");
        self.running = false;
        info!("RWA/Insurance module stopped");
        Ok(())
    }

    async fn health_check(&self) -> Result<HealthStatus> {
        Ok(HealthStatus {
            is_healthy: self.running,
            message: if self.running {
                "RWA/Insurance module running".to_string()
            } else {
                "RWA/Insurance module stopped".to_string()
            },
        })
    }

    fn is_running(&self) -> bool {
        self.running
    }
}

/// Builder for parametric triggers
pub struct TriggerBuilder {
    trigger_id: Uuid,
    policy_id: String,
    surface_id: String,
    conditions: TriggerConditions,
    payout_formula: Option<PayoutFormula>,
}

impl TriggerBuilder {
    /// Create a new trigger builder
    pub fn new(policy_id: &str, surface_id: &str) -> Self {
        Self {
            trigger_id: Uuid::new_v4(),
            policy_id: policy_id.to_string(),
            surface_id: surface_id.to_string(),
            conditions: TriggerConditions {
                noaa_hurricane_category: None,
                iso_outage: None,
                port_congestion: None,
                temperature: None,
                precipitation: None,
                custom_conditions: vec![],
                operator: ConditionOperator::And,
            },
            payout_formula: None,
        }
    }

    /// Set trigger ID
    pub fn with_id(mut self, id: Uuid) -> Self {
        self.trigger_id = id;
        self
    }

    /// Add hurricane condition
    pub fn with_hurricane(mut self, min_category: u8, region: GeographicRegion) -> Self {
        self.conditions.noaa_hurricane_category = Some(HurricaneCondition {
            min_category,
            max_category: None,
            region,
            observation_window_hours: 24,
        });
        self
    }

    /// Add outage condition
    pub fn with_outage(mut self, min_duration_hours: u32, iso_region: &str) -> Self {
        self.conditions.iso_outage = Some(OutageCondition {
            min_duration_hours,
            min_affected_customers: None,
            iso_region: iso_region.to_string(),
            outage_type: OutageType::Any,
        });
        self
    }

    /// Add congestion condition
    pub fn with_congestion(
        mut self,
        min_duration_days: u32,
        port_id: &str,
        severity: CongestionSeverity,
    ) -> Self {
        self.conditions.port_congestion = Some(CongestionCondition {
            min_duration_days,
            port_id: port_id.to_string(),
            min_severity: severity,
        });
        self
    }

    /// Add temperature condition
    pub fn with_temperature(
        mut self,
        threshold_celsius: f64,
        threshold_type: ThresholdType,
        consecutive_days: u32,
        location: GeographicRegion,
    ) -> Self {
        self.conditions.temperature = Some(TemperatureCondition {
            threshold_type,
            threshold_celsius,
            consecutive_days,
            location,
        });
        self
    }

    /// Add precipitation condition
    pub fn with_precipitation(
        mut self,
        threshold_mm: f64,
        threshold_type: ThresholdType,
        time_window_hours: u32,
        location: GeographicRegion,
    ) -> Self {
        self.conditions.precipitation = Some(PrecipitationCondition {
            threshold_type,
            threshold_mm,
            time_window_hours,
            location,
        });
        self
    }

    /// Add custom condition
    pub fn with_custom_condition(mut self, condition: CustomCondition) -> Self {
        self.conditions.custom_conditions.push(condition);
        self
    }

    /// Set condition operator
    pub fn with_operator(mut self, operator: ConditionOperator) -> Self {
        self.conditions.operator = operator;
        self
    }

    /// Set fixed payout
    pub fn with_fixed_payout(
        mut self,
        amount: f64,
        max: f64,
        currency: &str,
        deductible: f64,
    ) -> Self {
        self.payout_formula = Some(PayoutFormula {
            formula_type: FormulaType::Fixed,
            base_payout: amount,
            max_payout: max,
            currency: currency.to_string(),
            deductible,
            scaling_factors: vec![],
        });
        self
    }

    /// Set stepped payout
    pub fn with_stepped_payout(
        mut self,
        steps: Vec<PayoutStep>,
        max: f64,
        currency: &str,
        deductible: f64,
    ) -> Self {
        self.payout_formula = Some(PayoutFormula {
            formula_type: FormulaType::Stepped { steps },
            base_payout: 0.0,
            max_payout: max,
            currency: currency.to_string(),
            deductible,
            scaling_factors: vec![],
        });
        self
    }

    /// Set linear payout
    pub fn with_linear_payout(
        mut self,
        slope: f64,
        intercept: f64,
        max: f64,
        currency: &str,
        deductible: f64,
    ) -> Self {
        self.payout_formula = Some(PayoutFormula {
            formula_type: FormulaType::Linear { slope, intercept },
            base_payout: 0.0,
            max_payout: max,
            currency: currency.to_string(),
            deductible,
            scaling_factors: vec![],
        });
        self
    }

    /// Build the trigger
    pub fn build(self) -> ParametricTrigger {
        ParametricTrigger {
            trigger_id: self.trigger_id,
            policy_id: self.policy_id,
            surface_id: self.surface_id,
            conditions: self.conditions,
            payout_formula: self.payout_formula.unwrap_or(PayoutFormula {
                formula_type: FormulaType::Fixed,
                base_payout: 100_000.0,
                max_payout: 1_000_000.0,
                currency: "USD".to_string(),
                deductible: 0.0,
                scaling_factors: vec![],
            }),
            status: TriggerStatus::Active,
            created_at: chrono::Utc::now(),
            last_evaluated: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_module_lifecycle() {
        let mut module = RWAInsuranceModule::new();

        assert_eq!(module.name(), "rwa-insurance");
        assert!(!module.is_running());

        module.start().await.unwrap();
        assert!(module.is_running());

        let health = module.health_check().await.unwrap();
        assert!(health.is_healthy);

        module.stop().await.unwrap();
        assert!(!module.is_running());
    }

    #[test]
    fn test_trigger_builder() {
        let trigger = TriggerBuilder::new("POL-001", "HURRICANE-FL")
            .with_hurricane(
                3,
                GeographicRegion {
                    name: "Florida".to_string(),
                    region_type: RegionType::USState,
                    bounds: None,
                },
            )
            .with_operator(ConditionOperator::And)
            .with_stepped_payout(
                vec![
                    PayoutStep {
                        threshold: 3.0,
                        payout: 100_000.0,
                    },
                    PayoutStep {
                        threshold: 4.0,
                        payout: 500_000.0,
                    },
                    PayoutStep {
                        threshold: 5.0,
                        payout: 1_000_000.0,
                    },
                ],
                1_000_000.0,
                "USD",
                10_000.0,
            )
            .build();

        assert_eq!(trigger.policy_id, "POL-001");
        assert_eq!(trigger.surface_id, "HURRICANE-FL");
        assert!(trigger.conditions.noaa_hurricane_category.is_some());
        assert_eq!(trigger.payout_formula.currency, "USD");
    }

    #[test]
    fn test_trigger_builder_multiple_conditions() {
        let trigger = TriggerBuilder::new("POL-002", "WEATHER-TX")
            .with_temperature(
                40.0,
                ThresholdType::Above,
                3,
                GeographicRegion {
                    name: "Texas".to_string(),
                    region_type: RegionType::USState,
                    bounds: None,
                },
            )
            .with_outage(4, "ERCOT")
            .with_operator(ConditionOperator::Or)
            .with_fixed_payout(50_000.0, 100_000.0, "USD", 5_000.0)
            .build();

        assert!(trigger.conditions.temperature.is_some());
        assert!(trigger.conditions.iso_outage.is_some());
        assert_eq!(trigger.conditions.operator, ConditionOperator::Or);
    }

    #[tokio::test]
    async fn test_module_with_config() {
        let config = RWAInsuranceConfig {
            enable_noaa: true,
            noaa_api_token: Some("test-token".to_string()),
            enable_iso: true,
            iso_regions: vec!["ERCOT".to_string()],
            enable_port: false,
            port_ids: vec![],
            eventindex_api_key: None,
            evaluation_interval_secs: 60,
        };

        let mut module = RWAInsuranceModule::with_config(config);
        module.start().await.unwrap();

        assert!(module.is_running());

        module.stop().await.unwrap();
    }

    #[tokio::test]
    async fn test_trigger_registration_and_evaluation() {
        let mut module = RWAInsuranceModule::new();
        module.start().await.unwrap();

        let trigger = TriggerBuilder::new("POL-001", "HURRICANE-FL")
            .with_hurricane(
                3,
                GeographicRegion {
                    name: "Florida".to_string(),
                    region_type: RegionType::USState,
                    bounds: None,
                },
            )
            .with_fixed_payout(100_000.0, 100_000.0, "USD", 0.0)
            .build();

        let trigger_id = trigger.trigger_id;
        module.register_trigger(trigger).await;

        let evaluation = module.evaluate_trigger(trigger_id).await.unwrap();

        // With mock data (category 0), should not trigger
        assert!(!evaluation.triggered);
    }
}
