use crate::feeds::*;
use crate::publishers::{PublisherRole, VerifiedFeed};
use chrono::{DateTime, Duration, Utc};
use std::collections::HashMap;

/// Configuration for feed aggregation
#[derive(Debug, Clone)]
pub struct AggregatorConfig {
    /// Minimum number of sources required for aggregation
    pub min_sources: usize,
    /// Minimum confidence threshold for accepting a feed
    pub min_confidence: f64,
    /// Maximum age of feeds to consider (seconds)
    pub max_feed_age_seconds: i64,
    /// Agreement threshold for consensus (0.0 - 1.0)
    pub consensus_threshold: f64,
    /// Weight multiplier for first-party sources
    pub first_party_weight: f64,
}

impl Default for AggregatorConfig {
    fn default() -> Self {
        Self {
            min_sources: 2,
            min_confidence: 0.5,
            max_feed_age_seconds: 3600, // 1 hour
            consensus_threshold: 0.66,  // 2/3 agreement
            first_party_weight: 1.5,    // First-party sources get 50% more weight
        }
    }
}

/// Feed aggregator for combining multiple oracle sources
pub struct FeedAggregator {
    config: AggregatorConfig,
    /// Verified feeds indexed by surface ID
    feeds_by_surface: HashMap<String, Vec<VerifiedFeed>>,
    /// Source reliability scores
    source_scores: HashMap<String, ReliabilityScore>,
}

/// Reliability score for a source
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ReliabilityScore {
    pub source_id: String,
    pub total_feeds: u64,
    pub accurate_feeds: u64,
    pub disputed_feeds: u64,
    pub average_confidence: f64,
    pub last_updated: DateTime<Utc>,
}

impl ReliabilityScore {
    pub fn new(source_id: String) -> Self {
        Self {
            source_id,
            total_feeds: 0,
            accurate_feeds: 0,
            disputed_feeds: 0,
            average_confidence: 1.0,
            last_updated: Utc::now(),
        }
    }

    /// Calculate reliability ratio
    pub fn reliability_ratio(&self) -> f64 {
        if self.total_feeds == 0 {
            return 1.0; // Benefit of the doubt for new sources
        }
        let accuracy = self.accurate_feeds as f64 / self.total_feeds as f64;
        let dispute_penalty = (self.disputed_feeds as f64 / self.total_feeds as f64) * 0.5;
        (accuracy - dispute_penalty).max(0.0)
    }

    /// Update score with a new feed result
    pub fn update(&mut self, accurate: bool, disputed: bool, confidence: f64) {
        self.total_feeds += 1;
        if accurate {
            self.accurate_feeds += 1;
        }
        if disputed {
            self.disputed_feeds += 1;
        }
        // Running average of confidence
        self.average_confidence = (self.average_confidence * (self.total_feeds - 1) as f64
            + confidence)
            / self.total_feeds as f64;
        self.last_updated = Utc::now();
    }
}

/// Result of feed aggregation
#[derive(Debug, Clone)]
pub struct AggregationResult {
    pub surface_id: String,
    pub consensus_value: Option<serde_json::Value>,
    pub consensus_confidence: f64,
    pub source_count: usize,
    pub agreeing_sources: usize,
    pub dissenting_sources: usize,
    pub has_consensus: bool,
    pub feeds_considered: Vec<FeedId>,
    pub aggregation_method: AggregationMethod,
}

/// Method used for aggregation
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AggregationMethod {
    /// Single authoritative source
    SingleSource,
    /// Majority voting
    MajorityVote,
    /// Weighted average (for numeric values)
    WeightedAverage,
    /// First-party override (trusted adjudicator)
    FirstPartyOverride,
    /// No consensus reached
    NoConsensus,
}

impl FeedAggregator {
    pub fn new(config: AggregatorConfig) -> Self {
        Self {
            config,
            feeds_by_surface: HashMap::new(),
            source_scores: HashMap::new(),
        }
    }

    /// Add a feed to the aggregator.
    ///
    /// Only feeds checked by [`crate::PublisherRegistry::verify`] are
    /// accepted, so an unsigned or self-signed feed can never count.
    pub fn add_feed(&mut self, feed: VerifiedFeed) {
        let source_id = feed.feed().source.primary_id();

        // Initialize source score if needed
        if !self.source_scores.contains_key(&source_id) {
            self.source_scores
                .insert(source_id.clone(), ReliabilityScore::new(source_id));
        }

        // Add to surface feeds
        self.feeds_by_surface
            .entry(feed.feed().surface_id.clone())
            .or_default()
            .push(feed);
    }

    /// Get all feeds for a surface
    pub fn get_feeds(&self, surface_id: &str) -> Vec<&OracleFeed> {
        self.feeds_by_surface
            .get(surface_id)
            .map(|feeds| feeds.iter().map(VerifiedFeed::feed).collect())
            .unwrap_or_default()
    }

    /// Remove stale feeds older than max age
    pub fn prune_stale_feeds(&mut self) {
        let cutoff = Utc::now() - Duration::seconds(self.config.max_feed_age_seconds);

        for feeds in self.feeds_by_surface.values_mut() {
            feeds.retain(|f| f.feed().timestamp > cutoff);
        }

        // Remove empty entries
        self.feeds_by_surface.retain(|_, feeds| !feeds.is_empty());
    }

    /// Aggregate feeds for a surface
    pub fn aggregate(&self, surface_id: &str) -> AggregationResult {
        let feeds = match self.feeds_by_surface.get(surface_id) {
            Some(f) => f,
            None => {
                return AggregationResult {
                    surface_id: surface_id.to_string(),
                    consensus_value: None,
                    consensus_confidence: 0.0,
                    source_count: 0,
                    agreeing_sources: 0,
                    dissenting_sources: 0,
                    has_consensus: false,
                    feeds_considered: vec![],
                    aggregation_method: AggregationMethod::NoConsensus,
                };
            }
        };

        // Filter by confidence and age
        let cutoff = Utc::now() - Duration::seconds(self.config.max_feed_age_seconds);
        let valid_verified: Vec<&VerifiedFeed> = feeds
            .iter()
            .filter(|f| {
                let f = f.feed();
                f.confidence >= self.config.min_confidence && f.timestamp > cutoff
            })
            .collect();
        let valid_feeds: Vec<&OracleFeed> = valid_verified.iter().map(|f| f.feed()).collect();

        if valid_feeds.is_empty() {
            return AggregationResult {
                surface_id: surface_id.to_string(),
                consensus_value: None,
                consensus_confidence: 0.0,
                source_count: 0,
                agreeing_sources: 0,
                dissenting_sources: 0,
                has_consensus: false,
                feeds_considered: vec![],
                aggregation_method: AggregationMethod::NoConsensus,
            };
        }

        // Check for first-party override: only a feed signed by a key
        // registered as a first-party adjudicator may settle on its own.
        if let Some(first_party) = valid_verified
            .iter()
            .find(|f| f.role() == PublisherRole::FirstPartyAdjudicator && f.feed().is_first_party())
            .map(|f| f.feed())
        {
            return AggregationResult {
                surface_id: surface_id.to_string(),
                consensus_value: Some(first_party.value.clone()),
                consensus_confidence: first_party.effective_confidence(),
                source_count: valid_feeds.len(),
                agreeing_sources: 1,
                dissenting_sources: valid_feeds.len() - 1,
                has_consensus: true,
                feeds_considered: valid_feeds.iter().map(|f| f.feed_id.clone()).collect(),
                aggregation_method: AggregationMethod::FirstPartyOverride,
            };
        }

        // Single source case
        if valid_feeds.len() == 1 {
            let feed = valid_feeds[0];
            return AggregationResult {
                surface_id: surface_id.to_string(),
                consensus_value: Some(feed.value.clone()),
                consensus_confidence: feed.effective_confidence(),
                source_count: 1,
                agreeing_sources: 1,
                dissenting_sources: 0,
                has_consensus: valid_feeds.len() >= self.config.min_sources,
                feeds_considered: vec![feed.feed_id.clone()],
                aggregation_method: AggregationMethod::SingleSource,
            };
        }

        // Try to determine value type and aggregate accordingly
        if let Some(first_value) = valid_feeds.first().and_then(|f| f.resolution_value()) {
            match first_value {
                ResolutionValue::Numeric(_) => self.aggregate_numeric(&valid_feeds, surface_id),
                _ => self.aggregate_majority(&valid_feeds, surface_id),
            }
        } else {
            self.aggregate_majority(&valid_feeds, surface_id)
        }
    }

    /// Aggregate numeric values using weighted average
    fn aggregate_numeric(&self, feeds: &[&OracleFeed], surface_id: &str) -> AggregationResult {
        let mut total_weight = 0.0;
        let mut weighted_sum = 0.0;
        let mut values = Vec::new();

        for feed in feeds {
            if let Some(ResolutionValue::Numeric(v)) = feed.resolution_value() {
                let weight = self.calculate_weight(feed);
                total_weight += weight;
                weighted_sum += v * weight;
                values.push((v, weight));
            }
        }

        if total_weight == 0.0 {
            return AggregationResult {
                surface_id: surface_id.to_string(),
                consensus_value: None,
                consensus_confidence: 0.0,
                source_count: feeds.len(),
                agreeing_sources: 0,
                dissenting_sources: feeds.len(),
                has_consensus: false,
                feeds_considered: feeds.iter().map(|f| f.feed_id.clone()).collect(),
                aggregation_method: AggregationMethod::NoConsensus,
            };
        }

        let avg_value = weighted_sum / total_weight;
        let consensus_confidence = total_weight / feeds.len() as f64;

        // Check how many sources are within 5% of the average
        let tolerance = avg_value.abs() * 0.05;
        let agreeing = values
            .iter()
            .filter(|(v, _)| (v - avg_value).abs() <= tolerance)
            .count();

        AggregationResult {
            surface_id: surface_id.to_string(),
            consensus_value: Some(serde_json::json!(avg_value)),
            consensus_confidence,
            source_count: feeds.len(),
            agreeing_sources: agreeing,
            dissenting_sources: feeds.len() - agreeing,
            has_consensus: agreeing as f64 / feeds.len() as f64 >= self.config.consensus_threshold,
            feeds_considered: feeds.iter().map(|f| f.feed_id.clone()).collect(),
            aggregation_method: AggregationMethod::WeightedAverage,
        }
    }

    /// Aggregate categorical/boolean values using majority voting
    fn aggregate_majority(&self, feeds: &[&OracleFeed], surface_id: &str) -> AggregationResult {
        // Group by value (serialized for comparison)
        let mut value_weights: HashMap<String, (serde_json::Value, f64, usize)> = HashMap::new();

        for feed in feeds {
            let key = serde_json::to_string(&feed.value).unwrap_or_default();
            let weight = self.calculate_weight(feed);

            let entry = value_weights
                .entry(key)
                .or_insert((feed.value.clone(), 0.0, 0));
            entry.1 += weight;
            entry.2 += 1;
        }

        // Find the value with the highest weight
        let (consensus_value, total_weight, agreeing_count) = value_weights
            .values()
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(v, w, c)| (Some(v.clone()), *w, *c))
            .unwrap_or((None, 0.0, 0));

        let total_sources = feeds.len();
        let agreement_ratio = agreeing_count as f64 / total_sources as f64;

        AggregationResult {
            surface_id: surface_id.to_string(),
            consensus_value,
            consensus_confidence: total_weight / total_sources as f64,
            source_count: total_sources,
            agreeing_sources: agreeing_count,
            dissenting_sources: total_sources - agreeing_count,
            has_consensus: agreement_ratio >= self.config.consensus_threshold,
            feeds_considered: feeds.iter().map(|f| f.feed_id.clone()).collect(),
            aggregation_method: AggregationMethod::MajorityVote,
        }
    }

    /// Calculate weight for a feed based on source reliability and confidence
    fn calculate_weight(&self, feed: &OracleFeed) -> f64 {
        let source_id = feed.source.primary_id();
        let source_reliability = self
            .source_scores
            .get(&source_id)
            .map(|s| s.reliability_ratio())
            .unwrap_or(1.0);

        let mut weight = feed.effective_confidence() * source_reliability;

        // Apply first-party bonus
        if feed.is_first_party() {
            weight *= self.config.first_party_weight;
        }

        weight
    }

    /// Update source reliability based on resolution outcome
    pub fn update_source_reliability(&mut self, surface_id: &str, final_value: &serde_json::Value) {
        if let Some(feeds) = self.feeds_by_surface.get(surface_id) {
            let final_str = serde_json::to_string(final_value).unwrap_or_default();

            for feed in feeds.iter().map(VerifiedFeed::feed) {
                let source_id = feed.source.primary_id();
                let feed_str = serde_json::to_string(&feed.value).unwrap_or_default();
                let accurate = feed_str == final_str;

                if let Some(score) = self.source_scores.get_mut(&source_id) {
                    score.update(accurate, false, feed.confidence);
                }
            }
        }
    }

    /// Get reliability score for a source
    pub fn get_source_reliability(&self, source_id: &str) -> Option<&ReliabilityScore> {
        self.source_scores.get(source_id)
    }

    /// Get source score by ID (alias for get_source_reliability)
    pub fn get_source_score(&self, source_id: &str) -> Option<&ReliabilityScore> {
        self.source_scores.get(source_id)
    }

    /// Set a source reliability score
    pub fn set_source_score(&mut self, score: ReliabilityScore) {
        self.source_scores.insert(score.source_id.clone(), score);
    }

    /// Get all source reliability scores
    pub fn all_source_scores(&self) -> &HashMap<String, ReliabilityScore> {
        &self.source_scores
    }

    /// Get total feed count across all surfaces
    pub fn feed_count(&self) -> usize {
        self.feeds_by_surface.values().map(|v| v.len()).sum()
    }

    /// Get total source count
    pub fn source_count(&self) -> usize {
        self.source_scores.len()
    }

    /// Clear feeds for a surface
    pub fn clear_surface(&mut self, surface_id: &str) {
        self.feeds_by_surface.remove(surface_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::publishers::PublisherRegistry;
    use crate::signing::OracleSigner;

    /// Sign a feed with a fresh key, register that key for the feed's
    /// source (as a first-party adjudicator for first-party feeds), and
    /// verify it.
    fn sign_and_verify(builder: FeedBuilder) -> VerifiedFeed {
        let signer = OracleSigner::new();
        let feed = builder.build_with_signer(signer.as_signer());
        let role = if feed.is_first_party() {
            PublisherRole::FirstPartyAdjudicator
        } else {
            PublisherRole::Standard
        };
        let mut registry = PublisherRegistry::new();
        registry
            .register(feed.source.primary_id(), signer.public_key(), role)
            .unwrap();
        registry
            .verify(feed)
            .expect("feed signed by a registered key")
    }

    fn create_test_feed(
        surface_id: &str,
        value: serde_json::Value,
        confidence: f64,
        first_party: bool,
    ) -> VerifiedFeed {
        let source = if first_party {
            FeedSource::FirstParty {
                adjudicator_id: "adj-1".to_string(),
                adjudicator_name: "Test".to_string(),
            }
        } else {
            FeedSource::Newswire {
                provider: format!("provider-{}", rand::random::<u32>()),
                article_id: None,
                url: None,
            }
        };

        sign_and_verify(
            FeedBuilder::new(surface_id, source)
                .value(value)
                .confidence(confidence),
        )
    }

    #[test]
    fn test_aggregator_single_source() {
        let mut aggregator = FeedAggregator::new(AggregatorConfig {
            min_sources: 1,
            ..Default::default()
        });

        let feed = create_test_feed("SURFACE-1", serde_json::json!(true), 0.9, false);
        aggregator.add_feed(feed);

        let result = aggregator.aggregate("SURFACE-1");
        assert!(result.has_consensus);
        assert_eq!(result.source_count, 1);
        assert_eq!(result.aggregation_method, AggregationMethod::SingleSource);
    }

    #[test]
    fn test_aggregator_majority_vote() {
        let mut aggregator = FeedAggregator::new(AggregatorConfig::default());

        // Add 3 feeds: 2 agree, 1 disagrees
        aggregator.add_feed(create_test_feed(
            "SURFACE-1",
            serde_json::json!(true),
            0.9,
            false,
        ));
        aggregator.add_feed(create_test_feed(
            "SURFACE-1",
            serde_json::json!(true),
            0.8,
            false,
        ));
        aggregator.add_feed(create_test_feed(
            "SURFACE-1",
            serde_json::json!(false),
            0.7,
            false,
        ));

        let result = aggregator.aggregate("SURFACE-1");
        assert_eq!(result.source_count, 3);
        assert_eq!(result.agreeing_sources, 2);
        assert!(result.has_consensus);
        assert_eq!(result.consensus_value, Some(serde_json::json!(true)));
        assert_eq!(result.aggregation_method, AggregationMethod::MajorityVote);
    }

    #[test]
    fn test_aggregator_first_party_override() {
        let mut aggregator = FeedAggregator::new(AggregatorConfig::default());

        // Add multiple automated feeds saying "false"
        aggregator.add_feed(create_test_feed(
            "SURFACE-1",
            serde_json::json!(false),
            0.9,
            false,
        ));
        aggregator.add_feed(create_test_feed(
            "SURFACE-1",
            serde_json::json!(false),
            0.9,
            false,
        ));

        // Add first-party feed saying "true"
        aggregator.add_feed(create_test_feed(
            "SURFACE-1",
            serde_json::json!(true),
            0.9,
            true,
        ));

        let result = aggregator.aggregate("SURFACE-1");
        assert!(result.has_consensus);
        assert_eq!(result.consensus_value, Some(serde_json::json!(true)));
        assert_eq!(
            result.aggregation_method,
            AggregationMethod::FirstPartyOverride
        );
    }

    #[test]
    fn test_aggregator_numeric_weighted_average() {
        let mut aggregator = FeedAggregator::new(AggregatorConfig::default());

        // Add numeric feeds with different confidences
        let feed1 = sign_and_verify(
            FeedBuilder::new(
                "SURFACE-1",
                FeedSource::Newswire {
                    provider: "p1".to_string(),
                    article_id: None,
                    url: None,
                },
            )
            .resolution(ResolutionValue::Numeric(100.0))
            .confidence(0.9),
        );

        let feed2 = sign_and_verify(
            FeedBuilder::new(
                "SURFACE-1",
                FeedSource::Newswire {
                    provider: "p2".to_string(),
                    article_id: None,
                    url: None,
                },
            )
            .resolution(ResolutionValue::Numeric(102.0))
            .confidence(0.8),
        );

        aggregator.add_feed(feed1);
        aggregator.add_feed(feed2);

        let result = aggregator.aggregate("SURFACE-1");
        assert_eq!(
            result.aggregation_method,
            AggregationMethod::WeightedAverage
        );
        assert!(result.consensus_value.is_some());
    }

    #[test]
    fn test_reliability_score() {
        let mut score = ReliabilityScore::new("source-1".to_string());

        // Initial reliability should be 1.0 (benefit of doubt)
        assert_eq!(score.reliability_ratio(), 1.0);

        // Add some accurate feeds
        score.update(true, false, 0.9);
        score.update(true, false, 0.8);
        assert!(score.reliability_ratio() > 0.9);

        // Add a disputed feed
        score.update(false, true, 0.7);
        assert!(score.reliability_ratio() < 0.9);
    }

    #[test]
    fn test_no_consensus_without_enough_sources() {
        let aggregator = FeedAggregator::new(AggregatorConfig {
            min_sources: 3,
            ..Default::default()
        });

        let result = aggregator.aggregate("SURFACE-1");
        assert!(!result.has_consensus);
        assert_eq!(result.source_count, 0);
    }

    #[test]
    fn test_prune_stale_feeds() {
        let mut aggregator = FeedAggregator::new(AggregatorConfig {
            max_feed_age_seconds: 1, // Very short for testing
            ..Default::default()
        });

        aggregator.add_feed(create_test_feed(
            "SURFACE-1",
            serde_json::json!(true),
            0.9,
            false,
        ));

        // Wait for feeds to become stale
        std::thread::sleep(std::time::Duration::from_secs(2));

        aggregator.prune_stale_feeds();
        assert!(aggregator.get_feeds("SURFACE-1").is_empty());
    }
}
