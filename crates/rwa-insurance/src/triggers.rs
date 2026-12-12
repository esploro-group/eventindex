//! Trigger Evaluation Engine
//!
//! Evaluates parametric trigger conditions against real-time data feeds.

use crate::types::*;
use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::collections::HashMap;
use uuid::Uuid;

/// Trigger evaluation engine
pub struct TriggerEngine {
    /// Data feed clients
    data_feeds: HashMap<String, Box<dyn DataFeedClient>>,
    /// Trigger cache
    triggers: HashMap<Uuid, ParametricTrigger>,
}

impl TriggerEngine {
    /// Create a new trigger engine
    pub fn new() -> Self {
        Self {
            data_feeds: HashMap::new(),
            triggers: HashMap::new(),
        }
    }

    /// Register a data feed client
    pub fn register_feed(&mut self, name: &str, client: Box<dyn DataFeedClient>) {
        self.data_feeds.insert(name.to_string(), client);
    }

    /// Register a trigger for monitoring
    pub fn register_trigger(&mut self, trigger: ParametricTrigger) {
        self.triggers.insert(trigger.trigger_id, trigger);
    }

    /// Evaluate a specific trigger
    pub async fn evaluate_trigger(&self, trigger_id: Uuid) -> Result<TriggerEvaluation> {
        let trigger = self
            .triggers
            .get(&trigger_id)
            .ok_or_else(|| anyhow!("Trigger not found: {}", trigger_id))?;

        self.evaluate(trigger).await
    }

    /// Evaluate a trigger against current data
    pub async fn evaluate(&self, trigger: &ParametricTrigger) -> Result<TriggerEvaluation> {
        let timestamp = Utc::now();
        let mut condition_results = Vec::new();
        let mut data_snapshot = serde_json::Map::new();

        // Evaluate hurricane condition
        if let Some(ref hurricane) = trigger.conditions.noaa_hurricane_category {
            let result = self.evaluate_hurricane(hurricane).await?;
            data_snapshot.insert("hurricane".to_string(), result.actual_value.clone());
            condition_results.push(result);
        }

        // Evaluate outage condition
        if let Some(ref outage) = trigger.conditions.iso_outage {
            let result = self.evaluate_outage(outage).await?;
            data_snapshot.insert("outage".to_string(), result.actual_value.clone());
            condition_results.push(result);
        }

        // Evaluate port congestion
        if let Some(ref congestion) = trigger.conditions.port_congestion {
            let result = self.evaluate_congestion(congestion).await?;
            data_snapshot.insert("congestion".to_string(), result.actual_value.clone());
            condition_results.push(result);
        }

        // Evaluate temperature condition
        if let Some(ref temp) = trigger.conditions.temperature {
            let result = self.evaluate_temperature(temp).await?;
            data_snapshot.insert("temperature".to_string(), result.actual_value.clone());
            condition_results.push(result);
        }

        // Evaluate precipitation condition
        if let Some(ref precip) = trigger.conditions.precipitation {
            let result = self.evaluate_precipitation(precip).await?;
            data_snapshot.insert("precipitation".to_string(), result.actual_value.clone());
            condition_results.push(result);
        }

        // Evaluate custom conditions
        for custom in &trigger.conditions.custom_conditions {
            let result = self.evaluate_custom(custom).await?;
            data_snapshot.insert(custom.name.clone(), result.actual_value.clone());
            condition_results.push(result);
        }

        // Determine if triggered based on operator
        let triggered = self.check_trigger_logic(&condition_results, &trigger.conditions.operator);

        // Calculate payout if triggered
        let calculated_payout = if triggered {
            Some(self.calculate_payout(&trigger.payout_formula, &condition_results))
        } else {
            None
        };

        Ok(TriggerEvaluation {
            trigger_id: trigger.trigger_id,
            timestamp,
            triggered,
            condition_results,
            calculated_payout,
            data_snapshot: Value::Object(data_snapshot),
        })
    }

    /// Check if trigger conditions are met based on logical operator
    fn check_trigger_logic(
        &self,
        results: &[ConditionResult],
        operator: &ConditionOperator,
    ) -> bool {
        if results.is_empty() {
            return false;
        }

        match operator {
            ConditionOperator::And => results.iter().all(|r| r.met),
            ConditionOperator::Or => results.iter().any(|r| r.met),
            ConditionOperator::AtLeast { count } => {
                results.iter().filter(|r| r.met).count() >= *count as usize
            }
        }
    }

    /// Calculate payout based on formula and conditions
    fn calculate_payout(&self, formula: &PayoutFormula, results: &[ConditionResult]) -> f64 {
        let base_payout = match &formula.formula_type {
            FormulaType::Fixed => formula.base_payout,
            FormulaType::Linear { slope, intercept } => {
                // Use first numeric condition value for linear scaling
                let value = self.extract_numeric_value(results);
                slope * value + intercept
            }
            FormulaType::Stepped { steps } => {
                let value = self.extract_numeric_value(results);
                let mut payout = 0.0;
                for step in steps {
                    if value >= step.threshold {
                        payout = step.payout;
                    }
                }
                payout
            }
            FormulaType::Custom { expression: _ } => {
                // Custom expression evaluation would require a proper expression parser
                formula.base_payout
            }
        };

        // Apply scaling factors
        let mut scaled_payout = base_payout;
        for factor in &formula.scaling_factors {
            if factor.condition.is_none() {
                scaled_payout *= factor.multiplier;
            }
            // TODO: Evaluate condition expressions for conditional scaling
        }

        // Apply deductible and cap
        let after_deductible = (scaled_payout - formula.deductible).max(0.0);
        after_deductible.min(formula.max_payout)
    }

    /// Extract numeric value from condition results for scaling
    fn extract_numeric_value(&self, results: &[ConditionResult]) -> f64 {
        for result in results {
            // Try direct numeric value
            if let Some(value) = result.actual_value.as_f64() {
                return value;
            }
            if let Some(value) = result.actual_value.as_i64() {
                return value as f64;
            }
            // Try nested values in object (e.g., {"category": 4})
            if let Some(obj) = result.actual_value.as_object() {
                for (_, v) in obj {
                    if let Some(value) = v.as_f64() {
                        return value;
                    }
                    if let Some(value) = v.as_i64() {
                        return value as f64;
                    }
                }
            }
        }
        0.0
    }

    /// Evaluate hurricane condition
    async fn evaluate_hurricane(&self, condition: &HurricaneCondition) -> Result<ConditionResult> {
        // Get NOAA data
        let noaa_data = if let Some(client) = self.data_feeds.get("noaa") {
            client.fetch_current(&condition.region.name).await?
        } else {
            // Return mock data if no client registered
            serde_json::json!({
                "category": 0,
                "wind_speed_mph": 50,
                "region": condition.region.name
            })
        };

        let category = noaa_data
            .get("category")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u8;

        let met = category >= condition.min_category
            && condition.max_category.map_or(true, |max| category <= max);

        Ok(ConditionResult {
            condition_id: "hurricane".to_string(),
            met,
            actual_value: serde_json::json!({ "category": category }),
            threshold_value: serde_json::json!({
                "min_category": condition.min_category,
                "max_category": condition.max_category
            }),
            data_source: "NOAA".to_string(),
        })
    }

    /// Evaluate power outage condition
    async fn evaluate_outage(&self, condition: &OutageCondition) -> Result<ConditionResult> {
        let iso_data = if let Some(client) = self.data_feeds.get("iso") {
            client.fetch_current(&condition.iso_region).await?
        } else {
            serde_json::json!({
                "duration_hours": 0,
                "affected_customers": 0,
                "outage_type": "None"
            })
        };

        let duration = iso_data
            .get("duration_hours")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;

        let affected = iso_data
            .get("affected_customers")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);

        let mut met = duration >= condition.min_duration_hours;
        if let Some(min_affected) = condition.min_affected_customers {
            met = met && affected >= min_affected;
        }

        Ok(ConditionResult {
            condition_id: "outage".to_string(),
            met,
            actual_value: serde_json::json!({
                "duration_hours": duration,
                "affected_customers": affected
            }),
            threshold_value: serde_json::json!({
                "min_duration_hours": condition.min_duration_hours,
                "min_affected_customers": condition.min_affected_customers
            }),
            data_source: "ISO".to_string(),
        })
    }

    /// Evaluate port congestion condition
    async fn evaluate_congestion(
        &self,
        condition: &CongestionCondition,
    ) -> Result<ConditionResult> {
        let port_data = if let Some(client) = self.data_feeds.get("port") {
            client.fetch_current(&condition.port_id).await?
        } else {
            serde_json::json!({
                "duration_days": 0,
                "severity": "Low"
            })
        };

        let duration = port_data
            .get("duration_days")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;

        let severity_str = port_data
            .get("severity")
            .and_then(|v| v.as_str())
            .unwrap_or("Low");

        let severity = match severity_str {
            "Critical" => CongestionSeverity::Critical,
            "Severe" => CongestionSeverity::Severe,
            "High" => CongestionSeverity::High,
            "Moderate" => CongestionSeverity::Moderate,
            _ => CongestionSeverity::Low,
        };

        let met = duration >= condition.min_duration_days && severity >= condition.min_severity;

        Ok(ConditionResult {
            condition_id: "congestion".to_string(),
            met,
            actual_value: serde_json::json!({
                "duration_days": duration,
                "severity": severity_str
            }),
            threshold_value: serde_json::json!({
                "min_duration_days": condition.min_duration_days,
                "min_severity": format!("{:?}", condition.min_severity)
            }),
            data_source: "PortAuthority".to_string(),
        })
    }

    /// Evaluate temperature condition
    async fn evaluate_temperature(
        &self,
        condition: &TemperatureCondition,
    ) -> Result<ConditionResult> {
        let weather_data = if let Some(client) = self.data_feeds.get("noaa") {
            client.fetch_current(&condition.location.name).await?
        } else {
            serde_json::json!({
                "temperature_celsius": 20.0,
                "consecutive_days": 0
            })
        };

        let temp = weather_data
            .get("temperature_celsius")
            .and_then(|v| v.as_f64())
            .unwrap_or(20.0);

        let consecutive = weather_data
            .get("consecutive_days")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;

        let temp_met = match condition.threshold_type {
            ThresholdType::Above => temp > condition.threshold_celsius,
            ThresholdType::Below => temp < condition.threshold_celsius,
            ThresholdType::Within { tolerance } => {
                (temp - condition.threshold_celsius).abs() <= tolerance
            }
        };

        let met = temp_met && consecutive >= condition.consecutive_days;

        Ok(ConditionResult {
            condition_id: "temperature".to_string(),
            met,
            actual_value: serde_json::json!({
                "temperature_celsius": temp,
                "consecutive_days": consecutive
            }),
            threshold_value: serde_json::json!({
                "threshold_celsius": condition.threshold_celsius,
                "consecutive_days": condition.consecutive_days,
                "threshold_type": format!("{:?}", condition.threshold_type)
            }),
            data_source: "NOAA".to_string(),
        })
    }

    /// Evaluate precipitation condition
    async fn evaluate_precipitation(
        &self,
        condition: &PrecipitationCondition,
    ) -> Result<ConditionResult> {
        let weather_data = if let Some(client) = self.data_feeds.get("noaa") {
            client.fetch_current(&condition.location.name).await?
        } else {
            serde_json::json!({
                "precipitation_mm": 0.0,
                "time_window_hours": condition.time_window_hours
            })
        };

        let precip = weather_data
            .get("precipitation_mm")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);

        let met = match condition.threshold_type {
            ThresholdType::Above => precip > condition.threshold_mm,
            ThresholdType::Below => precip < condition.threshold_mm,
            ThresholdType::Within { tolerance } => {
                (precip - condition.threshold_mm).abs() <= tolerance
            }
        };

        Ok(ConditionResult {
            condition_id: "precipitation".to_string(),
            met,
            actual_value: serde_json::json!({
                "precipitation_mm": precip,
                "time_window_hours": condition.time_window_hours
            }),
            threshold_value: serde_json::json!({
                "threshold_mm": condition.threshold_mm,
                "threshold_type": format!("{:?}", condition.threshold_type)
            }),
            data_source: "NOAA".to_string(),
        })
    }

    /// Evaluate custom condition
    async fn evaluate_custom(&self, condition: &CustomCondition) -> Result<ConditionResult> {
        let data_source_name = match &condition.data_source {
            DataSource::NOAA { endpoint: _ } => "noaa",
            DataSource::ISO { region: _ } => "iso",
            DataSource::PortAuthority { port_id: _ } => "port",
            DataSource::EventIndex { surface_id: _ } => "eventindex",
            DataSource::CustomAPI { url: _, auth: _ } => "custom",
        };

        let location = match &condition.data_source {
            DataSource::NOAA { endpoint } => endpoint.clone(),
            DataSource::ISO { region } => region.clone(),
            DataSource::PortAuthority { port_id } => port_id.clone(),
            DataSource::EventIndex { surface_id } => surface_id.clone(),
            DataSource::CustomAPI { url, auth: _ } => url.clone(),
        };

        let data = if let Some(client) = self.data_feeds.get(data_source_name) {
            client.fetch_current(&location).await?
        } else {
            serde_json::json!({})
        };

        let actual_value = data.get(&condition.field).cloned().unwrap_or(Value::Null);

        let met = self.compare_values(&actual_value, &condition.threshold, &condition.operator);

        Ok(ConditionResult {
            condition_id: condition.name.clone(),
            met,
            actual_value,
            threshold_value: condition.threshold.clone(),
            data_source: data_source_name.to_string(),
        })
    }

    /// Compare values based on operator
    fn compare_values(
        &self,
        actual: &Value,
        threshold: &Value,
        operator: &ComparisonOperator,
    ) -> bool {
        match operator {
            ComparisonOperator::Equal => actual == threshold,
            ComparisonOperator::NotEqual => actual != threshold,
            ComparisonOperator::GreaterThan => {
                self.compare_numeric(actual, threshold, |a, b| a > b)
            }
            ComparisonOperator::GreaterOrEqual => {
                self.compare_numeric(actual, threshold, |a, b| a >= b)
            }
            ComparisonOperator::LessThan => self.compare_numeric(actual, threshold, |a, b| a < b),
            ComparisonOperator::LessOrEqual => {
                self.compare_numeric(actual, threshold, |a, b| a <= b)
            }
            ComparisonOperator::Contains => {
                if let (Some(a), Some(b)) = (actual.as_str(), threshold.as_str()) {
                    a.contains(b)
                } else {
                    false
                }
            }
            ComparisonOperator::StartsWith => {
                if let (Some(a), Some(b)) = (actual.as_str(), threshold.as_str()) {
                    a.starts_with(b)
                } else {
                    false
                }
            }
        }
    }

    /// Compare numeric values
    fn compare_numeric<F>(&self, actual: &Value, threshold: &Value, cmp: F) -> bool
    where
        F: Fn(f64, f64) -> bool,
    {
        let a = actual
            .as_f64()
            .or_else(|| actual.as_i64().map(|v| v as f64));
        let b = threshold
            .as_f64()
            .or_else(|| threshold.as_i64().map(|v| v as f64));

        match (a, b) {
            (Some(a), Some(b)) => cmp(a, b),
            _ => false,
        }
    }

    /// Create a claim from a triggered evaluation
    pub fn create_claim(
        &self,
        trigger: &ParametricTrigger,
        evaluation: TriggerEvaluation,
    ) -> Option<Claim> {
        if !evaluation.triggered {
            return None;
        }

        let amount = evaluation.calculated_payout?;

        Some(Claim {
            claim_id: Uuid::new_v4(),
            trigger_id: trigger.trigger_id,
            policy_id: trigger.policy_id.clone(),
            amount,
            currency: trigger.payout_formula.currency.clone(),
            status: ClaimStatus::Pending,
            evaluation,
            created_at: Utc::now(),
            paid_at: None,
            transaction_id: None,
        })
    }
}

impl Default for TriggerEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// Trait for data feed clients
#[async_trait::async_trait]
pub trait DataFeedClient: Send + Sync {
    /// Fetch current data for a location/identifier
    async fn fetch_current(&self, location: &str) -> Result<Value>;

    /// Fetch historical data for a time range
    async fn fetch_historical(
        &self,
        location: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<Value>>;

    /// Get feed name
    fn name(&self) -> &str;
}

/// Mock data feed for testing
pub struct MockDataFeed {
    name: String,
    data: HashMap<String, Value>,
}

impl MockDataFeed {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            data: HashMap::new(),
        }
    }

    pub fn with_data(mut self, location: &str, data: Value) -> Self {
        self.data.insert(location.to_string(), data);
        self
    }
}

#[async_trait::async_trait]
impl DataFeedClient for MockDataFeed {
    async fn fetch_current(&self, location: &str) -> Result<Value> {
        Ok(self.data.get(location).cloned().unwrap_or(Value::Null))
    }

    async fn fetch_historical(
        &self,
        location: &str,
        _from: DateTime<Utc>,
        _to: DateTime<Utc>,
    ) -> Result<Vec<Value>> {
        Ok(vec![self
            .data
            .get(location)
            .cloned()
            .unwrap_or(Value::Null)])
    }

    fn name(&self) -> &str {
        &self.name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_trigger() -> ParametricTrigger {
        ParametricTrigger {
            trigger_id: Uuid::new_v4(),
            policy_id: "POL-001".to_string(),
            surface_id: "HURRICANE-FL".to_string(),
            conditions: TriggerConditions {
                noaa_hurricane_category: Some(HurricaneCondition {
                    min_category: 3,
                    max_category: Some(5),
                    region: GeographicRegion {
                        name: "Florida".to_string(),
                        region_type: RegionType::USState,
                        bounds: None,
                    },
                    observation_window_hours: 24,
                }),
                iso_outage: None,
                port_congestion: None,
                temperature: None,
                precipitation: None,
                custom_conditions: vec![],
                operator: ConditionOperator::And,
            },
            payout_formula: PayoutFormula {
                formula_type: FormulaType::Stepped {
                    steps: vec![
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
                },
                base_payout: 0.0,
                max_payout: 1_000_000.0,
                currency: "USD".to_string(),
                deductible: 10_000.0,
                scaling_factors: vec![],
            },
            status: TriggerStatus::Active,
            created_at: Utc::now(),
            last_evaluated: None,
        }
    }

    #[tokio::test]
    async fn test_trigger_evaluation_not_triggered() {
        let engine = TriggerEngine::new();
        let trigger = create_test_trigger();

        let eval = engine.evaluate(&trigger).await.unwrap();

        assert!(!eval.triggered);
        assert!(eval.calculated_payout.is_none());
    }

    #[tokio::test]
    async fn test_trigger_evaluation_with_mock_data() {
        let mut engine = TriggerEngine::new();

        // Register mock NOAA feed with hurricane data
        let noaa_feed = MockDataFeed::new("noaa").with_data(
            "Florida",
            serde_json::json!({
                "category": 4,
                "wind_speed_mph": 150,
                "region": "Florida"
            }),
        );
        engine.register_feed("noaa", Box::new(noaa_feed));

        let trigger = create_test_trigger();
        let eval = engine.evaluate(&trigger).await.unwrap();

        assert!(eval.triggered);
        assert!(eval.calculated_payout.is_some());
        // Category 4 should trigger $500,000 payout minus $10,000 deductible
        let payout = eval.calculated_payout.unwrap();
        assert!((payout - 490_000.0).abs() < 0.01);
    }

    #[tokio::test]
    async fn test_or_condition_operator() {
        let mut trigger = create_test_trigger();
        trigger.conditions.operator = ConditionOperator::Or;
        trigger.conditions.temperature = Some(TemperatureCondition {
            threshold_type: ThresholdType::Above,
            threshold_celsius: 35.0,
            consecutive_days: 1,
            location: GeographicRegion {
                name: "Florida".to_string(),
                region_type: RegionType::USState,
                bounds: None,
            },
        });

        let mut engine = TriggerEngine::new();

        // Only temperature condition met
        let noaa_feed = MockDataFeed::new("noaa").with_data(
            "Florida",
            serde_json::json!({
                "category": 1,  // Below threshold
                "temperature_celsius": 40.0,
                "consecutive_days": 3
            }),
        );
        engine.register_feed("noaa", Box::new(noaa_feed));

        let eval = engine.evaluate(&trigger).await.unwrap();

        // Should trigger because OR operator and temperature condition met
        assert!(eval.triggered);
    }

    #[tokio::test]
    async fn test_claim_creation() {
        let mut engine = TriggerEngine::new();

        let noaa_feed = MockDataFeed::new("noaa").with_data(
            "Florida",
            serde_json::json!({
                "category": 5,
                "wind_speed_mph": 180
            }),
        );
        engine.register_feed("noaa", Box::new(noaa_feed));

        let trigger = create_test_trigger();
        let eval = engine.evaluate(&trigger).await.unwrap();

        assert!(eval.triggered);

        let claim = engine.create_claim(&trigger, eval).unwrap();

        assert_eq!(claim.policy_id, "POL-001");
        assert_eq!(claim.currency, "USD");
        assert_eq!(claim.status, ClaimStatus::Pending);
        // Category 5 = $1,000,000 - $10,000 deductible = $990,000
        assert!((claim.amount - 990_000.0).abs() < 0.01);
    }

    #[test]
    fn test_compare_values() {
        let engine = TriggerEngine::new();

        // Numeric comparisons
        assert!(engine.compare_values(
            &serde_json::json!(10),
            &serde_json::json!(5),
            &ComparisonOperator::GreaterThan
        ));

        assert!(engine.compare_values(
            &serde_json::json!(3.5),
            &serde_json::json!(3.5),
            &ComparisonOperator::Equal
        ));

        // String comparisons
        assert!(engine.compare_values(
            &serde_json::json!("hello world"),
            &serde_json::json!("world"),
            &ComparisonOperator::Contains
        ));

        assert!(engine.compare_values(
            &serde_json::json!("prefix_value"),
            &serde_json::json!("prefix"),
            &ComparisonOperator::StartsWith
        ));
    }

    #[test]
    fn test_payout_calculation_fixed() {
        let engine = TriggerEngine::new();
        let formula = PayoutFormula {
            formula_type: FormulaType::Fixed,
            base_payout: 50_000.0,
            max_payout: 100_000.0,
            currency: "USD".to_string(),
            deductible: 5_000.0,
            scaling_factors: vec![],
        };

        let payout = engine.calculate_payout(&formula, &[]);
        assert!((payout - 45_000.0).abs() < 0.01);
    }

    #[test]
    fn test_payout_calculation_linear() {
        let engine = TriggerEngine::new();
        let formula = PayoutFormula {
            formula_type: FormulaType::Linear {
                slope: 10_000.0,
                intercept: 0.0,
            },
            base_payout: 0.0,
            max_payout: 100_000.0,
            currency: "USD".to_string(),
            deductible: 0.0,
            scaling_factors: vec![],
        };

        let results = vec![ConditionResult {
            condition_id: "test".to_string(),
            met: true,
            actual_value: serde_json::json!(5.0),
            threshold_value: serde_json::json!(3.0),
            data_source: "test".to_string(),
        }];

        let payout = engine.calculate_payout(&formula, &results);
        // slope * 5 + intercept = 50,000
        assert!((payout - 50_000.0).abs() < 0.01);
    }

    #[test]
    fn test_payout_with_scaling_factor() {
        let engine = TriggerEngine::new();
        let formula = PayoutFormula {
            formula_type: FormulaType::Fixed,
            base_payout: 100_000.0,
            max_payout: 200_000.0,
            currency: "USD".to_string(),
            deductible: 0.0,
            scaling_factors: vec![ScalingFactor {
                name: "severity".to_string(),
                multiplier: 1.5,
                condition: None, // Always apply
            }],
        };

        let payout = engine.calculate_payout(&formula, &[]);
        // 100,000 * 1.5 = 150,000
        assert!((payout - 150_000.0).abs() < 0.01);
    }

    #[test]
    fn test_payout_capped_at_max() {
        let engine = TriggerEngine::new();
        let formula = PayoutFormula {
            formula_type: FormulaType::Fixed,
            base_payout: 200_000.0,
            max_payout: 100_000.0,
            currency: "USD".to_string(),
            deductible: 0.0,
            scaling_factors: vec![],
        };

        let payout = engine.calculate_payout(&formula, &[]);
        // Should be capped at max_payout
        assert!((payout - 100_000.0).abs() < 0.01);
    }
}
