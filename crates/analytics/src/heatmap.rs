//! Delta-of-Delay Heatmap Generation
//!
//! Generates heatmaps showing how probability and dollar impact change
//! with different delay scenarios for event surfaces.
//!
//! Key concepts:
//! - Delta: Change in probability for a given delay
//! - Delay: Days from original expected resolution
//! - Dollar Impact: Financial impact per contract for a given delay

use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use crate::store::{AnalyticsResult, AnalyticsStore, TimeResolution};
use crate::types::*;

/// Heatmap generator configuration
pub struct HeatmapConfig {
    /// Maximum delay days to model
    pub max_delay_days: i32,
    /// Step size for delay scenarios
    pub delay_step: i32,
    /// Contract notional value for dollar impact
    pub contract_notional: f64,
    /// Base discount rate for time value
    pub discount_rate: f64,
}

impl Default for HeatmapConfig {
    fn default() -> Self {
        Self {
            max_delay_days: 90,
            delay_step: 7,          // Weekly steps
            contract_notional: 1.0, // $1 per contract
            discount_rate: 0.05,    // 5% annual
        }
    }
}

/// Delta-of-delay heatmap generator
pub struct HeatmapGenerator {
    config: HeatmapConfig,
}

impl Default for HeatmapGenerator {
    fn default() -> Self {
        Self {
            config: HeatmapConfig::default(),
        }
    }
}

impl HeatmapGenerator {
    /// Create with custom configuration
    pub fn new(config: HeatmapConfig) -> Self {
        Self { config }
    }

    /// Generate heatmap from current probability and surface characteristics
    pub fn generate(
        &self,
        surface_id: &str,
        current_probability: f64,
        resolution_date: DateTime<Utc>,
        surface_type: SurfaceType,
    ) -> DeltaHeatmap {
        let now = Utc::now();
        let original_days_to_resolution = (resolution_date - now).num_days() as i32;

        let mut cells = Vec::new();
        let mut max_delta = f64::NEG_INFINITY;
        let mut min_delta = f64::INFINITY;
        let mut weighted_delta_sum = 0.0;
        let mut total_weight = 0.0;

        // Generate cells for each delay scenario
        let num_steps = self.config.max_delay_days / self.config.delay_step;
        for i in 0..=num_steps {
            let delay_days = i * self.config.delay_step;

            let cell = self.calculate_cell(
                current_probability,
                original_days_to_resolution,
                delay_days,
                &surface_type,
            );

            max_delta = max_delta.max(cell.delta);
            min_delta = min_delta.min(cell.delta);

            // Weight by confidence for average
            weighted_delta_sum += cell.delta * cell.confidence;
            total_weight += cell.confidence;

            cells.push(cell);
        }

        let avg_delta = if total_weight > 0.0 {
            weighted_delta_sum / total_weight
        } else {
            0.0
        };

        DeltaHeatmap {
            id: Uuid::new_v4(),
            surface_id: surface_id.to_string(),
            timestamp: now,
            resolution_date,
            cells,
            max_delta,
            min_delta,
            avg_delta,
        }
    }

    /// Generate heatmap from store data
    pub async fn generate_from_store<S: AnalyticsStore>(
        &self,
        store: &S,
        surface_id: &str,
        resolution_date: DateTime<Utc>,
        surface_type: SurfaceType,
        lookback_days: i64,
    ) -> AnalyticsResult<DeltaHeatmap> {
        let now = Utc::now();
        let from = now - Duration::days(lookback_days);

        // Get current probability from latest price
        let latest = store.get_latest_price(surface_id).await?;
        let current_probability = latest.map(|p| p.mid).unwrap_or(0.5);

        // Get historical volatility for confidence calculation
        let prices = store
            .query_prices(surface_id, from, now, TimeResolution::Day)
            .await?;
        let historical: Vec<f64> = prices.iter().map(|p| p.mid).collect();

        let volatility = Self::calculate_volatility(&historical);

        let mut heatmap = self.generate(
            surface_id,
            current_probability,
            resolution_date,
            surface_type,
        );

        // Adjust confidence based on historical volatility
        if let Some(vol) = volatility {
            for cell in &mut heatmap.cells {
                // Higher volatility = lower confidence in delay predictions
                cell.confidence *= 1.0 / (1.0 + vol);
            }
        }

        Ok(heatmap)
    }

    /// Generate comparative heatmap for multiple surfaces
    pub fn generate_comparative(
        &self,
        surfaces: &[(String, f64, DateTime<Utc>, SurfaceType)],
    ) -> Vec<DeltaHeatmap> {
        surfaces
            .iter()
            .map(|(id, prob, resolution, surface_type)| {
                self.generate(id, *prob, *resolution, surface_type.clone())
            })
            .collect()
    }

    // ============ Internal Methods ============

    /// Calculate a single heatmap cell
    fn calculate_cell(
        &self,
        current_probability: f64,
        original_days: i32,
        delay_days: i32,
        surface_type: &SurfaceType,
    ) -> HeatmapCell {
        let _new_total_days = original_days + delay_days;

        // Calculate probability delta based on surface type
        let delta = self.calculate_probability_delta(
            current_probability,
            original_days,
            delay_days,
            surface_type,
        );

        // Calculate dollar impact
        let dollar_impact = self.calculate_dollar_impact(current_probability, delta, delay_days);

        // Calculate confidence (decreases with longer delays and uncertainty)
        let confidence = self.calculate_confidence(original_days, delay_days, surface_type);

        HeatmapCell {
            delay_days,
            delta,
            dollar_impact,
            confidence,
        }
    }

    /// Calculate probability delta for a given delay
    fn calculate_probability_delta(
        &self,
        current_probability: f64,
        original_days: i32,
        delay_days: i32,
        surface_type: &SurfaceType,
    ) -> f64 {
        if delay_days == 0 {
            return 0.0;
        }

        // Different surface types have different delay characteristics
        let base_impact = match surface_type {
            // FDA approvals: delays often negative for probability
            SurfaceType::FDAApproval => {
                // Each week of delay reduces approval probability
                let weekly_impact = -0.02; // 2% reduction per week
                (delay_days as f64 / 7.0) * weekly_impact
            }

            // Clinical trials: delays slightly negative
            SurfaceType::ClinicalTrial => {
                let weekly_impact = -0.01;
                (delay_days as f64 / 7.0) * weekly_impact
            }

            // Earnings: delays can go either way, assume slight negative
            SurfaceType::Earnings => {
                let weekly_impact = -0.005;
                (delay_days as f64 / 7.0) * weekly_impact
            }

            // Economic data: delays often mean revisions, slight negative
            SurfaceType::EconomicData => {
                let weekly_impact = -0.01;
                (delay_days as f64 / 7.0) * weekly_impact
            }

            // Regulatory: significant negative impact from delays
            SurfaceType::Regulatory => {
                let weekly_impact = -0.025;
                (delay_days as f64 / 7.0) * weekly_impact
            }

            // Generic: moderate negative
            SurfaceType::Generic => {
                let weekly_impact = -0.015;
                (delay_days as f64 / 7.0) * weekly_impact
            }
        };

        // Mean reversion factor - extreme probabilities are more affected
        let mean_reversion = if current_probability > 0.7 {
            // High probability events: delays hurt more
            base_impact * 1.5
        } else if current_probability < 0.3 {
            // Low probability events: delays help slightly (more time for turnaround)
            base_impact * 0.5
        } else {
            base_impact
        };

        // Time decay factor - longer original timelines are less affected
        let time_factor = 30.0 / (original_days.max(1) as f64 + 30.0);

        mean_reversion * time_factor
    }

    /// Calculate dollar impact per contract
    fn calculate_dollar_impact(
        &self,
        current_probability: f64,
        delta: f64,
        delay_days: i32,
    ) -> f64 {
        // Direct probability impact
        let probability_impact = delta * self.config.contract_notional;

        // Time value of money adjustment
        let daily_rate = self.config.discount_rate / 365.0;
        let discount_factor = (-daily_rate * delay_days as f64).exp();
        let time_value_cost =
            (1.0 - discount_factor) * current_probability * self.config.contract_notional;

        probability_impact - time_value_cost
    }

    /// Calculate confidence in the delay estimate
    fn calculate_confidence(
        &self,
        original_days: i32,
        delay_days: i32,
        surface_type: &SurfaceType,
    ) -> f64 {
        // Base confidence decreases with delay length
        let delay_decay = (-delay_days as f64 / 60.0).exp();

        // Confidence based on surface type predictability
        let type_factor = match surface_type {
            SurfaceType::FDAApproval => 0.8, // Well-documented process
            SurfaceType::ClinicalTrial => 0.7,
            SurfaceType::Earnings => 0.6, // More variable
            SurfaceType::EconomicData => 0.75,
            SurfaceType::Regulatory => 0.65,
            SurfaceType::Generic => 0.5,
        };

        // Time horizon factor - near-term more certain
        let horizon_factor = 30.0 / (original_days.max(1) as f64 + 30.0);

        (delay_decay * type_factor * (0.5 + 0.5 * horizon_factor)).clamp(0.0, 1.0)
    }

    /// Calculate historical volatility
    fn calculate_volatility(prices: &[f64]) -> Option<f64> {
        if prices.len() < 2 {
            return None;
        }

        let returns: Vec<f64> = prices
            .windows(2)
            .map(|w| (w[1] - w[0]) / w[0].max(0.001))
            .collect();

        if returns.is_empty() {
            return None;
        }

        let mean: f64 = returns.iter().sum::<f64>() / returns.len() as f64;
        let variance: f64 =
            returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / (returns.len() - 1) as f64;

        Some(variance.sqrt())
    }
}

/// Surface types for delay modeling
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SurfaceType {
    /// FDA drug approval
    FDAApproval,
    /// Clinical trial results
    ClinicalTrial,
    /// Earnings announcement
    Earnings,
    /// Economic data release
    EconomicData,
    /// Regulatory decision
    Regulatory,
    /// Generic event
    Generic,
}

impl Default for SurfaceType {
    fn default() -> Self {
        Self::Generic
    }
}

/// Heatmap visualization helpers
impl DeltaHeatmap {
    /// Get cells sorted by absolute delta magnitude
    pub fn cells_by_impact(&self) -> Vec<&HeatmapCell> {
        let mut cells: Vec<_> = self.cells.iter().collect();
        cells.sort_by(|a, b| b.delta.abs().partial_cmp(&a.delta.abs()).unwrap());
        cells
    }

    /// Get the delay with maximum negative impact
    pub fn worst_case_delay(&self) -> Option<&HeatmapCell> {
        self.cells
            .iter()
            .min_by(|a, b| a.delta.partial_cmp(&b.delta).unwrap())
    }

    /// Get the delay with best impact (least negative or most positive)
    pub fn best_case_delay(&self) -> Option<&HeatmapCell> {
        self.cells
            .iter()
            .max_by(|a, b| a.delta.partial_cmp(&b.delta).unwrap())
    }

    /// Calculate total expected impact weighted by some delay probability distribution
    pub fn expected_impact(&self, delay_probabilities: &[f64]) -> f64 {
        self.cells
            .iter()
            .zip(delay_probabilities.iter())
            .map(|(cell, &prob)| cell.dollar_impact * prob)
            .sum()
    }

    /// Get cells for a specific delay range
    pub fn cells_in_range(&self, min_delay: i32, max_delay: i32) -> Vec<&HeatmapCell> {
        self.cells
            .iter()
            .filter(|c| c.delay_days >= min_delay && c.delay_days <= max_delay)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_heatmap_generation() {
        let generator = HeatmapGenerator::default();
        let resolution = Utc::now() + Duration::days(60);

        let heatmap =
            generator.generate("FDA-DRUG-001", 0.65, resolution, SurfaceType::FDAApproval);

        assert_eq!(heatmap.surface_id, "FDA-DRUG-001");
        assert!(!heatmap.cells.is_empty());

        // First cell should be zero delay (no change)
        assert_eq!(heatmap.cells[0].delay_days, 0);
        assert_eq!(heatmap.cells[0].delta, 0.0);

        // Subsequent cells should show negative delta for FDA
        let cell_week1 = heatmap.cells.iter().find(|c| c.delay_days == 7);
        assert!(cell_week1.is_some());
        assert!(cell_week1.unwrap().delta < 0.0);
    }

    #[test]
    fn test_surface_type_impacts() {
        let generator = HeatmapGenerator::default();
        let resolution = Utc::now() + Duration::days(60);

        let fda_heatmap = generator.generate("FDA", 0.65, resolution, SurfaceType::FDAApproval);
        let earnings_heatmap = generator.generate("ERN", 0.65, resolution, SurfaceType::Earnings);

        // FDA should have larger negative impact than earnings
        let fda_30day = fda_heatmap.cells.iter().find(|c| c.delay_days == 28);
        let ern_30day = earnings_heatmap.cells.iter().find(|c| c.delay_days == 28);

        assert!(fda_30day.unwrap().delta < ern_30day.unwrap().delta);
    }

    #[test]
    fn test_high_probability_impact() {
        let generator = HeatmapGenerator::default();
        let resolution = Utc::now() + Duration::days(60);

        let high_prob = generator.generate("TEST", 0.85, resolution, SurfaceType::Generic);
        let low_prob = generator.generate("TEST", 0.25, resolution, SurfaceType::Generic);

        // High probability events should be more affected by delays
        let high_30day = high_prob.cells.iter().find(|c| c.delay_days == 28).unwrap();
        let low_30day = low_prob.cells.iter().find(|c| c.delay_days == 28).unwrap();

        assert!(high_30day.delta.abs() > low_30day.delta.abs());
    }

    #[test]
    fn test_confidence_decay() {
        let generator = HeatmapGenerator::default();
        let resolution = Utc::now() + Duration::days(60);

        let heatmap = generator.generate("TEST", 0.65, resolution, SurfaceType::FDAApproval);

        // Confidence should decrease with longer delays
        let conf_0 = heatmap
            .cells
            .iter()
            .find(|c| c.delay_days == 0)
            .unwrap()
            .confidence;
        let conf_30 = heatmap
            .cells
            .iter()
            .find(|c| c.delay_days == 28)
            .unwrap()
            .confidence;
        let conf_60 = heatmap
            .cells
            .iter()
            .find(|c| c.delay_days == 56)
            .unwrap()
            .confidence;

        assert!(conf_0 >= conf_30);
        assert!(conf_30 >= conf_60);
    }

    #[test]
    fn test_worst_best_case() {
        let generator = HeatmapGenerator::default();
        let resolution = Utc::now() + Duration::days(60);

        let heatmap = generator.generate("TEST", 0.65, resolution, SurfaceType::FDAApproval);

        let worst = heatmap.worst_case_delay().unwrap();
        let best = heatmap.best_case_delay().unwrap();

        assert!(worst.delta <= best.delta);
        // For FDA, worst case should be longest delay
        assert!(worst.delay_days > best.delay_days);
    }

    #[test]
    fn test_cells_in_range() {
        let generator = HeatmapGenerator::default();
        let resolution = Utc::now() + Duration::days(60);

        let heatmap = generator.generate("TEST", 0.65, resolution, SurfaceType::Generic);

        let short_term = heatmap.cells_in_range(0, 14);
        assert!(!short_term.is_empty());
        assert!(short_term.iter().all(|c| c.delay_days <= 14));
    }

    #[test]
    fn test_comparative_generation() {
        let generator = HeatmapGenerator::default();
        let resolution = Utc::now() + Duration::days(60);

        let surfaces = vec![
            (
                "FDA-001".to_string(),
                0.65,
                resolution,
                SurfaceType::FDAApproval,
            ),
            (
                "FDA-002".to_string(),
                0.45,
                resolution,
                SurfaceType::FDAApproval,
            ),
        ];

        let heatmaps = generator.generate_comparative(&surfaces);

        assert_eq!(heatmaps.len(), 2);
        assert_eq!(heatmaps[0].surface_id, "FDA-001");
        assert_eq!(heatmaps[1].surface_id, "FDA-002");
    }
}
