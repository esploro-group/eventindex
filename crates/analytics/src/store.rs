//! Abstract Analytics Storage Layer
//!
//! Provides a trait-based abstraction over analytics storage backends.
//! This allows the system to work with different storage engines
//! (DuckDB, PostgreSQL, in-memory) without coupling to implementation details.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::types::*;

/// Result type for analytics operations
pub type AnalyticsResult<T> = Result<T, AnalyticsError>;

/// Analytics storage errors
#[derive(Debug, thiserror::Error)]
pub enum AnalyticsError {
    #[error("Storage connection error: {0}")]
    Connection(String),

    #[error("Query execution error: {0}")]
    Query(String),

    #[error("Data not found: {0}")]
    NotFound(String),

    #[error("Serialization error: {0}")]
    Serialization(String),

    #[error("Invalid time range: {0}")]
    InvalidTimeRange(String),

    #[error("Storage full: {0}")]
    StorageFull(String),

    #[error("Backend not available: {0}")]
    BackendUnavailable(String),
}

/// Abstract trait for analytics storage backends
///
/// This trait defines the contract that all storage implementations must follow.
/// By coding to this interface, the system can swap backends without changing
/// business logic.
#[async_trait]
pub trait AnalyticsStore: Send + Sync {
    /// Get the backend name for identification
    fn backend_name(&self) -> &str;

    /// Check if the backend is healthy and connected
    async fn health_check(&self) -> AnalyticsResult<bool>;

    // ============ Price/Trade Data ============

    /// Store a price observation
    async fn store_price(&self, price: PriceObservation) -> AnalyticsResult<()>;

    /// Store multiple price observations in batch
    async fn store_prices_batch(&self, prices: Vec<PriceObservation>) -> AnalyticsResult<()>;

    /// Query price history for a surface
    async fn query_prices(
        &self,
        surface_id: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        resolution: TimeResolution,
    ) -> AnalyticsResult<Vec<PriceObservation>>;

    /// Get the latest price for a surface
    async fn get_latest_price(&self, surface_id: &str)
        -> AnalyticsResult<Option<PriceObservation>>;

    // ============ Probability Curves ============

    /// Store an implied probability curve snapshot
    async fn store_probability_curve(&self, curve: ProbabilityCurve) -> AnalyticsResult<()>;

    /// Query probability curves over time
    async fn query_probability_curves(
        &self,
        surface_id: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> AnalyticsResult<Vec<ProbabilityCurve>>;

    /// Get the latest probability curve for a surface
    async fn get_latest_probability_curve(
        &self,
        surface_id: &str,
    ) -> AnalyticsResult<Option<ProbabilityCurve>>;

    // ============ Heatmap Data ============

    /// Store a delta-of-delay heatmap snapshot
    async fn store_heatmap(&self, heatmap: DeltaHeatmap) -> AnalyticsResult<()>;

    /// Query heatmap history
    async fn query_heatmaps(
        &self,
        surface_id: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> AnalyticsResult<Vec<DeltaHeatmap>>;

    /// Get the latest heatmap for a surface
    async fn get_latest_heatmap(&self, surface_id: &str) -> AnalyticsResult<Option<DeltaHeatmap>>;

    // ============ Aggregations ============

    /// Get OHLCV aggregation for a surface
    async fn get_ohlcv(
        &self,
        surface_id: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        resolution: TimeResolution,
    ) -> AnalyticsResult<Vec<OHLCVBar>>;

    /// Get volume profile (volume by price level)
    async fn get_volume_profile(
        &self,
        surface_id: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        bucket_count: usize,
    ) -> AnalyticsResult<VolumeProfile>;

    /// Weight each mid in the inclusive window by time until the next observation,
    /// holding the last mid until `to`. The average starts at the first observation.
    /// Return the last mid for zero elapsed time and `AnalyticsError::NotFound`
    /// when the range contains no observations.
    async fn get_twap(
        &self,
        surface_id: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> AnalyticsResult<f64>;

    /// Get volume-weighted average price
    async fn get_vwap(
        &self,
        surface_id: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> AnalyticsResult<f64>;

    // ============ Cross-Surface Analytics ============

    /// Get correlation matrix between surfaces
    async fn get_correlation_matrix(
        &self,
        surface_ids: &[String],
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> AnalyticsResult<CorrelationMatrix>;

    /// Get surfaces by category with aggregated stats
    async fn get_category_stats(
        &self,
        category: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> AnalyticsResult<CategoryStats>;

    // ============ Maintenance ============

    /// Compact/optimize storage (implementation-specific)
    async fn compact(&self) -> AnalyticsResult<()>;

    /// Get storage statistics
    async fn get_storage_stats(&self) -> AnalyticsResult<StorageStats>;
}

/// Time resolution for aggregations
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeResolution {
    /// 1-second bars
    Second,
    /// 1-minute bars
    Minute,
    /// 5-minute bars
    FiveMinutes,
    /// 15-minute bars
    FifteenMinutes,
    /// 1-hour bars
    Hour,
    /// 4-hour bars
    FourHours,
    /// Daily bars
    Day,
    /// Weekly bars
    Week,
}

impl TimeResolution {
    /// Get the duration in seconds
    pub fn as_seconds(&self) -> i64 {
        match self {
            TimeResolution::Second => 1,
            TimeResolution::Minute => 60,
            TimeResolution::FiveMinutes => 300,
            TimeResolution::FifteenMinutes => 900,
            TimeResolution::Hour => 3600,
            TimeResolution::FourHours => 14400,
            TimeResolution::Day => 86400,
            TimeResolution::Week => 604800,
        }
    }

    /// Get SQL interval string (for backends that support it)
    pub fn as_sql_interval(&self) -> &'static str {
        match self {
            TimeResolution::Second => "1 second",
            TimeResolution::Minute => "1 minute",
            TimeResolution::FiveMinutes => "5 minutes",
            TimeResolution::FifteenMinutes => "15 minutes",
            TimeResolution::Hour => "1 hour",
            TimeResolution::FourHours => "4 hours",
            TimeResolution::Day => "1 day",
            TimeResolution::Week => "1 week",
        }
    }
}

/// Storage statistics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageStats {
    /// Backend name
    pub backend: String,
    /// Total records stored
    pub total_records: u64,
    /// Disk usage in bytes (if applicable)
    pub disk_usage_bytes: Option<u64>,
    /// Memory usage in bytes (if applicable)
    pub memory_usage_bytes: Option<u64>,
    /// Oldest record timestamp
    pub oldest_record: Option<DateTime<Utc>>,
    /// Newest record timestamp
    pub newest_record: Option<DateTime<Utc>>,
    /// Number of distinct surfaces
    pub surface_count: u64,
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use chrono::Duration;

    pub(crate) async fn check_twap(store: &impl AnalyticsStore) {
        let from = "2025-01-01T10:00:00Z".parse::<DateTime<Utc>>().unwrap();
        let to = from + Duration::hours(1);
        // Insert the opening price out of order and include two outside the window.
        for minute in [-1, 50, 52, 54, 56, 58, 59, 0, 61] {
            let mid = if minute == 0 { 0.50 } else { 0.60 };
            let mut price = PriceObservation::new("A", mid, "test");
            price.timestamp = from + Duration::minutes(minute);
            store.store_price(price).await.unwrap();
        }

        let twap = store.get_twap("A", from, to).await.unwrap();
        assert!((twap - 0.516667).abs() < 1e-6, "got {twap}");
        let late = store
            .get_twap("A", from + Duration::minutes(1), to)
            .await
            .unwrap();
        assert!((late - 0.60).abs() < 1e-12);
    }

    pub(crate) async fn check_twap_boundaries(store: &impl AnalyticsStore) {
        let from = "2025-01-01T10:00:00Z".parse::<DateTime<Utc>>().unwrap();
        let to = from + Duration::hours(1);
        let mut price = PriceObservation::new("A", 0.50, "test");
        price.timestamp = to;
        store.store_price(price).await.unwrap();

        assert_eq!(store.get_twap("A", from, to).await.unwrap(), 0.50);
        assert!(matches!(
            store.get_twap("A", from, to - Duration::seconds(1)).await,
            Err(AnalyticsError::NotFound(_))
        ));
    }

    #[test]
    fn test_time_resolution_seconds() {
        assert_eq!(TimeResolution::Second.as_seconds(), 1);
        assert_eq!(TimeResolution::Minute.as_seconds(), 60);
        assert_eq!(TimeResolution::Hour.as_seconds(), 3600);
        assert_eq!(TimeResolution::Day.as_seconds(), 86400);
    }

    #[test]
    fn test_time_resolution_sql() {
        assert_eq!(TimeResolution::Minute.as_sql_interval(), "1 minute");
        assert_eq!(TimeResolution::FiveMinutes.as_sql_interval(), "5 minutes");
    }
}
