use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Unique identifier for a feed
pub type FeedId = String;

/// Unique identifier for a feed source
pub type SourceId = String;

/// Oracle feed containing resolution data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OracleFeed {
    /// Unique feed identifier
    pub feed_id: FeedId,
    /// Source that provided this feed
    pub source: FeedSource,
    /// Surface ID this feed resolves
    pub surface_id: String,
    /// Resolution value (JSON for flexibility)
    pub value: serde_json::Value,
    /// Timestamp when the feed was created
    pub timestamp: DateTime<Utc>,
    /// Ed25519 signature of the feed data
    pub signature: Vec<u8>,
    /// Public key used for signing
    pub signer_key: Vec<u8>,
    /// Confidence score (0.0 - 1.0)
    pub confidence: f64,
    /// Optional metadata
    pub metadata: Option<serde_json::Value>,
}

/// Feed source types
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum FeedSource {
    /// First-party adjudicator (human reviewer)
    FirstParty {
        adjudicator_id: String,
        adjudicator_name: String,
    },
    /// Newswire/news API source
    Newswire {
        provider: String,
        article_id: Option<String>,
        url: Option<String>,
    },
    /// Government API source
    GovAPI { endpoint: String, agency: String },
    /// Automated data feed
    AutomatedFeed { provider: String, feed_type: String },
    /// Aggregated from multiple sources
    Aggregated {
        source_count: usize,
        source_ids: Vec<SourceId>,
    },
}

impl FeedSource {
    /// Get the source type as a string
    pub fn source_type(&self) -> &'static str {
        match self {
            FeedSource::FirstParty { .. } => "first_party",
            FeedSource::Newswire { .. } => "newswire",
            FeedSource::GovAPI { .. } => "gov_api",
            FeedSource::AutomatedFeed { .. } => "automated",
            FeedSource::Aggregated { .. } => "aggregated",
        }
    }

    /// Get the primary identifier for this source
    pub fn primary_id(&self) -> String {
        match self {
            FeedSource::FirstParty { adjudicator_id, .. } => adjudicator_id.clone(),
            FeedSource::Newswire { provider, .. } => provider.clone(),
            FeedSource::GovAPI { agency, .. } => agency.clone(),
            FeedSource::AutomatedFeed { provider, .. } => provider.clone(),
            FeedSource::Aggregated { source_count, .. } => format!("aggregated_{}", source_count),
        }
    }

    /// Get base reliability weight for this source type
    pub fn base_reliability(&self) -> f64 {
        match self {
            FeedSource::FirstParty { .. } => 0.95, // Human adjudicators highly trusted
            FeedSource::GovAPI { .. } => 0.90,     // Government data very reliable
            FeedSource::Newswire { .. } => 0.75,   // News sources moderately reliable
            FeedSource::AutomatedFeed { .. } => 0.70, // Automated feeds need verification
            FeedSource::Aggregated { source_count, .. } => {
                // More sources = higher reliability (up to 0.95)
                (0.7 + (*source_count as f64 * 0.05)).min(0.95)
            }
        }
    }
}

/// Resolution value types
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ResolutionValue {
    /// Boolean outcome (yes/no)
    Boolean(bool),
    /// Numeric value (e.g., price, score)
    Numeric(f64),
    /// Categorical outcome (e.g., winner name)
    Categorical(String),
    /// Range value for interval claims
    Range { lower: f64, upper: f64 },
    /// Void/cancelled event
    Void { reason: String },
    /// Pending resolution
    Pending,
}

impl ResolutionValue {
    /// Convert to JSON value
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }

    /// Parse from JSON value
    pub fn from_json(value: &serde_json::Value) -> Option<Self> {
        serde_json::from_value(value.clone()).ok()
    }
}

/// Feed status
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum FeedStatus {
    /// Feed received but not yet verified
    Pending,
    /// Feed verified and accepted
    Verified,
    /// Feed rejected (invalid signature, etc.)
    Rejected,
    /// Feed disputed
    Disputed,
    /// Feed superseded by newer data
    Superseded,
}

/// Feed verification result
#[derive(Debug, Clone)]
pub struct FeedVerification {
    pub feed_id: FeedId,
    pub valid_signature: bool,
    pub valid_timestamp: bool,
    pub valid_source: bool,
    pub confidence_check: bool,
    pub overall_valid: bool,
    pub errors: Vec<String>,
}

impl FeedVerification {
    pub fn new(feed_id: FeedId) -> Self {
        Self {
            feed_id,
            valid_signature: false,
            valid_timestamp: false,
            valid_source: false,
            confidence_check: false,
            overall_valid: false,
            errors: Vec::new(),
        }
    }

    pub fn finalize(&mut self) {
        self.overall_valid = self.valid_signature
            && self.valid_timestamp
            && self.valid_source
            && self.confidence_check;
    }
}

/// Builder for creating oracle feeds
pub struct FeedBuilder {
    surface_id: String,
    source: FeedSource,
    value: serde_json::Value,
    confidence: f64,
    metadata: Option<serde_json::Value>,
}

impl FeedBuilder {
    pub fn new(surface_id: impl Into<String>, source: FeedSource) -> Self {
        Self {
            surface_id: surface_id.into(),
            source,
            value: serde_json::Value::Null,
            confidence: 1.0,
            metadata: None,
        }
    }

    pub fn value(mut self, value: serde_json::Value) -> Self {
        self.value = value;
        self
    }

    pub fn resolution(mut self, resolution: ResolutionValue) -> Self {
        self.value = resolution.to_json();
        self
    }

    pub fn confidence(mut self, confidence: f64) -> Self {
        self.confidence = confidence.clamp(0.0, 1.0);
        self
    }

    pub fn metadata(mut self, metadata: serde_json::Value) -> Self {
        self.metadata = Some(metadata);
        self
    }

    /// Build the feed (requires signing function)
    pub fn build_with_signer<F>(self, sign_fn: F) -> OracleFeed
    where
        F: FnOnce(&[u8]) -> (Vec<u8>, Vec<u8>),
    {
        let feed_id = Uuid::new_v4().to_string();
        let timestamp = Utc::now();

        // Create signable data
        let signable = SignableFeed {
            feed_id: feed_id.clone(),
            source: self.source.clone(),
            surface_id: self.surface_id.clone(),
            value: self.value.clone(),
            timestamp,
            confidence: self.confidence,
        };

        let signable_bytes = bincode::serialize(&signable).unwrap_or_default();
        let (signature, signer_key) = sign_fn(&signable_bytes);

        OracleFeed {
            feed_id,
            source: self.source,
            surface_id: self.surface_id,
            value: self.value,
            timestamp,
            signature,
            signer_key,
            confidence: self.confidence,
            metadata: self.metadata,
        }
    }
}

/// Data that gets signed for a feed
#[derive(Serialize, Deserialize)]
struct SignableFeed {
    feed_id: FeedId,
    source: FeedSource,
    surface_id: String,
    value: serde_json::Value,
    timestamp: DateTime<Utc>,
    confidence: f64,
}

impl OracleFeed {
    /// Get the data that was signed
    pub fn signable_data(&self) -> Vec<u8> {
        let signable = SignableFeed {
            feed_id: self.feed_id.clone(),
            source: self.source.clone(),
            surface_id: self.surface_id.clone(),
            value: self.value.clone(),
            timestamp: self.timestamp,
            confidence: self.confidence,
        };
        bincode::serialize(&signable).unwrap_or_default()
    }

    /// Get the resolution value if parseable
    pub fn resolution_value(&self) -> Option<ResolutionValue> {
        ResolutionValue::from_json(&self.value)
    }

    /// Check if this feed is from a first-party source
    pub fn is_first_party(&self) -> bool {
        matches!(self.source, FeedSource::FirstParty { .. })
    }

    /// Get the effective confidence (source reliability * stated confidence)
    pub fn effective_confidence(&self) -> f64 {
        self.source.base_reliability() * self.confidence
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_feed_source_types() {
        let first_party = FeedSource::FirstParty {
            adjudicator_id: "adj-1".to_string(),
            adjudicator_name: "John Doe".to_string(),
        };
        assert_eq!(first_party.source_type(), "first_party");
        assert!(first_party.base_reliability() > 0.9);

        let newswire = FeedSource::Newswire {
            provider: "Reuters".to_string(),
            article_id: Some("12345".to_string()),
            url: None,
        };
        assert_eq!(newswire.source_type(), "newswire");
        assert!(newswire.base_reliability() >= 0.7);
    }

    #[test]
    fn test_resolution_values() {
        let boolean = ResolutionValue::Boolean(true);
        let json = boolean.to_json();
        let parsed = ResolutionValue::from_json(&json).unwrap();
        assert_eq!(parsed, boolean);

        let numeric = ResolutionValue::Numeric(42.5);
        let json = numeric.to_json();
        let parsed = ResolutionValue::from_json(&json).unwrap();
        assert_eq!(parsed, numeric);

        let range = ResolutionValue::Range {
            lower: 10.0,
            upper: 20.0,
        };
        let json = range.to_json();
        let parsed = ResolutionValue::from_json(&json).unwrap();
        assert_eq!(parsed, range);
    }

    #[test]
    fn test_feed_builder() {
        let feed = FeedBuilder::new(
            "SURFACE-1",
            FeedSource::FirstParty {
                adjudicator_id: "adj-1".to_string(),
                adjudicator_name: "Test".to_string(),
            },
        )
        .resolution(ResolutionValue::Boolean(true))
        .confidence(0.95)
        .build_with_signer(|_data| (vec![1, 2, 3], vec![4, 5, 6]));

        assert_eq!(feed.surface_id, "SURFACE-1");
        assert_eq!(feed.confidence, 0.95);
        assert!(!feed.feed_id.is_empty());
        assert!(feed.is_first_party());
    }

    #[test]
    fn test_effective_confidence() {
        let feed = FeedBuilder::new(
            "SURFACE-1",
            FeedSource::Newswire {
                provider: "Reuters".to_string(),
                article_id: None,
                url: None,
            },
        )
        .confidence(0.8)
        .build_with_signer(|_| (vec![], vec![]));

        // Newswire base is 0.75, * 0.8 = 0.6
        let effective = feed.effective_confidence();
        assert!(effective > 0.5 && effective < 0.7);
    }

    #[test]
    fn test_feed_verification() {
        let mut verification = FeedVerification::new("feed-1".to_string());
        verification.valid_signature = true;
        verification.valid_timestamp = true;
        verification.valid_source = true;
        verification.confidence_check = true;
        verification.finalize();

        assert!(verification.overall_valid);

        // One failure should invalidate
        verification.valid_signature = false;
        verification.finalize();
        assert!(!verification.overall_valid);
    }
}
