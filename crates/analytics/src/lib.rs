//! EventIndex Analytics Engine
//!
//! High-performance analytics for event contract data.
//!
//! ## Features
//!
//! - **Abstracted Storage Layer**: Pluggable backends (DuckDB, in-memory)
//! - **Implied Probability Curves**: Multiple calculation methods
//! - **Delta-of-Delay Heatmaps**: Visualize delay impact
//! - **Real-Time Pipeline**: Streaming analytics computation
//!
//! ## Architecture
//!
//! The analytics crate is built around an abstracted storage layer that allows
//! swapping backends without changing business logic:
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────┐
//! │                    Analytics API                             │
//! │  (probability curves, heatmaps, aggregations)               │
//! └───────────────────────────┬─────────────────────────────────┘
//!                             │
//! ┌───────────────────────────▼─────────────────────────────────┐
//! │                  AnalyticsStore Trait                        │
//! │  (store_price, query_prices, get_ohlcv, get_correlation)    │
//! └───────────────────────────┬─────────────────────────────────┘
//!                             │
//!          ┌──────────────────┼──────────────────┐
//!          │                  │                  │
//! ┌────────▼────────┐ ┌───────▼───────┐ ┌───────▼───────┐
//! │  MemoryStore    │ │  DuckDBStore  │ │  Future:      │
//! │  (testing)      │ │  (production) │ │  PostgreSQL   │
//! └─────────────────┘ └───────────────┘ └───────────────┘
//! ```
//!
//! ## Usage
//!
//! ```rust,no_run
//! use analytics::{MemoryStore, AnalyticsStore, ProbabilityCalculator};
//! use chrono::{Duration, Utc};
//!
//! # async fn example() -> anyhow::Result<()> {
//! // Create store (abstracted - could be DuckDB in production)
//! let store = MemoryStore::new();
//!
//! // Store prices
//! let price = analytics::PriceObservation::new("FDA-DRUG-001", 0.65, "sim-venue");
//! store.store_price(price).await?;
//!
//! // Calculate probability curve
//! let calc = ProbabilityCalculator::default();
//! let resolution = Utc::now() + Duration::days(30);
//! let curve = calc.calculate_from_price("FDA-DRUG-001", 0.65, resolution, Some(0.15));
//!
//! println!("Implied probability: {:.2}%", curve.implied_probability * 100.0);
//! # Ok(())
//! # }
//! ```

use anyhow::Result;
use async_trait::async_trait;
use eventindex_shared::{HealthStatus, Module};
use std::sync::Arc;
use tracing::info;

// Core modules
pub mod heatmap;
pub mod memory;
pub mod pipeline;
pub mod probability;
pub mod store;
pub mod types;

// Optional DuckDB backend
#[cfg(feature = "duckdb-backend")]
pub mod duckdb_backend;

// Public exports
pub use heatmap::{HeatmapConfig, HeatmapGenerator, SurfaceType};
pub use memory::MemoryStore;
pub use pipeline::{
    AnalyticsPipeline, PipelineConfig, ProcessedMetrics, StreamProcessor, SurfaceMetadata,
};
pub use probability::ProbabilityCalculator;
pub use store::{AnalyticsError, AnalyticsResult, AnalyticsStore, StorageStats, TimeResolution};
pub use types::*;

#[cfg(feature = "duckdb-backend")]
pub use duckdb_backend::DuckDBStore;

/// Analytics engine configuration
#[derive(Debug, Clone)]
pub struct AnalyticsConfig {
    /// Storage backend type
    pub backend: StorageBackend,
    /// Database path (for file-backed stores)
    pub db_path: Option<String>,
    /// Pipeline configuration
    pub pipeline: PipelineConfig,
}

/// Available storage backends
#[derive(Debug, Clone)]
pub enum StorageBackend {
    /// In-memory storage (for testing)
    Memory,
    /// DuckDB embedded analytics
    #[cfg(feature = "duckdb-backend")]
    DuckDB,
}

impl Default for AnalyticsConfig {
    fn default() -> Self {
        Self {
            backend: StorageBackend::Memory,
            db_path: None,
            pipeline: PipelineConfig::default(),
        }
    }
}

/// Analytics engine module
pub struct Analytics {
    name: String,
    running: bool,
    config: AnalyticsConfig,
}

impl Analytics {
    /// Create a new analytics engine
    pub fn new() -> Self {
        Self {
            name: "analytics".to_string(),
            running: false,
            config: AnalyticsConfig::default(),
        }
    }

    /// Create with custom configuration
    pub fn with_config(config: AnalyticsConfig) -> Self {
        Self {
            name: "analytics".to_string(),
            running: false,
            config,
        }
    }

    /// Create an in-memory store
    pub fn create_memory_store(&self) -> MemoryStore {
        MemoryStore::new()
    }

    /// Create a DuckDB store (if feature enabled)
    #[cfg(feature = "duckdb-backend")]
    pub fn create_duckdb_store(&self) -> AnalyticsResult<DuckDBStore> {
        match &self.config.db_path {
            Some(path) => DuckDBStore::open(path),
            None => DuckDBStore::in_memory(),
        }
    }

    /// Create an analytics pipeline with memory store
    pub fn create_memory_pipeline(&self) -> AnalyticsPipeline<MemoryStore> {
        let store = Arc::new(self.create_memory_store());
        AnalyticsPipeline::new(store, self.config.pipeline.clone())
    }

    /// Create an analytics pipeline with DuckDB store
    #[cfg(feature = "duckdb-backend")]
    pub fn create_duckdb_pipeline(&self) -> AnalyticsResult<AnalyticsPipeline<DuckDBStore>> {
        let store = Arc::new(self.create_duckdb_store()?);
        Ok(AnalyticsPipeline::new(store, self.config.pipeline.clone()))
    }
}

impl Default for Analytics {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Module for Analytics {
    fn name(&self) -> &str {
        &self.name
    }

    async fn start(&mut self) -> Result<()> {
        info!("Starting Analytics engine");
        self.running = true;
        info!("Analytics engine started");
        Ok(())
    }

    async fn stop(&mut self) -> Result<()> {
        info!("Stopping Analytics engine");
        self.running = false;
        info!("Analytics engine stopped");
        Ok(())
    }

    async fn health_check(&self) -> Result<HealthStatus> {
        Ok(HealthStatus {
            is_healthy: self.running,
            message: if self.running {
                "Analytics engine running".to_string()
            } else {
                "Analytics engine stopped".to_string()
            },
        })
    }

    fn is_running(&self) -> bool {
        self.running
    }
}

/// Create a boxed store from configuration (for dynamic dispatch)
pub fn create_store(config: &AnalyticsConfig) -> Box<dyn AnalyticsStore> {
    match &config.backend {
        StorageBackend::Memory => Box::new(MemoryStore::new()),
        #[cfg(feature = "duckdb-backend")]
        StorageBackend::DuckDB => match &config.db_path {
            Some(path) => Box::new(DuckDBStore::open(path).expect("Failed to open DuckDB")),
            None => Box::new(DuckDBStore::in_memory().expect("Failed to create in-memory DuckDB")),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, Utc};

    #[tokio::test]
    async fn test_analytics_lifecycle() {
        let mut analytics = Analytics::new();

        assert_eq!(analytics.name(), "analytics");
        assert!(!analytics.is_running());

        analytics.start().await.unwrap();
        assert!(analytics.is_running());

        let health = analytics.health_check().await.unwrap();
        assert!(health.is_healthy);

        analytics.stop().await.unwrap();
        assert!(!analytics.is_running());
    }

    #[tokio::test]
    async fn test_memory_store_workflow() {
        let analytics = Analytics::new();
        let store = analytics.create_memory_store();

        // Give each mid exactly one minute of weight.
        let from = "2025-01-01T10:00:00Z"
            .parse::<chrono::DateTime<Utc>>()
            .unwrap();
        let to = from + Duration::minutes(10);
        for i in 0..10 {
            let mut price = PriceObservation::new("TEST-001", 0.50 + (i as f64 * 0.01), "test");
            price.timestamp = from + Duration::minutes(i);
            store.store_price(price).await.unwrap();
        }

        // Query
        let latest = store.get_latest_price("TEST-001").await.unwrap();
        assert!(latest.is_some());

        let twap = store.get_twap("TEST-001", from, to).await.unwrap();
        assert!((twap - 0.545).abs() < 1e-12);
    }

    #[tokio::test]
    async fn test_probability_workflow() {
        let calc = ProbabilityCalculator::default();
        let resolution = Utc::now() + Duration::days(30);

        // Market price method
        let curve = calc.calculate_from_price("FDA-001", 0.65, resolution, Some(0.15));
        assert_eq!(curve.implied_probability, 0.65);
        assert_eq!(curve.method, ProbabilityMethod::MarketPrice);

        // Bayesian method
        let observations = vec![0.60, 0.62, 0.65, 0.68, 0.70];
        let bayesian = calc.calculate_bayesian("FDA-001", &observations, resolution);
        assert_eq!(bayesian.method, ProbabilityMethod::Bayesian);
        assert!(bayesian.implied_probability > 0.5);
    }

    #[tokio::test]
    async fn test_heatmap_workflow() {
        let gen = HeatmapGenerator::default();
        let resolution = Utc::now() + Duration::days(60);

        let heatmap = gen.generate("FDA-001", 0.65, resolution, SurfaceType::FDAApproval);

        assert!(!heatmap.cells.is_empty());
        assert!(heatmap.min_delta <= 0.0); // FDA delays are negative

        let worst = heatmap.worst_case_delay().unwrap();
        assert!(worst.delta < 0.0);
    }

    #[tokio::test]
    async fn test_pipeline_workflow() {
        let analytics = Analytics::new();
        let pipeline = analytics.create_memory_pipeline();

        // Register surface
        let metadata = SurfaceMetadata {
            surface_id: "FDA-001".to_string(),
            surface_type: SurfaceType::FDAApproval,
            resolution_date: Utc::now() + Duration::days(30),
            category: "pharma".to_string(),
        };
        pipeline.register_surface(metadata).await;

        // Process prices
        for i in 0..5 {
            let price = PriceObservation::new("FDA-001", 0.60 + (i as f64 * 0.02), "test");
            pipeline.process_price(price).await.unwrap();
        }
    }

    #[test]
    fn test_stream_processor() {
        let mut processor = StreamProcessor::default();

        // Process 25 prices
        for i in 0..25 {
            let price = PriceObservation::new("TEST", 0.50 + (i as f64 * 0.01), "test");
            let metrics = processor.process(&price);

            // After 20 prices, momentum should be available
            if i >= 19 {
                assert!(metrics.momentum.is_some());
                assert!(metrics.volatility.is_some());
            }
        }
    }

    #[cfg(feature = "duckdb-backend")]
    #[tokio::test]
    async fn test_duckdb_store_workflow() {
        let analytics = Analytics::new();
        let store = analytics.create_duckdb_store().unwrap();

        // Store prices
        for i in 0..10 {
            let price = PriceObservation::new("TEST-001", 0.50 + (i as f64 * 0.01), "test");
            store.store_price(price).await.unwrap();
        }

        // Verify
        let stats = store.get_storage_stats().await.unwrap();
        assert_eq!(stats.total_records, 10);
        assert_eq!(stats.backend, "duckdb");
    }
}
