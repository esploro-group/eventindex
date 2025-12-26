//! FP&A Integration - Forecasting, Planning & Analysis
//!
//! Provides enterprise-grade forecasting and planning capabilities:
//!
//! - **Scenario Modeling**: Define budget assumptions and risk factors
//! - **Monte Carlo Simulation**: Run probabilistic analysis
//! - **Hedge Optimization**: Optimize hedging strategies
//! - **What-If Analysis**: Sensitivity analysis for parameters
//!
//! ## Example
//!
//! ```rust,no_run
//! use fpa::{ForecastingScenario, MonteCarloEngine, HedgeOptimizer, OptimizationObjective};
//!
//! // Create scenario and run Monte Carlo
//! let engine = MonteCarloEngine::new(10000);
//! // let analysis = engine.simulate(&scenario);
//!
//! // Optimize hedging strategy
//! let optimizer = HedgeOptimizer::new(OptimizationObjective::MinimizeVariance);
//! // let result = optimizer.optimize(&scenario);
//! ```

use async_trait::async_trait;
use anyhow::Result;
use eventindex_shared::{Module, HealthStatus};
use tracing::info;

pub mod types;
pub mod monte_carlo;
pub mod optimizer;

pub use types::*;
pub use monte_carlo::MonteCarloEngine;
pub use optimizer::{HedgeOptimizer, OptimizationObjective, OptimizationConstraints, OptimizationResult, WhatIfAnalyzer};

/// FP&A Module configuration
#[derive(Debug, Clone)]
pub struct FPAConfig {
    /// Default number of Monte Carlo simulations
    pub default_simulations: u32,
    /// Default convergence threshold
    pub convergence_threshold: f64,
    /// Maximum optimization iterations
    pub max_optimization_iterations: u32,
}

impl Default for FPAConfig {
    fn default() -> Self {
        Self {
            default_simulations: 10_000,
            convergence_threshold: 0.001,
            max_optimization_iterations: 100,
        }
    }
}

/// FP&A Integration Module
pub struct FPAModule {
    name: String,
    running: bool,
    config: FPAConfig,
}

impl FPAModule {
    pub fn new() -> Self {
        Self {
            name: "fpa".to_string(),
            running: false,
            config: FPAConfig::default(),
        }
    }

    pub fn with_config(config: FPAConfig) -> Self {
        Self {
            name: "fpa".to_string(),
            running: false,
            config,
        }
    }

    /// Create a Monte Carlo engine with default settings
    pub fn create_mc_engine(&self) -> MonteCarloEngine {
        MonteCarloEngine::new(self.config.default_simulations)
            .with_convergence_threshold(self.config.convergence_threshold)
    }

    /// Create a hedge optimizer with default settings
    pub fn create_optimizer(&self, objective: OptimizationObjective) -> HedgeOptimizer {
        HedgeOptimizer::new(objective)
            .with_mc_engine(self.create_mc_engine())
    }

    /// Create a what-if analyzer
    pub fn create_what_if_analyzer(&self) -> WhatIfAnalyzer {
        WhatIfAnalyzer::default()
    }
}

impl Default for FPAModule {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Module for FPAModule {
    fn name(&self) -> &str {
        &self.name
    }

    async fn start(&mut self) -> Result<()> {
        info!("Starting FP&A module");
        self.running = true;
        info!("FP&A module started");
        Ok(())
    }

    async fn stop(&mut self) -> Result<()> {
        info!("Stopping FP&A module");
        self.running = false;
        info!("FP&A module stopped");
        Ok(())
    }

    async fn health_check(&self) -> Result<HealthStatus> {
        Ok(HealthStatus {
            is_healthy: self.running,
            message: if self.running {
                "FP&A module running".to_string()
            } else {
                "FP&A module stopped".to_string()
            },
        })
    }

    fn is_running(&self) -> bool {
        self.running
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use uuid::Uuid;

    fn create_test_scenario() -> ForecastingScenario {
        ForecastingScenario {
            scenario_id: Uuid::new_v4(),
            name: "Test Scenario".to_string(),
            description: "Integration test scenario".to_string(),
            budget_assumptions: BudgetAssumptions {
                fiscal_year: 2024,
                base_revenue: 10_000_000.0,
                base_costs: 8_000_000.0,
                expected_margin: 0.20,
                currency: "USD".to_string(),
                assumptions: vec![
                    Assumption {
                        name: "Revenue".to_string(),
                        category: AssumptionCategory::Revenue,
                        base_value: 10_000_000.0,
                        optimistic_value: 11_000_000.0,
                        pessimistic_value: 9_000_000.0,
                        distribution: Distribution::Normal {
                            mean: 10_000_000.0,
                            std_dev: 500_000.0,
                        },
                    },
                ],
            },
            risk_factors: vec![
                RiskFactor {
                    id: Uuid::new_v4(),
                    name: "FDA Delay".to_string(),
                    category: RiskCategory::Regulatory,
                    surface_id: Some("FDA-DRUG-001".to_string()),
                    probability: 0.25,
                    impact: 1_000_000.0,
                    impact_distribution: Distribution::Triangular {
                        min: 500_000.0,
                        mode: 1_000_000.0,
                        max: 2_000_000.0,
                    },
                    correlations: vec![],
                    hedgeable: true,
                    hedge_effectiveness: Some(0.75),
                },
            ],
            timeline_expectations: TimelineExpectations {
                milestones: vec![
                    Milestone {
                        id: Uuid::new_v4(),
                        name: "Drug Approval".to_string(),
                        expected_date: Utc::now(),
                        date_variance_days: 60,
                        delay_impact_per_day: 5_000.0,
                        surface_id: Some("FDA-DRUG-001".to_string()),
                    },
                ],
                expected_events: vec![],
                planning_horizon_months: 12,
            },
            hedging_strategy: HedgingStrategy {
                name: "Base Strategy".to_string(),
                target_hedge_ratio: 0.5,
                max_hedge_cost_pct: 0.05,
                positions: vec![
                    HedgePosition {
                        surface_id: "FDA-DRUG-001".to_string(),
                        target_size: 1000,
                        hedged_risk_factor_id: Uuid::new_v4(),
                        effectiveness: 0.75,
                        estimated_cost: 25_000.0,
                    },
                ],
                rebalance_frequency: RebalanceFrequency::Monthly,
            },
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[tokio::test]
    async fn test_fpa_module_lifecycle() {
        let mut module = FPAModule::new();

        assert_eq!(module.name(), "fpa");
        assert!(!module.is_running());

        module.start().await.unwrap();
        assert!(module.is_running());

        let health = module.health_check().await.unwrap();
        assert!(health.is_healthy);

        module.stop().await.unwrap();
        assert!(!module.is_running());
    }

    #[test]
    fn test_monte_carlo_integration() {
        let module = FPAModule::new();
        let engine = module.create_mc_engine();
        let scenario = create_test_scenario();

        let analysis = engine.simulate(&scenario);

        assert!(analysis.base_case.expected_value > 0.0);
        assert!(analysis.hedged_case.expected_value > 0.0);
        assert!(analysis.variance_reduction >= 0.0);
    }

    #[test]
    fn test_optimization_integration() {
        let module = FPAModule::new();
        let optimizer = module.create_optimizer(OptimizationObjective::MinimizeVariance);
        let scenario = create_test_scenario();

        let result = optimizer.optimize(&scenario);

        assert!(result.iterations > 0);
        // Optimization should produce a valid strategy
    }

    #[test]
    fn test_what_if_integration() {
        let module = FPAModule::new();
        let analyzer = module.create_what_if_analyzer();
        let scenario = create_test_scenario();

        let changes = vec![
            ParameterChange {
                path: "risk_factors.0.probability".to_string(),
                new_value: 0.50,
            },
        ];

        let result = analyzer.analyze(&scenario, &changes);

        assert_eq!(result.request.parameter_changes.len(), 1);
    }
}
