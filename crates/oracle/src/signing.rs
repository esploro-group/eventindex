use crate::feeds::{FeedVerification, OracleFeed};
use anyhow::{anyhow, Result};
use ed25519_dalek::{
    Signature, Signer, SigningKey, Verifier, VerifyingKey, PUBLIC_KEY_LENGTH, SECRET_KEY_LENGTH,
    SIGNATURE_LENGTH,
};
use rand::{rand_core::UnwrapErr, rngs::SysRng};
use tracing::{debug, warn};

/// Oracle signer for creating and verifying feed signatures
#[derive(Clone)]
pub struct OracleSigner {
    signing_key: SigningKey,
    verifying_key: VerifyingKey,
}

impl OracleSigner {
    /// Create a new signer with a random key pair from the operating
    /// system's random source.
    ///
    /// Panics if the operating system cannot supply random bytes.
    pub fn new() -> Self {
        let signing_key = SigningKey::generate(&mut UnwrapErr(SysRng));
        let verifying_key = signing_key.verifying_key();

        Self {
            signing_key,
            verifying_key,
        }
    }

    /// Create a signer from an existing secret key
    pub fn from_secret_key(secret_key: &[u8]) -> Result<Self> {
        if secret_key.len() != SECRET_KEY_LENGTH {
            return Err(anyhow!(
                "Invalid secret key length: expected {}, got {}",
                SECRET_KEY_LENGTH,
                secret_key.len()
            ));
        }

        let secret_bytes: [u8; SECRET_KEY_LENGTH] = secret_key
            .try_into()
            .map_err(|_| anyhow!("Failed to convert secret key bytes"))?;

        let signing_key = SigningKey::from_bytes(&secret_bytes);
        let verifying_key = signing_key.verifying_key();

        Ok(Self {
            signing_key,
            verifying_key,
        })
    }

    /// Create a signer from hex-encoded secret key
    pub fn from_hex(hex_key: &str) -> Result<Self> {
        let secret_key = hex::decode(hex_key).map_err(|e| anyhow!("Invalid hex key: {}", e))?;
        Self::from_secret_key(&secret_key)
    }

    /// Get the public key bytes
    pub fn public_key(&self) -> Vec<u8> {
        self.verifying_key.to_bytes().to_vec()
    }

    /// Get the public key as hex string
    pub fn public_key_hex(&self) -> String {
        hex::encode(self.public_key())
    }

    /// Get the secret key bytes (use with caution!)
    pub fn secret_key(&self) -> Vec<u8> {
        self.signing_key.to_bytes().to_vec()
    }

    /// Get the secret key as hex string (use with caution!)
    pub fn secret_key_hex(&self) -> String {
        hex::encode(self.secret_key())
    }

    /// Sign data and return (signature, public_key)
    pub fn sign(&self, data: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let signature = self.signing_key.sign(data);
        (signature.to_bytes().to_vec(), self.public_key())
    }

    /// Create a signing function suitable for FeedBuilder
    pub fn as_signer(&self) -> impl Fn(&[u8]) -> (Vec<u8>, Vec<u8>) + '_ {
        move |data: &[u8]| self.sign(data)
    }
}

impl Default for OracleSigner {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for OracleSigner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OracleSigner")
            .field("public_key", &self.public_key_hex())
            .finish()
    }
}

/// Check that a feed's signature matches the key carried in the feed.
///
/// This is an integrity check only. It does not say who published the feed:
/// anyone can generate a key pair and sign a feed that names any source. To
/// decide whether a feed is trusted, use [`crate::PublisherRegistry::verify`],
/// which checks the signer against the keys registered for the feed's source.
pub fn verify_feed_signature(feed: &OracleFeed) -> Result<bool> {
    if feed.signer_key.len() != PUBLIC_KEY_LENGTH {
        return Ok(false);
    }

    if feed.signature.len() != SIGNATURE_LENGTH {
        return Ok(false);
    }

    let public_bytes: [u8; PUBLIC_KEY_LENGTH] = feed
        .signer_key
        .as_slice()
        .try_into()
        .map_err(|_| anyhow!("Invalid public key length"))?;

    let verifying_key = VerifyingKey::from_bytes(&public_bytes)
        .map_err(|e| anyhow!("Invalid public key: {}", e))?;

    let sig_bytes: [u8; SIGNATURE_LENGTH] = feed
        .signature
        .as_slice()
        .try_into()
        .map_err(|_| anyhow!("Invalid signature length"))?;

    let signature = Signature::from_bytes(&sig_bytes);
    let signable_data = feed.signable_data();

    match verifying_key.verify(&signable_data, &signature) {
        Ok(_) => Ok(true),
        Err(_) => Ok(false),
    }
}

/// Verify a signature with a specific public key
pub fn verify_signature(data: &[u8], signature: &[u8], public_key: &[u8]) -> Result<bool> {
    if public_key.len() != PUBLIC_KEY_LENGTH {
        return Ok(false);
    }

    if signature.len() != SIGNATURE_LENGTH {
        return Ok(false);
    }

    let public_bytes: [u8; PUBLIC_KEY_LENGTH] = public_key
        .try_into()
        .map_err(|_| anyhow!("Invalid public key length"))?;

    let verifying_key = VerifyingKey::from_bytes(&public_bytes)
        .map_err(|e| anyhow!("Invalid public key: {}", e))?;

    let sig_bytes: [u8; SIGNATURE_LENGTH] = signature
        .try_into()
        .map_err(|_| anyhow!("Invalid signature length"))?;

    let sig = Signature::from_bytes(&sig_bytes);

    match verifying_key.verify(data, &sig) {
        Ok(_) => Ok(true),
        Err(_) => Ok(false),
    }
}

/// Feed verification including signature, timestamp, confidence and,
/// when `allowed_keys` is given, the signer allow-list.
///
/// With `allowed_keys = None` the source check passes for any signer, so the
/// result says nothing about trust. [`crate::PublisherRegistry::verify`]
/// calls this with the keys registered for the feed's source and is what
/// [`crate::Oracle::submit_feed`] uses.
pub fn verify_feed(feed: &OracleFeed, allowed_keys: Option<&[Vec<u8>]>) -> FeedVerification {
    let mut verification = FeedVerification::new(feed.feed_id.clone());

    // Verify signature
    match verify_feed_signature(feed) {
        Ok(true) => {
            verification.valid_signature = true;
            debug!(feed_id = %feed.feed_id, "Signature verified");
        }
        Ok(false) => {
            verification.errors.push("Invalid signature".to_string());
            warn!(feed_id = %feed.feed_id, "Invalid signature");
        }
        Err(e) => {
            verification
                .errors
                .push(format!("Signature verification error: {}", e));
            warn!(feed_id = %feed.feed_id, error = %e, "Signature verification error");
        }
    }

    // Check if signer is in allowed keys (if provided)
    if let Some(keys) = allowed_keys {
        if keys.iter().any(|k| k == &feed.signer_key) {
            verification.valid_source = true;
        } else {
            verification
                .errors
                .push("Signer not in allowed keys".to_string());
        }
    } else {
        // No key whitelist, source check passes
        verification.valid_source = true;
    }

    // Verify timestamp is not in the future
    let now = chrono::Utc::now();
    if feed.timestamp <= now {
        verification.valid_timestamp = true;
    } else {
        verification
            .errors
            .push("Timestamp is in the future".to_string());
    }

    // Check confidence is in valid range
    if feed.confidence >= 0.0 && feed.confidence <= 1.0 {
        verification.confidence_check = true;
    } else {
        verification.errors.push(format!(
            "Invalid confidence value: {} (must be 0.0-1.0)",
            feed.confidence
        ));
    }

    verification.finalize();
    verification
}

/// Registry of trusted signer public keys
#[derive(Debug, Clone, Default)]
pub struct SignerRegistry {
    /// Mapping of source ID to allowed public keys
    allowed_keys: std::collections::HashMap<String, Vec<Vec<u8>>>,
    /// Global allowed keys (any source)
    global_keys: Vec<Vec<u8>>,
}

impl SignerRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a trusted key for a specific source
    pub fn add_source_key(&mut self, source_id: &str, public_key: Vec<u8>) {
        self.allowed_keys
            .entry(source_id.to_string())
            .or_default()
            .push(public_key);
    }

    /// Add a globally trusted key
    pub fn add_global_key(&mut self, public_key: Vec<u8>) {
        self.global_keys.push(public_key);
    }

    /// Check if a public key is trusted for a source
    pub fn is_trusted(&self, source_id: &str, public_key: &[u8]) -> bool {
        // Check global keys first
        if self.global_keys.iter().any(|k| k == public_key) {
            return true;
        }

        // Check source-specific keys
        if let Some(keys) = self.allowed_keys.get(source_id) {
            return keys.iter().any(|k| k == public_key);
        }

        false
    }

    /// Get all allowed keys for verification
    pub fn all_allowed_keys(&self) -> Vec<Vec<u8>> {
        let mut keys = self.global_keys.clone();
        for source_keys in self.allowed_keys.values() {
            keys.extend(source_keys.iter().cloned());
        }
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feeds::{FeedBuilder, FeedSource, ResolutionValue};

    #[test]
    fn test_signer_creation() {
        let signer = OracleSigner::new();
        assert_eq!(signer.public_key().len(), PUBLIC_KEY_LENGTH);
        assert_eq!(signer.secret_key().len(), SECRET_KEY_LENGTH);
    }

    #[test]
    fn test_sign_and_verify() {
        let signer = OracleSigner::new();
        let data = b"test data for signing";

        let (signature, public_key) = signer.sign(data);

        assert!(verify_signature(data, &signature, &public_key).unwrap());
    }

    #[test]
    fn test_feed_signature_verification() {
        let signer = OracleSigner::new();

        let feed = FeedBuilder::new(
            "SURFACE-1",
            FeedSource::FirstParty {
                adjudicator_id: "adj-1".to_string(),
                adjudicator_name: "Test Adjudicator".to_string(),
            },
        )
        .resolution(ResolutionValue::Boolean(true))
        .confidence(0.95)
        .build_with_signer(signer.as_signer());

        assert!(verify_feed_signature(&feed).unwrap());
    }

    #[test]
    fn test_full_feed_verification() {
        let signer = OracleSigner::new();

        let feed = FeedBuilder::new(
            "SURFACE-1",
            FeedSource::Newswire {
                provider: "Reuters".to_string(),
                article_id: None,
                url: None,
            },
        )
        .resolution(ResolutionValue::Boolean(true))
        .confidence(0.8)
        .build_with_signer(signer.as_signer());

        let verification = verify_feed(&feed, None);
        assert!(verification.valid_signature);
        assert!(verification.valid_timestamp);
        assert!(verification.valid_source);
        assert!(verification.confidence_check);
        assert!(verification.overall_valid);
    }

    #[test]
    fn test_verification_with_allowed_keys() {
        let signer1 = OracleSigner::new();
        let signer2 = OracleSigner::new();

        let feed = FeedBuilder::new(
            "SURFACE-1",
            FeedSource::FirstParty {
                adjudicator_id: "adj-1".to_string(),
                adjudicator_name: "Test".to_string(),
            },
        )
        .resolution(ResolutionValue::Boolean(true))
        .confidence(0.9)
        .build_with_signer(signer1.as_signer());

        // Verify with correct allowed key
        let allowed = vec![signer1.public_key()];
        let verification = verify_feed(&feed, Some(&allowed));
        assert!(verification.valid_source);
        assert!(verification.overall_valid);

        // Verify with wrong allowed key
        let wrong_allowed = vec![signer2.public_key()];
        let verification = verify_feed(&feed, Some(&wrong_allowed));
        assert!(!verification.valid_source);
        assert!(!verification.overall_valid);
    }

    /// RFC 8032 section 7.1, test 1. Ed25519 is deterministic, so feeds signed
    /// by earlier releases must still verify and match byte for byte.
    #[test]
    fn test_rfc8032_known_answer() {
        let signer = OracleSigner::from_hex(
            "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60",
        )
        .unwrap();
        assert_eq!(
            signer.public_key_hex(),
            "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
        );

        let (signature, public_key) = signer.sign(b"");
        assert_eq!(
            hex::encode(&signature),
            "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
        );
        assert!(verify_signature(b"", &signature, &public_key).unwrap());
    }

    #[test]
    fn test_signer_from_hex() {
        let signer1 = OracleSigner::new();
        let hex_key = signer1.secret_key_hex();

        let signer2 = OracleSigner::from_hex(&hex_key).unwrap();
        assert_eq!(signer1.public_key(), signer2.public_key());
    }

    #[test]
    fn test_invalid_signature() {
        let signer1 = OracleSigner::new();
        let signer2 = OracleSigner::new();

        let data = b"test data";
        let (signature, _) = signer1.sign(data);

        // Verify with wrong public key
        assert!(!verify_signature(data, &signature, &signer2.public_key()).unwrap());

        // Verify with wrong data
        let wrong_data = b"wrong data";
        assert!(!verify_signature(wrong_data, &signature, &signer1.public_key()).unwrap());
    }

    #[test]
    fn test_signer_registry() {
        let mut registry = SignerRegistry::new();
        let signer = OracleSigner::new();

        registry.add_source_key("reuters", signer.public_key());

        assert!(registry.is_trusted("reuters", &signer.public_key()));
        assert!(!registry.is_trusted("ap", &signer.public_key()));

        // Add global key
        let global_signer = OracleSigner::new();
        registry.add_global_key(global_signer.public_key());

        assert!(registry.is_trusted("any_source", &global_signer.public_key()));
    }

    #[test]
    fn test_invalid_confidence_verification() {
        let signer = OracleSigner::new();

        // Create feed with invalid confidence (manually override)
        let mut feed = FeedBuilder::new(
            "SURFACE-1",
            FeedSource::Newswire {
                provider: "test".to_string(),
                article_id: None,
                url: None,
            },
        )
        .confidence(0.5) // Will be clamped
        .build_with_signer(signer.as_signer());

        // Manually set invalid confidence
        feed.confidence = 1.5;

        let verification = verify_feed(&feed, None);
        assert!(!verification.confidence_check);
        assert!(!verification.overall_valid);
    }
}
