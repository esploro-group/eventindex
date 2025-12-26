//! Analytics Data Types
//!
//! Core data structures for analytics storage and computation.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

/// A single price observation from the market
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriceObservation {
    /// Unique observation ID
    pub id: Uuid,
    /// Surface identifier
    pub surface_id: String,
    /// Timestamp of observation
    pub timestamp: DateTime<Utc>,
    /// Bid price
    pub bid: Option<f64>,
    /// Ask price
    pub ask: Option<f64>,
    /// Mid price
    pub mid: f64,
    /// Trade price (if from a trade)
    pub trade_price: Option<f64>,
    /// Volume at this observation
    pub volume: Option<u64>,
    /// Source venue
    pub source: String,
}

impl PriceObservation {
    /// Create a new observation with mid price
    pub fn new(surface_id: &str, mid: f64, source: &str) -> Self {
        Self {
            id: Uuid::new_v4(),
            surface_id: surface_id.to_string(),
            timestamp: Utc::now(),
            bid: None,
            ask: None,
            mid,
            trade_price: None,
            volume: None,
            source: source.to_string(),
        }
    }

    /// Create from bid/ask spread
    pub fn from_spread(surface_id: &str, bid: f64, ask: f64, source: &str) -> Self {
        Self {
            id: Uuid::new_v4(),
            surface_id: surface_id.to_string(),
            timestamp: Utc::now(),
            bid: Some(bid),
            ask: Some(ask),
            mid: (bid + ask) / 2.0,
            trade_price: None,
            volume: None,
            source: source.to_string(),
        }
    }

    /// Create from a trade
    pub fn from_trade(surface_id: &str, price: f64, volume: u64, source: &str) -> Self {
        Self {
            id: Uuid::new_v4(),
            surface_id: surface_id.to_string(),
            timestamp: Utc::now(),
            bid: None,
            ask: None,
            mid: price,
            trade_price: Some(price),
            volume: Some(volume),
            source: source.to_string(),
        }
    }

    /// Get the spread if bid/ask available
    pub fn spread(&self) -> Option<f64> {
        match (self.bid, self.ask) {
            (Some(b), Some(a)) => Some(a - b),
            _ => None,
        }
    }
}

/// Implied probability curve for an event surface
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbabilityCurve {
    /// Curve ID
    pub id: Uuid,
    /// Surface identifier
    pub surface_id: String,
    /// Timestamp of calculation
    pub timestamp: DateTime<Utc>,
    /// Event resolution date
    pub resolution_date: DateTime<Utc>,
    /// Days until resolution
    pub days_to_resolution: i32,
    /// Current implied probability (0.0 - 1.0)
    pub implied_probability: f64,
    /// Probability curve points (days from now -> probability)
    pub curve_points: Vec<CurvePoint>,
    /// 95% confidence interval lower bound
    pub confidence_lower: f64,
    /// 95% confidence interval upper bound
    pub confidence_upper: f64,
    /// Calculation method used
    pub method: ProbabilityMethod,
}

/// A single point on the probability curve
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurvePoint {
    /// Days from calculation timestamp
    pub days_offset: i32,
    /// Target date
    pub date: DateTime<Utc>,
    /// Probability at this point
    pub probability: f64,
    /// Standard error
    pub std_error: f64,
}

/// Method used for probability calculation
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProbabilityMethod {
    /// Simple market price (price = probability)
    MarketPrice,
    /// VWAP-adjusted
    VWAPAdjusted,
    /// Model-based (Bayesian)
    Bayesian,
    /// Ensemble of methods
    Ensemble,
}

/// Delta-of-delay heatmap for visualizing time sensitivity
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeltaHeatmap {
    /// Heatmap ID
    pub id: Uuid,
    /// Surface identifier
    pub surface_id: String,
    /// Timestamp of calculation
    pub timestamp: DateTime<Utc>,
    /// Resolution date
    pub resolution_date: DateTime<Utc>,
    /// Heatmap cells (delay days -> probability delta)
    pub cells: Vec<HeatmapCell>,
    /// Maximum positive delta observed
    pub max_delta: f64,
    /// Minimum (most negative) delta observed
    pub min_delta: f64,
    /// Weighted average delta
    pub avg_delta: f64,
}

/// A single cell in the delta heatmap
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeatmapCell {
    /// Delay in days from original resolution
    pub delay_days: i32,
    /// Probability delta (positive = increased probability)
    pub delta: f64,
    /// Dollar impact per contract
    pub dollar_impact: f64,
    /// Confidence in this estimate
    pub confidence: f64,
}

/// OHLCV bar for charting
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OHLCVBar {
    /// Bar start timestamp
    pub timestamp: DateTime<Utc>,
    /// Opening price
    pub open: f64,
    /// High price
    pub high: f64,
    /// Low price
    pub low: f64,
    /// Closing price
    pub close: f64,
    /// Volume
    pub volume: u64,
    /// Number of trades
    pub trade_count: u64,
}

impl OHLCVBar {
    /// Calculate the bar's range
    pub fn range(&self) -> f64 {
        self.high - self.low
    }

    /// Calculate typical price (HLC average)
    pub fn typical_price(&self) -> f64 {
        (self.high + self.low + self.close) / 3.0
    }

    /// Check if the bar is bullish (close > open)
    pub fn is_bullish(&self) -> bool {
        self.close > self.open
    }
}

/// Volume profile (volume by price level)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VolumeProfile {
    /// Surface identifier
    pub surface_id: String,
    /// Start of analysis period
    pub from: DateTime<Utc>,
    /// End of analysis period
    pub to: DateTime<Utc>,
    /// Volume buckets
    pub buckets: Vec<VolumeBucket>,
    /// Point of control (price with highest volume)
    pub poc: f64,
    /// Value area high (70% of volume above this)
    pub value_area_high: f64,
    /// Value area low (70% of volume below this)
    pub value_area_low: f64,
}

/// A single bucket in the volume profile
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VolumeBucket {
    /// Price level (bucket center)
    pub price: f64,
    /// Total volume at this level
    pub volume: u64,
    /// Buy volume
    pub buy_volume: u64,
    /// Sell volume
    pub sell_volume: u64,
}

/// Correlation matrix between surfaces
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorrelationMatrix {
    /// Surface IDs in order
    pub surface_ids: Vec<String>,
    /// Correlation values (row-major order)
    /// Access: correlations[i * n + j] = correlation between surface_ids[i] and surface_ids[j]
    pub correlations: Vec<f64>,
    /// Analysis period start
    pub from: DateTime<Utc>,
    /// Analysis period end
    pub to: DateTime<Utc>,
    /// Number of data points used
    pub data_points: u64,
}

impl CorrelationMatrix {
    /// Get correlation between two surfaces
    pub fn get(&self, surface_a: &str, surface_b: &str) -> Option<f64> {
        let idx_a = self.surface_ids.iter().position(|s| s == surface_a)?;
        let idx_b = self.surface_ids.iter().position(|s| s == surface_b)?;
        let n = self.surface_ids.len();
        Some(self.correlations[idx_a * n + idx_b])
    }

    /// Get the most correlated surface to a given surface
    pub fn most_correlated(&self, surface_id: &str) -> Option<(String, f64)> {
        let idx = self.surface_ids.iter().position(|s| s == surface_id)?;
        let n = self.surface_ids.len();

        let mut max_corr = f64::NEG_INFINITY;
        let mut max_idx = 0;

        for j in 0..n {
            if j != idx {
                let corr = self.correlations[idx * n + j];
                if corr > max_corr {
                    max_corr = corr;
                    max_idx = j;
                }
            }
        }

        Some((self.surface_ids[max_idx].clone(), max_corr))
    }
}

/// Category-level statistics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryStats {
    /// Category name
    pub category: String,
    /// Number of surfaces in category
    pub surface_count: u64,
    /// Total volume across category
    pub total_volume: u64,
    /// Average probability across surfaces
    pub avg_probability: f64,
    /// Average spread
    pub avg_spread: f64,
    /// Category-wide volatility
    pub volatility: f64,
    /// Most active surface
    pub most_active_surface: Option<String>,
    /// Analysis period
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
}

/// Real-time analytics event for streaming
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AnalyticsEvent {
    /// Price update
    Price(PriceObservation),
    /// Probability curve update
    ProbabilityCurve(ProbabilityCurve),
    /// Heatmap update
    Heatmap(DeltaHeatmap),
    /// OHLCV bar closed
    BarClosed {
        surface_id: String,
        bar: OHLCVBar,
    },
    /// Correlation alert
    CorrelationAlert {
        surface_a: String,
        surface_b: String,
        correlation: f64,
        threshold: f64,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_price_observation_creation() {
        let obs = PriceObservation::new("FDA-DRUG-001", 0.65, "kalshi");
        assert_eq!(obs.surface_id, "FDA-DRUG-001");
        assert_eq!(obs.mid, 0.65);
        assert!(obs.bid.is_none());
    }

    #[test]
    fn test_price_from_spread() {
        let obs = PriceObservation::from_spread("FDA-DRUG-001", 0.63, 0.67, "kalshi");
        assert_eq!(obs.mid, 0.65);
        let spread = obs.spread().unwrap();
        assert!((spread - 0.04).abs() < 0.0001);
    }

    #[test]
    fn test_ohlcv_calculations() {
        let bar = OHLCVBar {
            timestamp: Utc::now(),
            open: 0.50,
            high: 0.55,
            low: 0.48,
            close: 0.52,
            volume: 1000,
            trade_count: 50,
        };

        assert!((bar.range() - 0.07).abs() < 0.0001);
        assert!(bar.is_bullish());
        assert!((bar.typical_price() - 0.5166).abs() < 0.001);
    }

    #[test]
    fn test_correlation_matrix_access() {
        let matrix = CorrelationMatrix {
            surface_ids: vec!["A".to_string(), "B".to_string(), "C".to_string()],
            correlations: vec![
                1.0, 0.5, 0.3, // A with A, B, C
                0.5, 1.0, 0.7, // B with A, B, C
                0.3, 0.7, 1.0, // C with A, B, C
            ],
            from: Utc::now(),
            to: Utc::now(),
            data_points: 100,
        };

        assert_eq!(matrix.get("A", "B"), Some(0.5));
        assert_eq!(matrix.get("B", "C"), Some(0.7));
        assert_eq!(matrix.get("A", "A"), Some(1.0));

        let (most_corr, corr) = matrix.most_correlated("A").unwrap();
        assert_eq!(most_corr, "B");
        assert_eq!(corr, 0.5);
    }
}
