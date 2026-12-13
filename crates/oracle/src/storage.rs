use crate::aggregator::ReliabilityScore;
use crate::dispute::DisputeProcess;
use crate::feeds::*;
use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use sled::{Db, Tree};
use std::path::PathBuf;
use tracing::{debug, info};

/// Tree names for sled storage
const FEEDS_TREE: &str = "oracle_feeds";
const SOURCES_TREE: &str = "oracle_sources";
const RESOLUTIONS_TREE: &str = "oracle_resolutions";
const DISPUTES_TREE: &str = "oracle_disputes";

/// Configuration for oracle storage
#[derive(Debug, Clone)]
pub struct OracleStorageConfig {
    /// Path to the database directory
    pub db_path: PathBuf,
    /// Maximum feeds to store per surface
    pub max_feeds_per_surface: usize,
    /// Enable auto-flush
    pub auto_flush: bool,
}

impl Default for OracleStorageConfig {
    fn default() -> Self {
        Self {
            db_path: PathBuf::from("./data/oracle"),
            max_feeds_per_surface: 100,
            auto_flush: true,
        }
    }
}

/// Stored resolution for a surface
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct StoredResolution {
    pub surface_id: String,
    pub final_value: serde_json::Value,
    pub resolved_at: DateTime<Utc>,
    pub resolution_source: String,
    pub contributing_feeds: Vec<FeedId>,
    pub confidence: f64,
}

/// Oracle storage for persisting feeds and source data
pub struct OracleStorage {
    db: Db,
    feeds_tree: Tree,
    sources_tree: Tree,
    resolutions_tree: Tree,
    disputes_tree: Tree,
    config: OracleStorageConfig,
}

impl OracleStorage {
    /// Create a new oracle storage
    pub fn new(config: OracleStorageConfig) -> Result<Self> {
        std::fs::create_dir_all(&config.db_path)?;

        let db = sled::open(&config.db_path)
            .map_err(|e| anyhow!("Failed to open oracle database: {}", e))?;

        let feeds_tree = db.open_tree(FEEDS_TREE)?;
        let sources_tree = db.open_tree(SOURCES_TREE)?;
        let resolutions_tree = db.open_tree(RESOLUTIONS_TREE)?;
        let disputes_tree = db.open_tree(DISPUTES_TREE)?;

        info!(path = ?config.db_path, "Oracle storage initialized");

        Ok(Self {
            db,
            feeds_tree,
            sources_tree,
            resolutions_tree,
            disputes_tree,
            config,
        })
    }

    /// Create a temporary in-memory storage for testing
    pub fn new_temporary() -> Result<Self> {
        let db = sled::Config::new().temporary(true).open()?;
        let feeds_tree = db.open_tree(FEEDS_TREE)?;
        let sources_tree = db.open_tree(SOURCES_TREE)?;
        let resolutions_tree = db.open_tree(RESOLUTIONS_TREE)?;
        let disputes_tree = db.open_tree(DISPUTES_TREE)?;

        Ok(Self {
            db,
            feeds_tree,
            sources_tree,
            resolutions_tree,
            disputes_tree,
            config: OracleStorageConfig::default(),
        })
    }

    // ==================== Feed Operations ====================

    /// Store a feed
    pub fn store_feed(&self, feed: &OracleFeed) -> Result<()> {
        let key = self.feed_key(&feed.surface_id, &feed.feed_id);
        let value =
            serde_json::to_vec(feed).map_err(|e| anyhow!("Failed to serialize feed: {}", e))?;

        self.feeds_tree.insert(key, value)?;

        debug!(feed_id = %feed.feed_id, surface_id = %feed.surface_id, "Feed stored");
        Ok(())
    }

    /// Get a feed by ID
    pub fn get_feed(&self, surface_id: &str, feed_id: &str) -> Result<Option<OracleFeed>> {
        let key = self.feed_key(surface_id, feed_id);

        match self.feeds_tree.get(&key)? {
            Some(bytes) => {
                let feed: OracleFeed = serde_json::from_slice(&bytes)
                    .map_err(|e| anyhow!("Failed to deserialize feed: {}", e))?;
                Ok(Some(feed))
            }
            None => Ok(None),
        }
    }

    /// Get all feeds for a surface
    pub fn get_feeds_for_surface(&self, surface_id: &str) -> Result<Vec<OracleFeed>> {
        let prefix = format!("{}:", surface_id);
        let mut feeds = Vec::new();

        for result in self.feeds_tree.scan_prefix(prefix.as_bytes()) {
            let (_, bytes) = result?;
            let feed: OracleFeed = serde_json::from_slice(&bytes)
                .map_err(|e| anyhow!("Failed to deserialize feed: {}", e))?;
            feeds.push(feed);
        }

        // Sort by timestamp descending
        feeds.sort_by_key(|f| std::cmp::Reverse(f.timestamp));

        Ok(feeds)
    }

    /// Delete a feed
    pub fn delete_feed(&self, surface_id: &str, feed_id: &str) -> Result<()> {
        let key = self.feed_key(surface_id, feed_id);
        self.feeds_tree.remove(&key)?;
        Ok(())
    }

    /// Delete all feeds for a surface
    pub fn delete_feeds_for_surface(&self, surface_id: &str) -> Result<usize> {
        let prefix = format!("{}:", surface_id);
        let mut count = 0;

        let keys: Vec<_> = self
            .feeds_tree
            .scan_prefix(prefix.as_bytes())
            .filter_map(|r| r.ok().map(|(k, _)| k))
            .collect();

        for key in keys {
            self.feeds_tree.remove(&key)?;
            count += 1;
        }

        Ok(count)
    }

    /// Prune old feeds keeping only the most recent N per surface
    pub fn prune_old_feeds(&self, surface_id: &str) -> Result<usize> {
        let mut feeds = self.get_feeds_for_surface(surface_id)?;

        if feeds.len() <= self.config.max_feeds_per_surface {
            return Ok(0);
        }

        // Already sorted by timestamp desc, remove oldest
        let to_remove = feeds.split_off(self.config.max_feeds_per_surface);
        let count = to_remove.len();

        for feed in to_remove {
            self.delete_feed(surface_id, &feed.feed_id)?;
        }

        Ok(count)
    }

    // ==================== Source Operations ====================

    /// Store a source reliability score
    pub fn store_source_score(&self, score: &ReliabilityScore) -> Result<()> {
        let value =
            serde_json::to_vec(score).map_err(|e| anyhow!("Failed to serialize score: {}", e))?;

        self.sources_tree
            .insert(score.source_id.as_bytes(), value)?;
        Ok(())
    }

    /// Get a source reliability score
    pub fn get_source_score(&self, source_id: &str) -> Result<Option<ReliabilityScore>> {
        match self.sources_tree.get(source_id.as_bytes())? {
            Some(bytes) => {
                let score: ReliabilityScore = serde_json::from_slice(&bytes)
                    .map_err(|e| anyhow!("Failed to deserialize score: {}", e))?;
                Ok(Some(score))
            }
            None => Ok(None),
        }
    }

    /// Get all source reliability scores
    pub fn get_all_source_scores(&self) -> Result<Vec<ReliabilityScore>> {
        let mut scores = Vec::new();

        for result in self.sources_tree.iter() {
            let (_, bytes) = result?;
            let score: ReliabilityScore = serde_json::from_slice(&bytes)
                .map_err(|e| anyhow!("Failed to deserialize score: {}", e))?;
            scores.push(score);
        }

        Ok(scores)
    }

    // ==================== Resolution Operations ====================

    /// Store a resolution
    pub fn store_resolution(&self, resolution: &StoredResolution) -> Result<()> {
        let value = serde_json::to_vec(resolution)
            .map_err(|e| anyhow!("Failed to serialize resolution: {}", e))?;

        self.resolutions_tree
            .insert(resolution.surface_id.as_bytes(), value)?;

        info!(surface_id = %resolution.surface_id, "Resolution stored");
        Ok(())
    }

    /// Get a resolution for a surface
    pub fn get_resolution(&self, surface_id: &str) -> Result<Option<StoredResolution>> {
        match self.resolutions_tree.get(surface_id.as_bytes())? {
            Some(bytes) => {
                let resolution: StoredResolution = serde_json::from_slice(&bytes)
                    .map_err(|e| anyhow!("Failed to deserialize resolution: {}", e))?;
                Ok(Some(resolution))
            }
            None => Ok(None),
        }
    }

    /// Check if a surface has been resolved
    pub fn is_resolved(&self, surface_id: &str) -> Result<bool> {
        Ok(self.resolutions_tree.contains_key(surface_id.as_bytes())?)
    }

    /// Get all resolutions
    pub fn get_all_resolutions(&self) -> Result<Vec<StoredResolution>> {
        let mut resolutions = Vec::new();

        for result in self.resolutions_tree.iter() {
            let (_, bytes) = result?;
            let resolution: StoredResolution = serde_json::from_slice(&bytes)
                .map_err(|e| anyhow!("Failed to deserialize resolution: {}", e))?;
            resolutions.push(resolution);
        }

        Ok(resolutions)
    }

    // ==================== Dispute Operations ====================

    /// Store a dispute process
    pub fn store_dispute(&self, dispute: &DisputeProcess) -> Result<()> {
        let value = serde_json::to_vec(dispute)
            .map_err(|e| anyhow!("Failed to serialize dispute: {}", e))?;

        self.disputes_tree
            .insert(dispute.surface_id.as_bytes(), value)?;

        debug!(
            surface_id = %dispute.surface_id,
            dispute_id = %dispute.dispute_id,
            status = ?dispute.status,
            "Dispute stored"
        );
        Ok(())
    }

    /// Get a dispute by surface ID
    pub fn get_dispute(&self, surface_id: &str) -> Result<Option<DisputeProcess>> {
        match self.disputes_tree.get(surface_id.as_bytes())? {
            Some(bytes) => {
                let dispute: DisputeProcess = serde_json::from_slice(&bytes)
                    .map_err(|e| anyhow!("Failed to deserialize dispute: {}", e))?;
                Ok(Some(dispute))
            }
            None => Ok(None),
        }
    }

    /// Get all disputes
    pub fn get_all_disputes(&self) -> Result<Vec<DisputeProcess>> {
        let mut disputes = Vec::new();

        for result in self.disputes_tree.iter() {
            let (_, bytes) = result?;
            let dispute: DisputeProcess = serde_json::from_slice(&bytes)
                .map_err(|e| anyhow!("Failed to deserialize dispute: {}", e))?;
            disputes.push(dispute);
        }

        Ok(disputes)
    }

    /// Get active (non-finalized) disputes
    pub fn get_active_disputes(&self) -> Result<Vec<DisputeProcess>> {
        let all = self.get_all_disputes()?;
        Ok(all.into_iter().filter(|d| !d.is_final()).collect())
    }

    /// Get finalized disputes
    pub fn get_finalized_disputes(&self) -> Result<Vec<DisputeProcess>> {
        let all = self.get_all_disputes()?;
        Ok(all.into_iter().filter(|d| d.is_final()).collect())
    }

    /// Delete a dispute
    pub fn delete_dispute(&self, surface_id: &str) -> Result<()> {
        self.disputes_tree.remove(surface_id.as_bytes())?;
        Ok(())
    }

    // ==================== Utility Operations ====================

    /// Flush all pending writes
    pub fn flush(&self) -> Result<()> {
        self.db.flush()?;
        Ok(())
    }

    /// Get storage statistics
    pub fn stats(&self) -> Result<OracleStorageStats> {
        Ok(OracleStorageStats {
            feed_count: self.feeds_tree.len(),
            source_count: self.sources_tree.len(),
            resolution_count: self.resolutions_tree.len(),
            dispute_count: self.disputes_tree.len(),
            db_size_bytes: self.db.size_on_disk().unwrap_or(0),
        })
    }

    /// Generate a feed key
    fn feed_key(&self, surface_id: &str, feed_id: &str) -> Vec<u8> {
        format!("{}:{}", surface_id, feed_id).into_bytes()
    }
}

/// Storage statistics
#[derive(Debug, Clone)]
pub struct OracleStorageStats {
    pub feed_count: usize,
    pub source_count: usize,
    pub resolution_count: usize,
    pub dispute_count: usize,
    pub db_size_bytes: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feeds::{FeedBuilder, FeedSource, ResolutionValue};

    fn create_test_feed(surface_id: &str) -> OracleFeed {
        FeedBuilder::new(
            surface_id,
            FeedSource::Newswire {
                provider: "test".to_string(),
                article_id: None,
                url: None,
            },
        )
        .resolution(ResolutionValue::Boolean(true))
        .confidence(0.9)
        .build_with_signer(|_| (vec![1, 2, 3], vec![4, 5, 6]))
    }

    #[test]
    fn test_store_and_get_feed() {
        let storage = OracleStorage::new_temporary().unwrap();
        let feed = create_test_feed("SURFACE-1");
        let feed_id = feed.feed_id.clone();

        storage.store_feed(&feed).unwrap();

        let retrieved = storage.get_feed("SURFACE-1", &feed_id).unwrap().unwrap();
        assert_eq!(retrieved.surface_id, "SURFACE-1");
        assert_eq!(retrieved.feed_id, feed_id);
    }

    #[test]
    fn test_get_feeds_for_surface() {
        let storage = OracleStorage::new_temporary().unwrap();

        // Store multiple feeds
        for _ in 0..5 {
            let feed = create_test_feed("SURFACE-1");
            storage.store_feed(&feed).unwrap();
        }

        // Store feeds for different surface
        let feed2 = create_test_feed("SURFACE-2");
        storage.store_feed(&feed2).unwrap();

        let feeds = storage.get_feeds_for_surface("SURFACE-1").unwrap();
        assert_eq!(feeds.len(), 5);

        let feeds2 = storage.get_feeds_for_surface("SURFACE-2").unwrap();
        assert_eq!(feeds2.len(), 1);
    }

    #[test]
    fn test_delete_feed() {
        let storage = OracleStorage::new_temporary().unwrap();
        let feed = create_test_feed("SURFACE-1");
        let feed_id = feed.feed_id.clone();

        storage.store_feed(&feed).unwrap();
        assert!(storage.get_feed("SURFACE-1", &feed_id).unwrap().is_some());

        storage.delete_feed("SURFACE-1", &feed_id).unwrap();
        assert!(storage.get_feed("SURFACE-1", &feed_id).unwrap().is_none());
    }

    #[test]
    fn test_store_and_get_source_score() {
        let storage = OracleStorage::new_temporary().unwrap();

        let mut score = ReliabilityScore::new("source-1".to_string());
        score.update(true, false, 0.9);
        score.update(true, false, 0.8);

        storage.store_source_score(&score).unwrap();

        let retrieved = storage.get_source_score("source-1").unwrap().unwrap();
        assert_eq!(retrieved.source_id, "source-1");
        assert_eq!(retrieved.total_feeds, 2);
        assert_eq!(retrieved.accurate_feeds, 2);
    }

    #[test]
    fn test_store_and_get_resolution() {
        let storage = OracleStorage::new_temporary().unwrap();

        let resolution = StoredResolution {
            surface_id: "SURFACE-1".to_string(),
            final_value: serde_json::json!(true),
            resolved_at: Utc::now(),
            resolution_source: "aggregation".to_string(),
            contributing_feeds: vec!["feed-1".to_string(), "feed-2".to_string()],
            confidence: 0.95,
        };

        storage.store_resolution(&resolution).unwrap();

        let retrieved = storage.get_resolution("SURFACE-1").unwrap().unwrap();
        assert_eq!(retrieved.surface_id, "SURFACE-1");
        assert_eq!(retrieved.final_value, serde_json::json!(true));

        assert!(storage.is_resolved("SURFACE-1").unwrap());
        assert!(!storage.is_resolved("SURFACE-2").unwrap());
    }

    #[test]
    fn test_prune_old_feeds() {
        let config = OracleStorageConfig {
            max_feeds_per_surface: 3,
            ..Default::default()
        };

        let db = sled::Config::new().temporary(true).open().unwrap();
        let storage = OracleStorage {
            feeds_tree: db.open_tree(FEEDS_TREE).unwrap(),
            sources_tree: db.open_tree(SOURCES_TREE).unwrap(),
            resolutions_tree: db.open_tree(RESOLUTIONS_TREE).unwrap(),
            disputes_tree: db.open_tree(DISPUTES_TREE).unwrap(),
            db,
            config,
        };

        // Store 5 feeds
        for _ in 0..5 {
            let feed = create_test_feed("SURFACE-1");
            storage.store_feed(&feed).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(10)); // Ensure different timestamps
        }

        let pruned = storage.prune_old_feeds("SURFACE-1").unwrap();
        assert_eq!(pruned, 2); // Should remove 2 to keep 3

        let remaining = storage.get_feeds_for_surface("SURFACE-1").unwrap();
        assert_eq!(remaining.len(), 3);
    }

    #[test]
    fn test_storage_stats() {
        let storage = OracleStorage::new_temporary().unwrap();

        storage.store_feed(&create_test_feed("SURFACE-1")).unwrap();
        storage.store_feed(&create_test_feed("SURFACE-2")).unwrap();

        let stats = storage.stats().unwrap();
        assert_eq!(stats.feed_count, 2);
    }

    #[test]
    fn test_store_and_get_dispute() {
        use crate::dispute::{DisputeProcess, DisputeWindows};

        let storage = OracleStorage::new_temporary().unwrap();
        let dispute = DisputeProcess::new("SURFACE-1".to_string(), DisputeWindows::default());
        let dispute_id = dispute.dispute_id.clone();

        storage.store_dispute(&dispute).unwrap();

        let retrieved = storage.get_dispute("SURFACE-1").unwrap().unwrap();
        assert_eq!(retrieved.surface_id, "SURFACE-1");
        assert_eq!(retrieved.dispute_id, dispute_id);
    }

    #[test]
    fn test_get_all_disputes() {
        use crate::dispute::{DisputeProcess, DisputeWindows};

        let storage = OracleStorage::new_temporary().unwrap();

        let dispute1 = DisputeProcess::new("SURFACE-1".to_string(), DisputeWindows::default());
        let dispute2 = DisputeProcess::new("SURFACE-2".to_string(), DisputeWindows::default());

        storage.store_dispute(&dispute1).unwrap();
        storage.store_dispute(&dispute2).unwrap();

        let all = storage.get_all_disputes().unwrap();
        assert_eq!(all.len(), 2);
    }

    #[test]
    fn test_delete_dispute() {
        use crate::dispute::{DisputeProcess, DisputeWindows};

        let storage = OracleStorage::new_temporary().unwrap();
        let dispute = DisputeProcess::new("SURFACE-1".to_string(), DisputeWindows::default());

        storage.store_dispute(&dispute).unwrap();
        assert!(storage.get_dispute("SURFACE-1").unwrap().is_some());

        storage.delete_dispute("SURFACE-1").unwrap();
        assert!(storage.get_dispute("SURFACE-1").unwrap().is_none());
    }
}
