//! Hedging Strategy Optimizer
//!
//! Optimizes hedge positions to minimize risk within cost constraints.

use crate::monte_carlo::MonteCarloEngine;
use crate::types::*;

/// Optimization objective
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptimizationObjective {
    /// Minimize variance
    MinimizeVariance,
    /// Minimize VaR at 95%
    MinimizeVaR,
    /// Minimize CVaR (Expected Shortfall)
    MinimizeCVaR,
    /// Maximize Sharpe-like ratio (return / risk)
    MaximizeSharpe,
    /// Minimize probability of missing budget
    MinimizeProbMiss,
}

/// Optimization constraints
#[derive(Debug, Clone)]
pub struct OptimizationConstraints {
    /// Maximum total hedge cost
    pub max_total_cost: f64,
    /// Maximum cost as percentage of exposure
    pub max_cost_pct: f64,
    /// Minimum hedge ratio
    pub min_hedge_ratio: f64,
    /// Maximum hedge ratio
    pub max_hedge_ratio: f64,
    /// Maximum position size per surface
    pub max_position_per_surface: i64,
}

impl Default for OptimizationConstraints {
    fn default() -> Self {
        Self {
            max_total_cost: 1_000_000.0,
            max_cost_pct: 0.10,
            min_hedge_ratio: 0.0,
            max_hedge_ratio: 1.0,
            max_position_per_surface: 10_000,
        }
    }
}

/// Optimization result
#[derive(Debug, Clone)]
pub struct OptimizationResult {
    /// Optimized hedging strategy
    pub strategy: HedgingStrategy,
    /// Expected improvement in objective
    pub objective_improvement: f64,
    /// Cost efficiency (improvement per dollar spent)
    pub cost_efficiency: f64,
    /// Whether optimization converged
    pub converged: bool,
    /// Number of iterations
    pub iterations: u32,
    /// Scenario analysis with optimized strategy
    pub analysis: ScenarioAnalysis,
}

/// Hedging strategy optimizer
pub struct HedgeOptimizer {
    /// Optimization objective
    objective: OptimizationObjective,
    /// Constraints
    constraints: OptimizationConstraints,
    /// Monte Carlo engine for evaluation
    mc_engine: MonteCarloEngine,
    /// Maximum iterations
    max_iterations: u32,
    /// Convergence tolerance
    tolerance: f64,
}

impl Default for HedgeOptimizer {
    fn default() -> Self {
        Self {
            objective: OptimizationObjective::MinimizeVariance,
            constraints: OptimizationConstraints::default(),
            mc_engine: MonteCarloEngine::new(5000),
            max_iterations: 100,
            tolerance: 0.001,
        }
    }
}

impl HedgeOptimizer {
    /// Create optimizer with specific objective
    pub fn new(objective: OptimizationObjective) -> Self {
        Self {
            objective,
            ..Default::default()
        }
    }

    /// Set constraints
    pub fn with_constraints(mut self, constraints: OptimizationConstraints) -> Self {
        self.constraints = constraints;
        self
    }

    /// Set Monte Carlo engine
    pub fn with_mc_engine(mut self, engine: MonteCarloEngine) -> Self {
        self.mc_engine = engine;
        self
    }

    /// Optimize hedging strategy for a scenario
    pub fn optimize(&self, scenario: &ForecastingScenario) -> OptimizationResult {
        // Get hedgeable risk factors
        let hedgeable_risks: Vec<_> = scenario
            .risk_factors
            .iter()
            .filter(|r| r.hedgeable)
            .collect();

        if hedgeable_risks.is_empty() {
            // No hedgeable risks - return empty strategy
            return self.create_empty_result(scenario);
        }

        // Calculate total exposure
        let total_exposure: f64 = hedgeable_risks
            .iter()
            .map(|r| r.impact * r.probability)
            .sum();

        // Initialize with proportional hedge
        let mut best_strategy =
            self.create_initial_strategy(scenario, &hedgeable_risks, total_exposure);
        let mut best_analysis = self.evaluate_strategy(scenario, &best_strategy);
        let mut best_objective = self.calculate_objective(&best_analysis);

        let initial_objective = best_objective;
        let mut iterations = 0;
        let mut converged = false;

        // Gradient-free optimization (coordinate descent)
        for iter in 0..self.max_iterations {
            iterations = iter + 1;
            let mut improved = false;

            for i in 0..best_strategy.positions.len() {
                // Try increasing position
                let mut test_strategy = best_strategy.clone();
                let step = (self.constraints.max_position_per_surface / 10).max(100) as i64;

                test_strategy.positions[i].target_size += step;
                if self.is_feasible(&test_strategy, total_exposure) {
                    let test_analysis = self.evaluate_strategy(scenario, &test_strategy);
                    let test_objective = self.calculate_objective(&test_analysis);

                    if self.is_better(test_objective, best_objective) {
                        best_strategy = test_strategy;
                        best_analysis = test_analysis;
                        best_objective = test_objective;
                        improved = true;
                        continue;
                    }
                }

                // Try decreasing position
                let mut test_strategy = best_strategy.clone();
                test_strategy.positions[i].target_size =
                    (test_strategy.positions[i].target_size - step).max(0);

                if self.is_feasible(&test_strategy, total_exposure) {
                    let test_analysis = self.evaluate_strategy(scenario, &test_strategy);
                    let test_objective = self.calculate_objective(&test_analysis);

                    if self.is_better(test_objective, best_objective) {
                        best_strategy = test_strategy;
                        best_analysis = test_analysis;
                        best_objective = test_objective;
                        improved = true;
                    }
                }
            }

            if !improved {
                // Try finer adjustments
                let fine_step = (self.constraints.max_position_per_surface / 50).max(10) as i64;
                let mut fine_improved = false;

                for i in 0..best_strategy.positions.len() {
                    for direction in [-1i64, 1i64] {
                        let mut test_strategy = best_strategy.clone();
                        test_strategy.positions[i].target_size =
                            (test_strategy.positions[i].target_size + direction * fine_step).max(0);

                        if self.is_feasible(&test_strategy, total_exposure) {
                            let test_analysis = self.evaluate_strategy(scenario, &test_strategy);
                            let test_objective = self.calculate_objective(&test_analysis);

                            if self.is_better(test_objective, best_objective) {
                                best_strategy = test_strategy;
                                best_analysis = test_analysis;
                                best_objective = test_objective;
                                fine_improved = true;
                                break;
                            }
                        }
                    }
                    if fine_improved {
                        break;
                    }
                }

                if !fine_improved {
                    converged = true;
                    break;
                }
            }
        }

        // Calculate improvement
        let objective_improvement = initial_objective - best_objective;
        let total_cost: f64 = best_strategy
            .positions
            .iter()
            .map(|p| p.estimated_cost)
            .sum();
        let cost_efficiency = if total_cost > 0.0 {
            objective_improvement / total_cost
        } else {
            f64::INFINITY
        };

        // Update hedge ratio
        let hedged_exposure: f64 = best_strategy
            .positions
            .iter()
            .map(|p| p.target_size as f64 * p.effectiveness)
            .sum();
        best_strategy.target_hedge_ratio = (hedged_exposure / total_exposure).min(1.0);

        OptimizationResult {
            strategy: best_strategy,
            objective_improvement,
            cost_efficiency,
            converged,
            iterations,
            analysis: best_analysis,
        }
    }

    /// Create initial strategy with proportional allocation
    fn create_initial_strategy(
        &self,
        scenario: &ForecastingScenario,
        hedgeable_risks: &[&RiskFactor],
        total_exposure: f64,
    ) -> HedgingStrategy {
        let max_budget = self
            .constraints
            .max_total_cost
            .min(total_exposure * self.constraints.max_cost_pct);

        // Allocate budget proportionally to risk impact
        let positions: Vec<HedgePosition> = hedgeable_risks
            .iter()
            .map(|risk| {
                let risk_share = (risk.impact * risk.probability) / total_exposure;
                let allocated_budget = max_budget * risk_share * 0.5; // Start with 50% of max
                let effectiveness = risk.hedge_effectiveness.unwrap_or(0.8);

                // Calculate position size from budget
                let cost_per_unit = allocated_budget / 1000.0; // Assume 1000 units
                let target_size = (allocated_budget / cost_per_unit.max(0.01)) as i64;

                HedgePosition {
                    surface_id: risk
                        .surface_id
                        .clone()
                        .unwrap_or_else(|| format!("HEDGE-{}", risk.id)),
                    target_size: target_size.min(self.constraints.max_position_per_surface),
                    hedged_risk_factor_id: risk.id,
                    effectiveness,
                    estimated_cost: allocated_budget,
                }
            })
            .collect();

        HedgingStrategy {
            name: "Optimized Strategy".to_string(),
            target_hedge_ratio: 0.5,
            max_hedge_cost_pct: self.constraints.max_cost_pct,
            positions,
            rebalance_frequency: scenario.hedging_strategy.rebalance_frequency,
        }
    }

    /// Check if strategy is feasible
    fn is_feasible(&self, strategy: &HedgingStrategy, total_exposure: f64) -> bool {
        let total_cost: f64 = strategy.positions.iter().map(|p| p.estimated_cost).sum();

        // Check cost constraints
        if total_cost > self.constraints.max_total_cost {
            return false;
        }
        if total_cost > total_exposure * self.constraints.max_cost_pct {
            return false;
        }

        // Check position limits
        for position in &strategy.positions {
            if position.target_size > self.constraints.max_position_per_surface {
                return false;
            }
            if position.target_size < 0 {
                return false;
            }
        }

        // Check hedge ratio bounds
        let hedged_exposure: f64 = strategy
            .positions
            .iter()
            .map(|p| p.target_size as f64 * p.effectiveness)
            .sum();
        let hedge_ratio = hedged_exposure / total_exposure;

        if hedge_ratio < self.constraints.min_hedge_ratio {
            return false;
        }
        if hedge_ratio > self.constraints.max_hedge_ratio {
            return false;
        }

        true
    }

    /// Evaluate strategy using Monte Carlo
    fn evaluate_strategy(
        &self,
        scenario: &ForecastingScenario,
        strategy: &HedgingStrategy,
    ) -> ScenarioAnalysis {
        // Create modified scenario with the test strategy
        let mut test_scenario = scenario.clone();
        test_scenario.hedging_strategy = strategy.clone();

        self.mc_engine.simulate(&test_scenario)
    }

    /// Calculate objective value
    fn calculate_objective(&self, analysis: &ScenarioAnalysis) -> f64 {
        match self.objective {
            OptimizationObjective::MinimizeVariance => analysis.hedged_case.std_deviation,
            OptimizationObjective::MinimizeVaR => analysis.hedged_case.var_95,
            OptimizationObjective::MinimizeCVaR => analysis.hedged_case.cvar_95,
            OptimizationObjective::MaximizeSharpe => {
                // Negative because we minimize
                let excess_return =
                    analysis.hedged_case.expected_value - analysis.base_case.expected_value;
                if analysis.hedged_case.std_deviation > 0.0 {
                    -excess_return / analysis.hedged_case.std_deviation
                } else {
                    0.0
                }
            }
            OptimizationObjective::MinimizeProbMiss => analysis.hedged_case.prob_miss_budget,
        }
    }

    /// Check if new objective is better than current
    fn is_better(&self, new_obj: f64, current_obj: f64) -> bool {
        match self.objective {
            OptimizationObjective::MaximizeSharpe => new_obj < current_obj - self.tolerance,
            _ => new_obj < current_obj - self.tolerance, // All others minimize
        }
    }

    /// Create empty result when no hedgeable risks
    fn create_empty_result(&self, scenario: &ForecastingScenario) -> OptimizationResult {
        let analysis = self.mc_engine.simulate(scenario);

        OptimizationResult {
            strategy: HedgingStrategy {
                name: "No Hedge".to_string(),
                target_hedge_ratio: 0.0,
                max_hedge_cost_pct: 0.0,
                positions: vec![],
                rebalance_frequency: RebalanceFrequency::Monthly,
            },
            objective_improvement: 0.0,
            cost_efficiency: 0.0,
            converged: true,
            iterations: 0,
            analysis,
        }
    }
}

/// What-if analyzer for sensitivity analysis
pub struct WhatIfAnalyzer {
    mc_engine: MonteCarloEngine,
}

impl Default for WhatIfAnalyzer {
    fn default() -> Self {
        Self {
            mc_engine: MonteCarloEngine::new(5000),
        }
    }
}

impl WhatIfAnalyzer {
    /// Analyze what-if scenario
    pub fn analyze(
        &self,
        base_scenario: &ForecastingScenario,
        changes: &[ParameterChange],
    ) -> WhatIfResult {
        // Run original analysis
        let original = self.mc_engine.simulate(base_scenario);

        // Apply changes
        let mut modified_scenario = base_scenario.clone();
        for change in changes {
            self.apply_change(&mut modified_scenario, change);
        }

        // Run modified analysis
        let modified = self.mc_engine.simulate(&modified_scenario);

        // Calculate sensitivity
        let sensitivity = if !changes.is_empty() {
            let output_change =
                modified.hedged_case.expected_value - original.hedged_case.expected_value;
            let input_change = changes[0].new_value; // Simplified - use first change
            if input_change != 0.0 {
                output_change / input_change
            } else {
                0.0
            }
        } else {
            0.0
        };

        WhatIfResult {
            request: WhatIfRequest {
                base_scenario_id: base_scenario.scenario_id,
                parameter_changes: changes.to_vec(),
            },
            original,
            modified,
            sensitivity,
        }
    }

    /// Apply a parameter change to scenario
    fn apply_change(&self, scenario: &mut ForecastingScenario, change: &ParameterChange) {
        // Parse the path and apply change
        let parts: Vec<&str> = change.path.split('.').collect();

        match parts.as_slice() {
            ["risk_factors", idx, "probability"] => {
                if let Ok(i) = idx.parse::<usize>() {
                    if i < scenario.risk_factors.len() {
                        scenario.risk_factors[i].probability = change.new_value;
                    }
                }
            }
            ["risk_factors", idx, "impact"] => {
                if let Ok(i) = idx.parse::<usize>() {
                    if i < scenario.risk_factors.len() {
                        scenario.risk_factors[i].impact = change.new_value;
                    }
                }
            }
            ["budget_assumptions", "base_revenue"] => {
                scenario.budget_assumptions.base_revenue = change.new_value;
            }
            ["budget_assumptions", "base_costs"] => {
                scenario.budget_assumptions.base_costs = change.new_value;
            }
            ["hedging_strategy", "target_hedge_ratio"] => {
                scenario.hedging_strategy.target_hedge_ratio = change.new_value;
            }
            _ => {
                // Unknown path - ignore
            }
        }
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
            name: "Test".to_string(),
            description: "Test scenario".to_string(),
            budget_assumptions: BudgetAssumptions {
                fiscal_year: 2024,
                base_revenue: 10_000_000.0,
                base_costs: 8_000_000.0,
                expected_margin: 0.20,
                currency: "USD".to_string(),
                assumptions: vec![],
            },
            risk_factors: vec![
                RiskFactor {
                    id: Uuid::new_v4(),
                    name: "Risk 1".to_string(),
                    category: RiskCategory::Regulatory,
                    surface_id: Some("SURFACE-1".to_string()),
                    probability: 0.3,
                    impact: 500_000.0,
                    impact_distribution: Distribution::Fixed { value: 500_000.0 },
                    correlations: vec![],
                    hedgeable: true,
                    hedge_effectiveness: Some(0.8),
                },
                RiskFactor {
                    id: Uuid::new_v4(),
                    name: "Risk 2".to_string(),
                    category: RiskCategory::Market,
                    surface_id: Some("SURFACE-2".to_string()),
                    probability: 0.2,
                    impact: 300_000.0,
                    impact_distribution: Distribution::Fixed { value: 300_000.0 },
                    correlations: vec![],
                    hedgeable: true,
                    hedge_effectiveness: Some(0.7),
                },
            ],
            timeline_expectations: TimelineExpectations {
                milestones: vec![],
                expected_events: vec![],
                planning_horizon_months: 12,
            },
            hedging_strategy: HedgingStrategy {
                name: "Initial".to_string(),
                target_hedge_ratio: 0.5,
                max_hedge_cost_pct: 0.05,
                positions: vec![],
                rebalance_frequency: RebalanceFrequency::Monthly,
            },
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn test_optimizer_creation() {
        let optimizer = HedgeOptimizer::new(OptimizationObjective::MinimizeVariance);
        assert_eq!(optimizer.objective, OptimizationObjective::MinimizeVariance);
    }

    #[test]
    fn test_optimization() {
        let optimizer = HedgeOptimizer::new(OptimizationObjective::MinimizeVariance)
            .with_constraints(OptimizationConstraints {
                max_total_cost: 100_000.0,
                max_cost_pct: 0.10,
                min_hedge_ratio: 0.0,
                max_hedge_ratio: 1.0,
                max_position_per_surface: 5000,
            });

        let scenario = create_test_scenario();
        let result = optimizer.optimize(&scenario);

        assert!(!result.strategy.positions.is_empty());
        assert!(result.iterations > 0);
    }

    #[test]
    fn test_what_if_analysis() {
        let analyzer = WhatIfAnalyzer::default();
        let scenario = create_test_scenario();

        let changes = vec![ParameterChange {
            path: "risk_factors.0.probability".to_string(),
            new_value: 0.5,
        }];

        let result = analyzer.analyze(&scenario, &changes);

        assert_eq!(result.request.parameter_changes.len(), 1);
        // Higher probability should generally increase risk
    }

    #[test]
    fn test_empty_hedgeable_risks() {
        let optimizer = HedgeOptimizer::new(OptimizationObjective::MinimizeVariance);

        let mut scenario = create_test_scenario();
        for risk in &mut scenario.risk_factors {
            risk.hedgeable = false;
        }

        let result = optimizer.optimize(&scenario);

        assert!(result.strategy.positions.is_empty());
        assert_eq!(result.strategy.target_hedge_ratio, 0.0);
        assert!(result.converged);
    }
}
