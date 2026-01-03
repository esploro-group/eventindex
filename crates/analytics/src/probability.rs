//! Implied Probability Curve Calculations
//!
//! Computes probability curves from market prices for event surfaces.
//! Supports multiple calculation methods:
//! - Market price (simple: price = probability)
//! - VWAP-adjusted (volume-weighted)
//! - Bayesian (prior + likelihood)
//! - Ensemble (weighted combination)

use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use crate::store::{AnalyticsResult, AnalyticsStore, TimeResolution};
use crate::types::*;

/// Probability curve calculator
pub struct ProbabilityCalculator {
    /// Confidence level for interval calculation (default 0.95)
    confidence_level: f64,
    /// Number of curve points to generate
    curve_points: usize,
    /// Prior probability for Bayesian method
    bayesian_prior: f64,
}

impl Default for ProbabilityCalculator {
    fn default() -> Self {
        Self {
            confidence_level: 0.95,
            curve_points: 30,
            bayesian_prior: 0.5,
        }
    }
}

impl ProbabilityCalculator {
    /// Create a new calculator with custom settings
    pub fn new(confidence_level: f64, curve_points: usize) -> Self {
        Self {
            confidence_level,
            curve_points,
            bayesian_prior: 0.5,
        }
    }

    /// Set the Bayesian prior probability
    pub fn with_prior(mut self, prior: f64) -> Self {
        self.bayesian_prior = prior.clamp(0.0, 1.0);
        self
    }

    /// Calculate probability curve using market price method
    pub fn calculate_from_price(
        &self,
        surface_id: &str,
        current_price: f64,
        resolution_date: DateTime<Utc>,
        historical_volatility: Option<f64>,
    ) -> ProbabilityCurve {
        let now = Utc::now();
        let days_to_resolution = (resolution_date - now).num_days() as i32;
        let volatility = historical_volatility.unwrap_or(0.15); // Default volatility

        // Generate curve points
        let curve_points = self.generate_curve_points(
            current_price,
            days_to_resolution,
            volatility,
            resolution_date,
        );

        // Calculate confidence interval
        let std_error = volatility / (days_to_resolution.max(1) as f64).sqrt();
        let z_score = self.z_score_for_confidence();
        let confidence_lower = (current_price - z_score * std_error).clamp(0.0, 1.0);
        let confidence_upper = (current_price + z_score * std_error).clamp(0.0, 1.0);

        ProbabilityCurve {
            id: Uuid::new_v4(),
            surface_id: surface_id.to_string(),
            timestamp: now,
            resolution_date,
            days_to_resolution,
            implied_probability: current_price.clamp(0.0, 1.0),
            curve_points,
            confidence_lower,
            confidence_upper,
            method: ProbabilityMethod::MarketPrice,
        }
    }

    /// Calculate probability curve using VWAP-adjusted method
    pub fn calculate_from_vwap(
        &self,
        surface_id: &str,
        vwap: f64,
        twap: f64,
        resolution_date: DateTime<Utc>,
        total_volume: u64,
    ) -> ProbabilityCurve {
        let now = Utc::now();
        let days_to_resolution = (resolution_date - now).num_days() as i32;

        // VWAP-adjusted probability accounts for volume concentration
        // If VWAP > TWAP, buyers were more aggressive (higher conviction)
        let volume_adjustment = if total_volume > 0 {
            let vwap_twap_ratio = vwap / twap.max(0.001);
            (vwap_twap_ratio - 1.0) * 0.1 // Small adjustment factor
        } else {
            0.0
        };

        let adjusted_probability = (vwap + volume_adjustment).clamp(0.0, 1.0);

        // Volume-based confidence (more volume = higher confidence)
        let volume_factor = (total_volume as f64 / 10000.0).min(1.0);
        let base_uncertainty = 0.15 * (1.0 - volume_factor * 0.5);
        let std_error = base_uncertainty / (days_to_resolution.max(1) as f64).sqrt();

        let z_score = self.z_score_for_confidence();
        let confidence_lower = (adjusted_probability - z_score * std_error).clamp(0.0, 1.0);
        let confidence_upper = (adjusted_probability + z_score * std_error).clamp(0.0, 1.0);

        let curve_points = self.generate_curve_points(
            adjusted_probability,
            days_to_resolution,
            base_uncertainty,
            resolution_date,
        );

        ProbabilityCurve {
            id: Uuid::new_v4(),
            surface_id: surface_id.to_string(),
            timestamp: now,
            resolution_date,
            days_to_resolution,
            implied_probability: adjusted_probability,
            curve_points,
            confidence_lower,
            confidence_upper,
            method: ProbabilityMethod::VWAPAdjusted,
        }
    }

    /// Calculate probability curve using Bayesian method
    pub fn calculate_bayesian(
        &self,
        surface_id: &str,
        observations: &[f64],
        resolution_date: DateTime<Utc>,
    ) -> ProbabilityCurve {
        let now = Utc::now();
        let days_to_resolution = (resolution_date - now).num_days() as i32;

        // Bayesian update: posterior = (prior * likelihood) / evidence
        // Using conjugate beta prior for probability
        let (alpha, beta) = self.compute_beta_posterior(observations);

        // Posterior mean
        let posterior_mean = alpha / (alpha + beta);

        // Posterior variance
        let posterior_var = (alpha * beta) / ((alpha + beta).powi(2) * (alpha + beta + 1.0));
        let std_error = posterior_var.sqrt();

        // Credible interval
        let z_score = self.z_score_for_confidence();
        let confidence_lower = (posterior_mean - z_score * std_error).clamp(0.0, 1.0);
        let confidence_upper = (posterior_mean + z_score * std_error).clamp(0.0, 1.0);

        let curve_points = self.generate_curve_points(
            posterior_mean,
            days_to_resolution,
            std_error,
            resolution_date,
        );

        ProbabilityCurve {
            id: Uuid::new_v4(),
            surface_id: surface_id.to_string(),
            timestamp: now,
            resolution_date,
            days_to_resolution,
            implied_probability: posterior_mean,
            curve_points,
            confidence_lower,
            confidence_upper,
            method: ProbabilityMethod::Bayesian,
        }
    }

    /// Calculate ensemble probability (weighted combination of methods)
    pub fn calculate_ensemble(
        &self,
        surface_id: &str,
        market_price: f64,
        vwap: Option<f64>,
        historical_prices: &[f64],
        resolution_date: DateTime<Utc>,
    ) -> ProbabilityCurve {
        let now = Utc::now();
        let days_to_resolution = (resolution_date - now).num_days() as i32;

        // Weight factors (can be tuned)
        let market_weight = 0.4;
        let vwap_weight = if vwap.is_some() { 0.3 } else { 0.0 };
        let bayesian_weight = if historical_prices.len() >= 5 {
            0.3
        } else {
            0.0
        };

        // Normalize weights
        let total_weight = market_weight + vwap_weight + bayesian_weight;

        // Calculate component probabilities
        let market_prob = market_price.clamp(0.0, 1.0);
        let vwap_prob = vwap.unwrap_or(market_prob).clamp(0.0, 1.0);

        let bayesian_prob = if !historical_prices.is_empty() {
            let (alpha, beta) = self.compute_beta_posterior(historical_prices);
            alpha / (alpha + beta)
        } else {
            market_prob
        };

        // Weighted average
        let ensemble_prob = (market_weight * market_prob
            + vwap_weight * vwap_prob
            + bayesian_weight * bayesian_prob)
            / total_weight;

        // Ensemble uncertainty (lower when methods agree)
        let method_variance = if vwap.is_some() && !historical_prices.is_empty() {
            let probs = [market_prob, vwap_prob, bayesian_prob];
            let mean = probs.iter().sum::<f64>() / 3.0;
            probs.iter().map(|p| (p - mean).powi(2)).sum::<f64>() / 3.0
        } else {
            0.02 // Default variance
        };

        let std_error = method_variance.sqrt() + 0.05 / (days_to_resolution.max(1) as f64).sqrt();

        let z_score = self.z_score_for_confidence();
        let confidence_lower = (ensemble_prob - z_score * std_error).clamp(0.0, 1.0);
        let confidence_upper = (ensemble_prob + z_score * std_error).clamp(0.0, 1.0);

        let curve_points =
            self.generate_curve_points(ensemble_prob, days_to_resolution, std_error, resolution_date);

        ProbabilityCurve {
            id: Uuid::new_v4(),
            surface_id: surface_id.to_string(),
            timestamp: now,
            resolution_date,
            days_to_resolution,
            implied_probability: ensemble_prob,
            curve_points,
            confidence_lower,
            confidence_upper,
            method: ProbabilityMethod::Ensemble,
        }
    }

    /// Calculate probability curve from store data
    pub async fn calculate_from_store<S: AnalyticsStore>(
        &self,
        store: &S,
        surface_id: &str,
        resolution_date: DateTime<Utc>,
        lookback_days: i64,
    ) -> AnalyticsResult<ProbabilityCurve> {
        let now = Utc::now();
        let from = now - Duration::days(lookback_days);

        // Get latest price
        let latest = store.get_latest_price(surface_id).await?;
        let current_price = latest.map(|p| p.mid).unwrap_or(0.5);

        // Get VWAP and TWAP
        let vwap = store.get_vwap(surface_id, from, now).await.ok();
        let twap = store.get_twap(surface_id, from, now).await.ok();

        // Get historical prices
        let prices = store
            .query_prices(surface_id, from, now, TimeResolution::Hour)
            .await?;
        let historical: Vec<f64> = prices.iter().map(|p| p.mid).collect();

        // Use ensemble if we have enough data
        if historical.len() >= 10 && vwap.is_some() {
            Ok(self.calculate_ensemble(
                surface_id,
                current_price,
                vwap,
                &historical,
                resolution_date,
            ))
        } else if vwap.is_some() && twap.is_some() {
            // Get total volume for VWAP calculation
            let total_volume: u64 = prices.iter().filter_map(|p| p.volume).sum();
            Ok(self.calculate_from_vwap(
                surface_id,
                vwap.unwrap(),
                twap.unwrap(),
                resolution_date,
                total_volume,
            ))
        } else {
            // Fall back to simple market price
            let volatility = self.calculate_volatility(&historical);
            Ok(self.calculate_from_price(
                surface_id,
                current_price,
                resolution_date,
                volatility,
            ))
        }
    }

    // ============ Helper Methods ============

    /// Generate curve points showing probability evolution
    fn generate_curve_points(
        &self,
        current_prob: f64,
        days_to_resolution: i32,
        volatility: f64,
        _resolution_date: DateTime<Utc>,
    ) -> Vec<CurvePoint> {
        let now = Utc::now();
        let points_count = self.curve_points.min(days_to_resolution.max(1) as usize);

        (0..=points_count)
            .map(|i| {
                let days_offset = (i as f64 / points_count as f64
                    * days_to_resolution.max(1) as f64) as i32;
                let remaining_days = days_to_resolution - days_offset;

                // Probability tends toward 0 or 1 as resolution approaches
                // Using a simple mean-reversion model toward current expectation
                let time_decay = if remaining_days > 0 {
                    (remaining_days as f64 / days_to_resolution.max(1) as f64).sqrt()
                } else {
                    0.0
                };

                let prob = if current_prob > 0.5 {
                    current_prob + (1.0 - current_prob) * (1.0 - time_decay)
                } else {
                    current_prob * time_decay
                };

                let std_error = volatility * time_decay;

                CurvePoint {
                    days_offset,
                    date: now + Duration::days(days_offset as i64),
                    probability: prob.clamp(0.0, 1.0),
                    std_error,
                }
            })
            .collect()
    }

    /// Compute beta distribution parameters from observations
    fn compute_beta_posterior(&self, observations: &[f64]) -> (f64, f64) {
        if observations.is_empty() {
            // Return prior parameters
            let alpha_prior = self.bayesian_prior * 10.0;
            let beta_prior = (1.0 - self.bayesian_prior) * 10.0;
            return (alpha_prior, beta_prior);
        }

        // Prior parameters (beta distribution)
        let alpha_prior = self.bayesian_prior * 2.0;
        let beta_prior = (1.0 - self.bayesian_prior) * 2.0;

        // Count observations as "successes" (prices > 0.5 suggest Yes)
        // This is a simplified interpretation
        let successes = observations.iter().filter(|&&p| p > 0.5).count() as f64;
        let failures = observations.len() as f64 - successes;

        // Posterior parameters
        let alpha_post = alpha_prior + successes;
        let beta_post = beta_prior + failures;

        (alpha_post, beta_post)
    }

    /// Calculate historical volatility
    fn calculate_volatility(&self, prices: &[f64]) -> Option<f64> {
        if prices.len() < 2 {
            return None;
        }

        // Calculate returns
        let returns: Vec<f64> = prices
            .windows(2)
            .map(|w| (w[1] - w[0]) / w[0].max(0.001))
            .collect();

        if returns.is_empty() {
            return None;
        }

        // Calculate standard deviation of returns
        let mean: f64 = returns.iter().sum::<f64>() / returns.len() as f64;
        let variance: f64 = returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>()
            / (returns.len() - 1) as f64;

        Some(variance.sqrt())
    }

    /// Get z-score for confidence level
    fn z_score_for_confidence(&self) -> f64 {
        // Approximation for common confidence levels
        match (self.confidence_level * 100.0) as i32 {
            90 => 1.645,
            95 => 1.96,
            99 => 2.576,
            _ => 1.96, // Default to 95%
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_market_price_calculation() {
        let calc = ProbabilityCalculator::default();
        let resolution = Utc::now() + Duration::days(30);

        let curve = calc.calculate_from_price("FDA-DRUG-001", 0.65, resolution, Some(0.15));

        assert_eq!(curve.surface_id, "FDA-DRUG-001");
        assert_eq!(curve.implied_probability, 0.65);
        // Allow for timing variance (29 or 30 days depending on when test runs)
        assert!(curve.days_to_resolution >= 29 && curve.days_to_resolution <= 30);
        assert!(curve.confidence_lower < curve.implied_probability);
        assert!(curve.confidence_upper > curve.implied_probability);
        assert_eq!(curve.method, ProbabilityMethod::MarketPrice);
    }

    #[test]
    fn test_vwap_calculation() {
        let calc = ProbabilityCalculator::default();
        let resolution = Utc::now() + Duration::days(30);

        let curve = calc.calculate_from_vwap("FDA-DRUG-001", 0.68, 0.65, resolution, 50000);

        assert_eq!(curve.method, ProbabilityMethod::VWAPAdjusted);
        // VWAP > TWAP should increase probability slightly
        assert!(curve.implied_probability > 0.65);
    }

    #[test]
    fn test_bayesian_calculation() {
        let calc = ProbabilityCalculator::default().with_prior(0.5);
        let resolution = Utc::now() + Duration::days(30);

        // Observations mostly above 0.5 should increase posterior
        let observations = vec![0.55, 0.58, 0.62, 0.60, 0.65, 0.63, 0.70, 0.68];
        let curve = calc.calculate_bayesian("FDA-DRUG-001", &observations, resolution);

        assert_eq!(curve.method, ProbabilityMethod::Bayesian);
        assert!(curve.implied_probability > 0.5);
    }

    #[test]
    fn test_ensemble_calculation() {
        let calc = ProbabilityCalculator::default();
        let resolution = Utc::now() + Duration::days(30);

        let historical = vec![0.60, 0.62, 0.58, 0.65, 0.63, 0.67, 0.64, 0.66, 0.68, 0.70];
        let curve = calc.calculate_ensemble("FDA-DRUG-001", 0.65, Some(0.67), &historical, resolution);

        assert_eq!(curve.method, ProbabilityMethod::Ensemble);
        // Should be weighted average of inputs
        assert!(curve.implied_probability > 0.60 && curve.implied_probability < 0.75);
    }

    #[test]
    fn test_curve_points_generation() {
        let calc = ProbabilityCalculator::new(0.95, 10);
        let resolution = Utc::now() + Duration::days(30);

        let curve = calc.calculate_from_price("FDA-DRUG-001", 0.65, resolution, Some(0.10));

        assert!(!curve.curve_points.is_empty());
        // First point should be close to current probability
        assert!((curve.curve_points[0].probability - 0.65).abs() < 0.1);

        // Probability should trend toward 0 or 1 over time
        let last_point = curve.curve_points.last().unwrap();
        assert!(
            last_point.probability > 0.65 || last_point.probability < 0.65,
            "Probability should change over time"
        );
    }

    #[test]
    fn test_probability_bounds() {
        let calc = ProbabilityCalculator::default();
        let resolution = Utc::now() + Duration::days(30);

        // Test extreme values stay bounded
        let curve_high = calc.calculate_from_price("TEST", 0.99, resolution, Some(0.50));
        assert!(curve_high.implied_probability <= 1.0);
        assert!(curve_high.confidence_upper <= 1.0);

        let curve_low = calc.calculate_from_price("TEST", 0.01, resolution, Some(0.50));
        assert!(curve_low.implied_probability >= 0.0);
        assert!(curve_low.confidence_lower >= 0.0);
    }

    #[test]
    fn test_volatility_calculation() {
        let calc = ProbabilityCalculator::default();

        // Stable prices = low volatility
        let stable_prices = vec![0.50, 0.51, 0.50, 0.51, 0.50];
        let stable_vol = calc.calculate_volatility(&stable_prices);
        assert!(stable_vol.is_some());
        assert!(stable_vol.unwrap() < 0.05);

        // Volatile prices = high volatility
        let volatile_prices = vec![0.40, 0.60, 0.35, 0.65, 0.30];
        let volatile_vol = calc.calculate_volatility(&volatile_prices);
        assert!(volatile_vol.is_some());
        assert!(volatile_vol.unwrap() > stable_vol.unwrap());
    }
}
