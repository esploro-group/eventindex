use anyhow::Result;
use async_trait::async_trait;
use eventindex_shared::{HealthStatus, Module};
use tracing::{info, warn};

// Module exports
pub mod aggregator;
pub mod dispute;
pub mod feeds;
pub mod publishers;
pub mod signing;
pub mod storage;

pub use aggregator::*;
pub use dispute::*;
pub use feeds::*;
pub use publishers::*;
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
    /// Trusted publisher keys by source id. Feeds whose signer is not
    /// registered here for their source are rejected; the default is empty,
    /// so nothing is accepted until keys are configured.
    pub publishers: PublisherRegistry,
}

impl Default for OracleConfig {
    fn default() -> Self {
        Self {
            storage: OracleStorageConfig::default(),
            aggregator: AggregatorConfig::default(),
            auto_prune: true,
            publishers: PublisherRegistry::default(),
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
    rejections: FeedRejectionLog,
}

impl Oracle {
    pub fn new() -> Self {
        Self {
            name: "oracle".to_string(),
            running: false,
            config: OracleConfig::default(),
            storage: None,
            aggregator: FeedAggregator::new(AggregatorConfig::default()),
            rejections: FeedRejectionLog::default(),
        }
    }

    pub fn with_config(config: OracleConfig) -> Self {
        Self {
            name: "oracle".to_string(),
            running: false,
            aggregator: FeedAggregator::new(config.aggregator.clone()),
            config,
            storage: None,
            rejections: FeedRejectionLog::default(),
        }
    }

    /// Submit a feed to the oracle.
    ///
    /// The feed is verified against the publisher keys registered for its
    /// source (`OracleConfig::publishers`) before it is stored or counted.
    /// Unsigned feeds, feeds from unknown sources, feeds signed by a key not
    /// registered for their source, and first-party feeds not signed by a
    /// registered first-party adjudicator are rejected: the error wraps a
    /// [`FeedRejection`] and the rejection is recorded in
    /// [`Oracle::rejections`].
    pub fn submit_feed(&mut self, feed: OracleFeed) -> Result<()> {
        let verified = match self.config.publishers.verify(feed.clone()) {
            Ok(verified) => verified,
            Err(rejection) => {
                warn!(
                    feed_id = %feed.feed_id,
                    surface_id = %feed.surface_id,
                    source_id = %rejection.source_id(),
                    reason = rejection.reason(),
                    "Rejected oracle feed"
                );
                self.rejections.record(&feed, rejection.clone());
                return Err(rejection.into());
            }
        };
        let feed = verified.feed();

        // Store the feed if storage is available
        if let Some(ref storage) = self.storage {
            storage.store_feed(feed)?;

            // Auto-prune if enabled
            if self.config.auto_prune {
                storage.prune_old_feeds(&feed.surface_id)?;
            }
        }

        // Add to aggregator
        self.aggregator.add_feed(verified);
        Ok(())
    }

    /// Registered publisher keys.
    pub fn publishers(&self) -> &PublisherRegistry {
        &self.config.publishers
    }

    /// Mutable access to the registered publisher keys, to add keys at run
    /// time.
    pub fn publishers_mut(&mut self) -> &mut PublisherRegistry {
        &mut self.config.publishers
    }

    /// Feeds rejected by [`Oracle::submit_feed`]: total, counts by reason,
    /// and the most recent rejections.
    pub fn rejections(&self) -> &FeedRejectionLog {
        &self.rejections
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
            let rejected = self.rejections.total();

            Ok(HealthStatus {
                is_healthy: true,
                message: format!(
                    "Oracle running: {} feeds tracked, {} sources registered, {} feeds rejected",
                    feed_count, source_count, rejected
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

#[cfg(test)]
mod tests {
    use super::*;

    fn newswire(provider: &str) -> FeedSource {
        FeedSource::Newswire {
            provider: provider.to_string(),
            article_id: None,
            url: None,
        }
    }

    fn first_party(id: &str) -> FeedSource {
        FeedSource::FirstParty {
            adjudicator_id: id.to_string(),
            adjudicator_name: "Adjudicator".to_string(),
        }
    }

    fn signed(source: FeedSource, value: bool, signer: &OracleSigner) -> OracleFeed {
        FeedBuilder::new("SURFACE-1", source)
            .value(serde_json::json!(value))
            .confidence(0.9)
            .build_with_signer(signer.as_signer())
    }

    fn rejection_of(result: Result<()>) -> FeedRejection {
        result
            .expect_err("feed should be rejected")
            .downcast::<FeedRejection>()
            .expect("error is a FeedRejection")
    }

    /// An oracle with two registered newswire publishers and one
    /// registered first-party adjudicator.
    fn oracle_with_publishers() -> (Oracle, OracleSigner, OracleSigner, OracleSigner) {
        let reuters = OracleSigner::new();
        let ap = OracleSigner::new();
        let adjudicator = OracleSigner::new();
        let mut publishers = PublisherRegistry::new();
        publishers
            .register("reuters", reuters.public_key(), PublisherRole::Standard)
            .unwrap();
        publishers
            .register("ap", ap.public_key(), PublisherRole::Standard)
            .unwrap();
        publishers
            .register(
                "adj-1",
                adjudicator.public_key(),
                PublisherRole::FirstPartyAdjudicator,
            )
            .unwrap();
        let oracle = Oracle::with_config(OracleConfig {
            publishers,
            ..Default::default()
        });
        (oracle, reuters, ap, adjudicator)
    }

    #[test]
    fn default_oracle_rejects_every_feed() {
        let mut oracle = Oracle::new();
        let signer = OracleSigner::new();
        let err = rejection_of(oracle.submit_feed(signed(newswire("reuters"), true, &signer)));
        assert_eq!(err.reason(), "unknown_source");
        assert!(oracle.get_feeds("SURFACE-1").is_empty());
    }

    #[test]
    fn submit_feed_accepts_registered_publisher() {
        let (mut oracle, reuters, ap, _) = oracle_with_publishers();
        oracle
            .submit_feed(signed(newswire("reuters"), true, &reuters))
            .unwrap();
        oracle
            .submit_feed(signed(newswire("ap"), true, &ap))
            .unwrap();
        assert_eq!(oracle.get_feeds("SURFACE-1").len(), 2);
        let result = oracle.aggregate("SURFACE-1");
        assert!(result.has_consensus);
        assert_eq!(result.consensus_value, Some(serde_json::json!(true)));
        assert_eq!(oracle.rejections().total(), 0);
    }

    #[test]
    fn submit_feed_rejects_unsigned_feed() {
        let (mut oracle, _, _, _) = oracle_with_publishers();
        let unsigned = FeedBuilder::new("SURFACE-1", newswire("reuters"))
            .value(serde_json::json!(true))
            .build_with_signer(|_| (vec![], vec![]));
        let err = rejection_of(oracle.submit_feed(unsigned));
        assert_eq!(err.reason(), "unsigned");
        assert!(oracle.get_feeds("SURFACE-1").is_empty());
        assert_eq!(oracle.rejections().by_reason().get("unsigned"), Some(&1));
    }

    #[test]
    fn submit_feed_rejects_unregistered_key() {
        let (mut oracle, _, _, _) = oracle_with_publishers();
        let attacker = OracleSigner::new();
        let err = rejection_of(oracle.submit_feed(signed(newswire("reuters"), true, &attacker)));
        assert_eq!(err.reason(), "key_not_registered");
        assert!(oracle.get_feeds("SURFACE-1").is_empty());
    }

    #[test]
    fn submit_feed_rejects_key_registered_to_other_source() {
        let (mut oracle, reuters, _, _) = oracle_with_publishers();
        let err = rejection_of(oracle.submit_feed(signed(newswire("ap"), true, &reuters)));
        assert_eq!(
            err,
            FeedRejection::KeyNotRegistered {
                source_id: "ap".into()
            }
        );
        assert!(oracle.get_feeds("SURFACE-1").is_empty());
    }

    #[test]
    fn submit_feed_rejects_unknown_source() {
        let (mut oracle, reuters, _, _) = oracle_with_publishers();
        let err = rejection_of(oracle.submit_feed(signed(newswire("bloomberg"), true, &reuters)));
        assert_eq!(err.reason(), "unknown_source");
    }

    #[test]
    fn forged_first_party_feed_cannot_override() {
        let (mut oracle, reuters, ap, _) = oracle_with_publishers();
        oracle
            .submit_feed(signed(newswire("reuters"), false, &reuters))
            .unwrap();
        oracle
            .submit_feed(signed(newswire("ap"), false, &ap))
            .unwrap();

        // Self-declared first-party feed, signed with a fresh key.
        let attacker = OracleSigner::new();
        let err = rejection_of(oracle.submit_feed(signed(first_party("adj-1"), true, &attacker)));
        assert_eq!(err.reason(), "key_not_registered");

        // First-party claim signed by a registered, but non-adjudicator, key
        // for an id registered only as a standard source.
        let err = rejection_of(oracle.submit_feed(signed(first_party("reuters"), true, &reuters)));
        assert_eq!(err.reason(), "first_party_not_authorized");

        let result = oracle.aggregate("SURFACE-1");
        assert_ne!(
            result.aggregation_method,
            AggregationMethod::FirstPartyOverride
        );
        assert_eq!(result.consensus_value, Some(serde_json::json!(false)));
        assert_eq!(oracle.rejections().total(), 2);
    }

    #[test]
    fn registered_first_party_adjudicator_overrides() {
        let (mut oracle, reuters, ap, adjudicator) = oracle_with_publishers();
        oracle
            .submit_feed(signed(newswire("reuters"), false, &reuters))
            .unwrap();
        oracle
            .submit_feed(signed(newswire("ap"), false, &ap))
            .unwrap();
        oracle
            .submit_feed(signed(first_party("adj-1"), true, &adjudicator))
            .unwrap();

        let result = oracle.aggregate("SURFACE-1");
        assert_eq!(
            result.aggregation_method,
            AggregationMethod::FirstPartyOverride
        );
        assert_eq!(result.consensus_value, Some(serde_json::json!(true)));
    }
}
