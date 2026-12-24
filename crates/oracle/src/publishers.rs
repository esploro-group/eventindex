//! Registered publisher keys and feed admission.
//!
//! A feed only counts towards a resolution once its signature has been
//! checked against a public key that an operator registered for the feed's
//! source. Checking a signature against the key carried inside the feed
//! proves integrity, not origin: anyone can generate a key pair and sign a
//! feed that names any source. [`PublisherRegistry::verify`] is the trust
//! check, and [`VerifiedFeed`] is the only type the aggregator accepts, so
//! the check cannot be skipped.

use crate::feeds::OracleFeed;
use crate::signing::verify_feed;
use ed25519_dalek::{PUBLIC_KEY_LENGTH, SIGNATURE_LENGTH};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;

/// What a registered publisher key may sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PublisherRole {
    /// An ordinary data source (newswire, government API, automated feed).
    /// Its feeds are aggregated with the others but cannot override them.
    Standard,
    /// A first-party adjudicator. Only keys with this role may sign feeds
    /// whose source is `FeedSource::FirstParty`, which settle a surface on
    /// their own (`AggregationMethod::FirstPartyOverride`).
    FirstPartyAdjudicator,
}

/// A public key registered for one source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublisherKey {
    pub public_key: Vec<u8>,
    pub role: PublisherRole,
}

/// Registry of trusted publisher keys, keyed by source id
/// (`FeedSource::primary_id()`).
///
/// An empty registry trusts nobody: every feed is rejected.
#[derive(Debug, Clone, Default)]
pub struct PublisherRegistry {
    keys: HashMap<String, Vec<PublisherKey>>,
}

impl PublisherRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register an Ed25519 public key for a source.
    pub fn register(
        &mut self,
        source_id: impl Into<String>,
        public_key: Vec<u8>,
        role: PublisherRole,
    ) -> Result<(), PublisherKeyError> {
        if public_key.len() != PUBLIC_KEY_LENGTH {
            return Err(PublisherKeyError::BadLength(public_key.len()));
        }
        let entry = self.keys.entry(source_id.into()).or_default();
        if let Some(existing) = entry.iter_mut().find(|k| k.public_key == public_key) {
            existing.role = role;
        } else {
            entry.push(PublisherKey { public_key, role });
        }
        Ok(())
    }

    /// Register a hex-encoded Ed25519 public key for a source.
    pub fn register_hex(
        &mut self,
        source_id: impl Into<String>,
        public_key_hex: &str,
        role: PublisherRole,
    ) -> Result<(), PublisherKeyError> {
        let bytes = hex::decode(public_key_hex.trim())
            .map_err(|e| PublisherKeyError::BadHex(e.to_string()))?;
        self.register(source_id, bytes, role)
    }

    /// Keys registered for a source.
    pub fn keys_for(&self, source_id: &str) -> &[PublisherKey] {
        self.keys.get(source_id).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Whether any key is registered.
    pub fn is_empty(&self) -> bool {
        self.keys.values().all(Vec::is_empty)
    }

    /// Number of registered sources.
    pub fn source_count(&self) -> usize {
        self.keys.values().filter(|k| !k.is_empty()).count()
    }

    /// Check a feed against the registered keys for its source.
    ///
    /// The feed is accepted only if it carries an Ed25519 signature, its
    /// source has registered keys, its signer key is one of them, a
    /// `FeedSource::FirstParty` feed is signed by a key registered as a
    /// first-party adjudicator, and the signature, timestamp and confidence
    /// pass [`verify_feed`] with the source's keys as the allow-list.
    pub fn verify(&self, feed: OracleFeed) -> Result<VerifiedFeed, FeedRejection> {
        let source_id = feed.source.primary_id();

        if feed.signature.is_empty() || feed.signer_key.is_empty() {
            return Err(FeedRejection::Unsigned { source_id });
        }
        if feed.signature.len() != SIGNATURE_LENGTH || feed.signer_key.len() != PUBLIC_KEY_LENGTH {
            return Err(FeedRejection::MalformedSignature { source_id });
        }

        let registered = self.keys_for(&source_id);
        if registered.is_empty() {
            return Err(FeedRejection::UnknownSource { source_id });
        }

        let Some(key) = registered.iter().find(|k| k.public_key == feed.signer_key) else {
            return Err(FeedRejection::KeyNotRegistered { source_id });
        };

        if feed.is_first_party() && key.role != PublisherRole::FirstPartyAdjudicator {
            return Err(FeedRejection::FirstPartyNotAuthorized { source_id });
        }

        let allowed: Vec<Vec<u8>> = registered.iter().map(|k| k.public_key.clone()).collect();
        let verification = verify_feed(&feed, Some(&allowed));
        if !verification.valid_signature {
            return Err(FeedRejection::InvalidSignature { source_id });
        }
        if !verification.overall_valid {
            return Err(FeedRejection::InvalidFeed {
                source_id,
                errors: verification.errors,
            });
        }

        Ok(VerifiedFeed {
            feed,
            role: key.role,
        })
    }
}

/// Error registering a publisher key.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PublisherKeyError {
    #[error("publisher key must be {PUBLIC_KEY_LENGTH} bytes, got {0}")]
    BadLength(usize),
    #[error("publisher key is not valid hex: {0}")]
    BadHex(String),
}

/// Why a feed was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FeedRejection {
    #[error("feed from source '{source_id}' is not signed")]
    Unsigned { source_id: String },
    #[error("feed from source '{source_id}' has a malformed signature or signer key")]
    MalformedSignature { source_id: String },
    #[error("source '{source_id}' has no registered publisher keys")]
    UnknownSource { source_id: String },
    #[error("signer key is not registered for source '{source_id}'")]
    KeyNotRegistered { source_id: String },
    #[error("feed claims to be first-party, but its key is not registered as a first-party adjudicator for '{source_id}'")]
    FirstPartyNotAuthorized { source_id: String },
    #[error("signature does not verify for source '{source_id}'")]
    InvalidSignature { source_id: String },
    #[error("feed from source '{source_id}' failed verification: {}", errors.join("; "))]
    InvalidFeed {
        source_id: String,
        errors: Vec<String>,
    },
}

impl FeedRejection {
    /// Short, stable reason code for counting rejections.
    pub fn reason(&self) -> &'static str {
        match self {
            FeedRejection::Unsigned { .. } => "unsigned",
            FeedRejection::MalformedSignature { .. } => "malformed_signature",
            FeedRejection::UnknownSource { .. } => "unknown_source",
            FeedRejection::KeyNotRegistered { .. } => "key_not_registered",
            FeedRejection::FirstPartyNotAuthorized { .. } => "first_party_not_authorized",
            FeedRejection::InvalidSignature { .. } => "invalid_signature",
            FeedRejection::InvalidFeed { .. } => "invalid_feed",
        }
    }

    /// Source id the feed named.
    pub fn source_id(&self) -> &str {
        match self {
            FeedRejection::Unsigned { source_id }
            | FeedRejection::MalformedSignature { source_id }
            | FeedRejection::UnknownSource { source_id }
            | FeedRejection::KeyNotRegistered { source_id }
            | FeedRejection::FirstPartyNotAuthorized { source_id }
            | FeedRejection::InvalidSignature { source_id }
            | FeedRejection::InvalidFeed { source_id, .. } => source_id,
        }
    }
}

/// A feed whose signature was checked against a registered publisher key.
///
/// Only [`PublisherRegistry::verify`] creates one.
#[derive(Clone)]
pub struct VerifiedFeed {
    feed: OracleFeed,
    role: PublisherRole,
}

impl VerifiedFeed {
    /// The verified feed.
    pub fn feed(&self) -> &OracleFeed {
        &self.feed
    }

    /// Role of the registered key that signed it.
    pub fn role(&self) -> PublisherRole {
        self.role
    }

    /// Take the feed out.
    pub fn into_inner(self) -> OracleFeed {
        self.feed
    }
}

impl fmt::Debug for VerifiedFeed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VerifiedFeed")
            .field("feed_id", &self.feed.feed_id)
            .field("source_id", &self.feed.source.primary_id())
            .field("role", &self.role)
            .finish()
    }
}

/// A rejected feed, kept for operators.
#[derive(Debug, Clone)]
pub struct RejectedFeed {
    pub feed_id: String,
    pub surface_id: String,
    pub rejection: FeedRejection,
    pub rejected_at: chrono::DateTime<chrono::Utc>,
}

/// Counts of rejected feeds by reason, plus the most recent rejections.
#[derive(Debug, Clone, Default)]
pub struct FeedRejectionLog {
    total: u64,
    by_reason: BTreeMap<&'static str, u64>,
    recent: VecDeque<RejectedFeed>,
}

impl FeedRejectionLog {
    /// How many recent rejections are kept.
    pub const RECENT_CAPACITY: usize = 100;

    pub fn record(&mut self, feed: &OracleFeed, rejection: FeedRejection) {
        self.total += 1;
        *self.by_reason.entry(rejection.reason()).or_default() += 1;
        if self.recent.len() == Self::RECENT_CAPACITY {
            self.recent.pop_front();
        }
        self.recent.push_back(RejectedFeed {
            feed_id: feed.feed_id.clone(),
            surface_id: feed.surface_id.clone(),
            rejection,
            rejected_at: chrono::Utc::now(),
        });
    }

    /// Total feeds rejected.
    pub fn total(&self) -> u64 {
        self.total
    }

    /// Rejected feeds per reason code (see [`FeedRejection::reason`]).
    pub fn by_reason(&self) -> &BTreeMap<&'static str, u64> {
        &self.by_reason
    }

    /// Most recent rejections, oldest first.
    pub fn recent(&self) -> impl Iterator<Item = &RejectedFeed> {
        self.recent.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feeds::{FeedBuilder, FeedSource, ResolutionValue};
    use crate::signing::OracleSigner;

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

    fn feed(source: FeedSource, signer: &OracleSigner) -> OracleFeed {
        FeedBuilder::new("SURFACE-1", source)
            .resolution(ResolutionValue::Boolean(true))
            .confidence(0.9)
            .build_with_signer(signer.as_signer())
    }

    #[test]
    fn empty_registry_rejects_everything() {
        let registry = PublisherRegistry::new();
        let signer = OracleSigner::new();
        let err = registry
            .verify(feed(newswire("reuters"), &signer))
            .unwrap_err();
        assert_eq!(err.reason(), "unknown_source");
    }

    #[test]
    fn registered_key_is_accepted() {
        let signer = OracleSigner::new();
        let mut registry = PublisherRegistry::new();
        registry
            .register("reuters", signer.public_key(), PublisherRole::Standard)
            .unwrap();
        let verified = registry.verify(feed(newswire("reuters"), &signer)).unwrap();
        assert_eq!(verified.role(), PublisherRole::Standard);
    }

    #[test]
    fn unsigned_feed_is_rejected() {
        let signer = OracleSigner::new();
        let mut registry = PublisherRegistry::new();
        registry
            .register("reuters", signer.public_key(), PublisherRole::Standard)
            .unwrap();
        let unsigned = FeedBuilder::new("SURFACE-1", newswire("reuters"))
            .resolution(ResolutionValue::Boolean(true))
            .build_with_signer(|_| (vec![], vec![]));
        assert_eq!(
            registry.verify(unsigned).unwrap_err(),
            FeedRejection::Unsigned {
                source_id: "reuters".into()
            }
        );
    }

    #[test]
    fn self_signed_feed_with_unregistered_key_is_rejected() {
        let registered = OracleSigner::new();
        let attacker = OracleSigner::new();
        let mut registry = PublisherRegistry::new();
        registry
            .register("reuters", registered.public_key(), PublisherRole::Standard)
            .unwrap();
        let forged = feed(newswire("reuters"), &attacker);
        // The signature is internally consistent ...
        assert!(crate::signing::verify_feed_signature(&forged).unwrap());
        // ... but the key is not registered, so it does not count.
        assert_eq!(
            registry.verify(forged).unwrap_err().reason(),
            "key_not_registered"
        );
    }

    #[test]
    fn key_registered_for_other_source_is_rejected() {
        let signer = OracleSigner::new();
        let mut registry = PublisherRegistry::new();
        registry
            .register("reuters", signer.public_key(), PublisherRole::Standard)
            .unwrap();
        registry
            .register(
                "ap",
                OracleSigner::new().public_key(),
                PublisherRole::Standard,
            )
            .unwrap();
        assert_eq!(
            registry.verify(feed(newswire("ap"), &signer)).unwrap_err(),
            FeedRejection::KeyNotRegistered {
                source_id: "ap".into()
            }
        );
    }

    #[test]
    fn first_party_requires_adjudicator_role() {
        let signer = OracleSigner::new();
        let mut registry = PublisherRegistry::new();
        registry
            .register("adj-1", signer.public_key(), PublisherRole::Standard)
            .unwrap();
        assert_eq!(
            registry
                .verify(feed(first_party("adj-1"), &signer))
                .unwrap_err(),
            FeedRejection::FirstPartyNotAuthorized {
                source_id: "adj-1".into()
            }
        );

        registry
            .register(
                "adj-1",
                signer.public_key(),
                PublisherRole::FirstPartyAdjudicator,
            )
            .unwrap();
        let verified = registry
            .verify(feed(first_party("adj-1"), &signer))
            .unwrap();
        assert_eq!(verified.role(), PublisherRole::FirstPartyAdjudicator);
    }

    #[test]
    fn tampered_feed_is_rejected() {
        let signer = OracleSigner::new();
        let mut registry = PublisherRegistry::new();
        registry
            .register("reuters", signer.public_key(), PublisherRole::Standard)
            .unwrap();
        let mut tampered = feed(newswire("reuters"), &signer);
        tampered.value = serde_json::json!(false);
        assert_eq!(
            registry.verify(tampered).unwrap_err().reason(),
            "invalid_signature"
        );
    }

    #[test]
    fn register_rejects_bad_keys() {
        let mut registry = PublisherRegistry::new();
        assert!(registry
            .register("x", vec![1, 2, 3], PublisherRole::Standard)
            .is_err());
        assert!(registry
            .register_hex("x", "not-hex", PublisherRole::Standard)
            .is_err());
        let signer = OracleSigner::new();
        registry
            .register_hex("x", &signer.public_key_hex(), PublisherRole::Standard)
            .unwrap();
        assert_eq!(registry.keys_for("x").len(), 1);
    }

    #[test]
    fn rejection_log_counts_by_reason() {
        let mut log = FeedRejectionLog::default();
        let signer = OracleSigner::new();
        let f = feed(newswire("reuters"), &signer);
        log.record(
            &f,
            FeedRejection::Unsigned {
                source_id: "reuters".into(),
            },
        );
        log.record(
            &f,
            FeedRejection::UnknownSource {
                source_id: "reuters".into(),
            },
        );
        log.record(
            &f,
            FeedRejection::Unsigned {
                source_id: "reuters".into(),
            },
        );
        assert_eq!(log.total(), 3);
        assert_eq!(log.by_reason().get("unsigned"), Some(&2));
        assert_eq!(log.recent().count(), 3);
    }
}
