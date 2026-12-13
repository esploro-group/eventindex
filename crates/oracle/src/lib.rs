use anyhow::Result;
use async_trait::async_trait;
use eventindex_shared::{HealthStatus, Module};
use tracing::info;

// Module exports
pub mod aggregator;
pub mod dispute;
pub mod feeds;
pub mod signing;
pub mod storage;

pub use aggregator::*;
pub use dispute::*;
pub use feeds::*;
pub use signing::*;
pub use storage::*;

/// Oracle configuration
#[derive(Debug, Clone)]
pub struct OracleConfig {
    /// Storage configuration
    pub storage: OracleStorageConfig,
    /// Aggregator configuration
    pub aggregator: AggregatorConfig,
    /// Whether to auto-prune old feeds
    pub auto_prune: bool,
}

impl Default for OracleConfig {
    fn default() -> Self {
        Self {
            storage: OracleStorageConfig::default(),
            aggregator: AggregatorConfig::default(),
            auto_prune: true,
        }
    }
}

/// Oracle module for feed aggregation and resolution
pub struct Oracle {
    name: String,
    running: bool,
    config: OracleConfig,
    storage: Option<OracleStorage>,
    aggregator: FeedAggregator,
}

impl Oracle {
    pub fn new() -> Self {
        Self {
            name: "oracle".to_string(),
            running: false,
            config: OracleConfig::default(),
            storage: None,
            aggregator: FeedAggregator::new(AggregatorConfig::default()),
        }
    }

    pub fn with_config(config: OracleConfig) -> Self {
        Self {
            name: "oracle".to_string(),
            running: false,
            aggregator: FeedAggregator::new(config.aggregator.clone()),
            config,
            storage: None,
        }
    }

    /// Submit a feed to the oracle
    pub fn submit_feed(&mut self, feed: OracleFeed) -> Result<()> {
        // Store the feed if storage is available
        if let Some(ref storage) = self.storage {
            storage.store_feed(&feed)?;

            // Auto-prune if enabled
            if self.config.auto_prune {
                storage.prune_old_feeds(&feed.surface_id)?;
            }
        }

        // Add to aggregator
        self.aggregator.add_feed(feed);
        Ok(())
    }

    /// Aggregate feeds for a surface
    pub fn aggregate(&self, surface_id: &str) -> AggregationResult {
        self.aggregator.aggregate(surface_id)
    }

    /// Get all feeds for a surface
    pub fn get_feeds(&self, surface_id: &str) -> Vec<&OracleFeed> {
        self.aggregator.get_feeds(surface_id)
    }

    /// Store a resolution
    pub fn store_resolution(&self, resolution: &StoredResolution) -> Result<()> {
        if let Some(ref storage) = self.storage {
            storage.store_resolution(resolution)?;
        }
        Ok(())
    }

    /// Check if a surface is resolved
    pub fn is_resolved(&self, surface_id: &str) -> Result<bool> {
        if let Some(ref storage) = self.storage {
            storage.is_resolved(surface_id)
        } else {
            Ok(false)
        }
    }

    /// Get resolution for a surface
    pub fn get_resolution(&self, surface_id: &str) -> Result<Option<StoredResolution>> {
        if let Some(ref storage) = self.storage {
            storage.get_resolution(surface_id)
        } else {
            Ok(None)
        }
    }

    /// Get source reliability score
    pub fn get_source_score(&self, source_id: &str) -> Option<&ReliabilityScore> {
        self.aggregator.get_source_score(source_id)
    }

    /// Get aggregator reference
    pub fn aggregator(&self) -> &FeedAggregator {
        &self.aggregator
    }

    /// Get mutable aggregator reference
    pub fn aggregator_mut(&mut self) -> &mut FeedAggregator {
        &mut self.aggregator
    }
}

impl Default for Oracle {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Module for Oracle {
    fn name(&self) -> &str {
        &self.name
    }

    async fn start(&mut self) -> Result<()> {
        info!("Starting Oracle module");

        // Initialize storage
        self.storage = Some(OracleStorage::new(self.config.storage.clone())?);

        // Load existing source scores from storage
        if let Some(ref storage) = self.storage {
            let scores = storage.get_all_source_scores()?;
            let score_count = scores.len();
            for score in scores {
                self.aggregator.set_source_score(score);
            }
            info!(score_count, "Loaded source reliability scores");
        }

        self.running = true;
        info!("Oracle module started");
        Ok(())
    }

    async fn stop(&mut self) -> Result<()> {
        info!("Stopping Oracle module");

        // Persist source scores before shutdown
        if let Some(ref storage) = self.storage {
            for score in self.aggregator.all_source_scores().values() {
                storage.store_source_score(score)?;
            }
            storage.flush()?;
        }

        self.running = false;
        info!("Oracle module stopped");
        Ok(())
    }

    async fn health_check(&self) -> Result<HealthStatus> {
        if self.running {
            let feed_count = self.aggregator.feed_count();
            let source_count = self.aggregator.source_count();

            Ok(HealthStatus {
                is_healthy: true,
                message: format!(
                    "Oracle running: {} feeds tracked, {} sources registered",
                    feed_count, source_count
                ),
            })
        } else {
            Ok(HealthStatus {
                is_healthy: false,
                message: "Oracle is stopped".to_string(),
            })
        }
    }

    fn is_running(&self) -> bool {
        self.running
    }
}
