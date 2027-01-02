use anyhow::{anyhow, Result};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use rand::{rand_core::UnwrapErr, rngs::SysRng};
use serde::{Deserialize, Serialize};

/// Ed25519 key management for audit and attestation
#[derive(Debug, Clone)]
pub struct EventIndexKeypair {
    pub signing_key: SigningKey,
    pub verifying_key: VerifyingKey,
    pub domain: String,
}

impl EventIndexKeypair {
    /// Generate a new keypair for a specific domain (e.g., "market", "oracle", "audit")
    /// from the operating system's random source.
    ///
    /// Panics if the operating system cannot supply random bytes.
    pub fn new(domain: &str) -> Self {
        let signing_key = SigningKey::generate(&mut UnwrapErr(SysRng));
        let verifying_key = signing_key.verifying_key();

        Self {
            signing_key,
            verifying_key,
            domain: domain.to_string(),
        }
    }

    /// Create keypair from existing secret key bytes
    pub fn from_secret_bytes(domain: &str, secret_bytes: &[u8]) -> Result<Self> {
        if secret_bytes.len() != 32 {
            return Err(anyhow!("Invalid secret key length"));
        }

        let mut key_bytes = [0u8; 32];
        key_bytes.copy_from_slice(secret_bytes);
        let signing_key = SigningKey::from_bytes(&key_bytes);
        let verifying_key = signing_key.verifying_key();

        Ok(Self {
            signing_key,
            verifying_key,
            domain: domain.to_string(),
        })
    }

    /// Sign data and return signature
    pub fn sign(&self, data: &[u8]) -> Signature {
        self.signing_key.sign(data)
    }

    /// Get public key bytes
    pub fn public_key_bytes(&self) -> [u8; 32] {
        self.verifying_key.to_bytes()
    }

    /// Get secret key bytes (use carefully!)
    pub fn secret_key_bytes(&self) -> [u8; 32] {
        self.signing_key.to_bytes()
    }

    /// Verify signature against this keypair's public key
    pub fn verify(&self, data: &[u8], signature: &Signature) -> Result<()> {
        self.verifying_key
            .verify(data, signature)
            .map_err(|e| anyhow!("Signature verification failed: {}", e))
    }
}

/// Verify signature with public key bytes
pub fn verify_signature(
    data: &[u8],
    signature_bytes: &[u8],
    public_key_bytes: &[u8],
) -> Result<()> {
    if signature_bytes.len() != 64 {
        return Err(anyhow!("Invalid signature length"));
    }

    if public_key_bytes.len() != 32 {
        return Err(anyhow!("Invalid public key length"));
    }

    let mut pk_bytes = [0u8; 32];
    pk_bytes.copy_from_slice(public_key_bytes);
    let verifying_key =
        VerifyingKey::from_bytes(&pk_bytes).map_err(|e| anyhow!("Invalid public key: {}", e))?;

    let mut sig_bytes = [0u8; 64];
    sig_bytes.copy_from_slice(signature_bytes);
    let signature = Signature::from_bytes(&sig_bytes);

    verifying_key
        .verify(data, &signature)
        .map_err(|e| anyhow!("Signature verification failed: {}", e))
}

/// Signed data structure: changes to `data` are detectable by anyone who
/// holds and trusts `public_key`
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignedData<T> {
    pub data: T,
    pub signature: Vec<u8>,
    pub public_key: Vec<u8>,
    pub domain: String,
    pub signed_at: chrono::DateTime<chrono::Utc>,
}

impl<T> SignedData<T>
where
    T: Serialize,
{
    /// Create signed data
    pub fn new(data: T, keypair: &EventIndexKeypair) -> Result<Self> {
        let serialized = bincode::serialize(&data)?;
        let signature = keypair.sign(&serialized);

        Ok(Self {
            data,
            signature: signature.to_bytes().to_vec(),
            public_key: keypair.public_key_bytes().to_vec(),
            domain: keypair.domain.clone(),
            signed_at: chrono::Utc::now(),
        })
    }

    /// Verify the signature of this signed data
    pub fn verify(&self) -> Result<()> {
        let serialized = bincode::serialize(&self.data)?;
        verify_signature(&serialized, &self.signature, &self.public_key)
    }
}

/// Key derivation for deterministic key generation
pub fn derive_keypair_from_seed(domain: &str, seed: &[u8]) -> Result<EventIndexKeypair> {
    if seed.len() < 32 {
        return Err(anyhow!("Seed must be at least 32 bytes"));
    }

    // Use first 32 bytes as secret key
    let secret_bytes = &seed[..32];
    EventIndexKeypair::from_secret_bytes(domain, secret_bytes)
}

/// Key management for different domains
///
/// Each domain has one signing key and, when loaded from a
/// [`KeyStore`](crate::keystore::KeyStore), the verify-only public keys it
/// replaced.
#[derive(Debug, Clone)]
pub struct KeyManager {
    market_keypair: EventIndexKeypair,
    oracle_keypair: EventIndexKeypair,
    audit_keypair: EventIndexKeypair,
    compliance_keypair: EventIndexKeypair,
    retired: std::collections::HashMap<String, Vec<VerifyingKey>>,
}

impl KeyManager {
    /// Create new key manager with random keys
    pub fn new() -> Self {
        Self {
            market_keypair: EventIndexKeypair::new("market"),
            oracle_keypair: EventIndexKeypair::new("oracle"),
            audit_keypair: EventIndexKeypair::new("audit"),
            compliance_keypair: EventIndexKeypair::new("compliance"),
            retired: Default::default(),
        }
    }

    /// Load (or, for a domain with no keys yet, create and persist) the
    /// keys of every domain in [`KEY_DOMAINS`](crate::keystore::KEY_DOMAINS).
    pub fn from_keystore(store: &dyn crate::keystore::KeyStore) -> Result<Self> {
        let load = |domain: &str| -> Result<(EventIndexKeypair, Vec<VerifyingKey>)> {
            let keys = store
                .load_or_create(domain)
                .map_err(|e| anyhow!("loading '{}' signing key: {:#}", domain, e))?;
            let retired = keys.retired_verifying_keys()?;
            Ok((keys.current, retired))
        };
        let (market_keypair, market_retired) = load("market")?;
        let (oracle_keypair, oracle_retired) = load("oracle")?;
        let (audit_keypair, audit_retired) = load("audit")?;
        let (compliance_keypair, compliance_retired) = load("compliance")?;
        let retired = [
            ("market", market_retired),
            ("oracle", oracle_retired),
            ("audit", audit_retired),
            ("compliance", compliance_retired),
        ]
        .into_iter()
        .map(|(domain, keys)| (domain.to_string(), keys))
        .collect();
        Ok(Self {
            market_keypair,
            oracle_keypair,
            audit_keypair,
            compliance_keypair,
            retired,
        })
    }

    /// Create key manager from seed (for deterministic deployment)
    pub fn from_seed(seed: &[u8]) -> Result<Self> {
        if seed.len() < 128 {
            return Err(anyhow!("Seed must be at least 128 bytes for all domains"));
        }

        Ok(Self {
            market_keypair: derive_keypair_from_seed("market", &seed[0..32])?,
            oracle_keypair: derive_keypair_from_seed("oracle", &seed[32..64])?,
            audit_keypair: derive_keypair_from_seed("audit", &seed[64..96])?,
            compliance_keypair: derive_keypair_from_seed("compliance", &seed[96..128])?,
            retired: Default::default(),
        })
    }

    /// Get keypair for specific domain
    pub fn get_keypair(&self, domain: &str) -> Result<&EventIndexKeypair> {
        match domain {
            "market" => Ok(&self.market_keypair),
            "oracle" => Ok(&self.oracle_keypair),
            "audit" => Ok(&self.audit_keypair),
            "compliance" => Ok(&self.compliance_keypair),
            _ => Err(anyhow!("Unknown domain: {}", domain)),
        }
    }

    /// Sign data with domain-specific key
    pub fn sign(&self, domain: &str, data: &[u8]) -> Result<Signature> {
        let keypair = self.get_keypair(domain)?;
        Ok(keypair.sign(data))
    }

    /// Public keys the domain used before its current key, oldest first.
    /// They verify earlier signatures but never sign.
    pub fn retired_verifying_keys(&self, domain: &str) -> Result<&[VerifyingKey]> {
        self.get_keypair(domain)?;
        Ok(self.retired.get(domain).map(Vec::as_slice).unwrap_or(&[]))
    }

    /// The current public key and the retired ones: the keys whose
    /// signatures are accepted for this domain.
    pub fn trusted_verifying_keys(&self, domain: &str) -> Result<Vec<VerifyingKey>> {
        let mut keys = vec![self.get_keypair(domain)?.verifying_key];
        keys.extend_from_slice(self.retired_verifying_keys(domain)?);
        Ok(keys)
    }

    /// Verify a signature against the domain's current key or, for records
    /// signed before a rotation, one of its retired keys.
    pub fn verify(&self, domain: &str, data: &[u8], signature: &Signature) -> Result<()> {
        let keypair = self.get_keypair(domain)?;
        if keypair.verify(data, signature).is_ok() {
            return Ok(());
        }
        for key in self.retired_verifying_keys(domain)? {
            if key.verify(data, signature).is_ok() {
                return Ok(());
            }
        }
        Err(anyhow!(
            "Signature verification failed for domain {}",
            domain
        ))
    }
}

impl Default for KeyManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_keypair_generation() {
        let keypair = EventIndexKeypair::new("test");
        assert_eq!(keypair.domain, "test");

        let data = b"test data";
        let signature = keypair.sign(data);
        assert!(keypair.verify(data, &signature).is_ok());
    }

    #[test]
    fn test_signed_data() {
        let keypair = EventIndexKeypair::new("test");
        let data = "test payload".to_string();

        let signed = SignedData::new(data, &keypair).unwrap();
        assert!(signed.verify().is_ok());
    }

    #[test]
    fn test_key_manager() {
        let key_manager = KeyManager::new();
        let data = b"test data";

        let signature = key_manager.sign("market", data).unwrap();
        assert!(key_manager.verify("market", data, &signature).is_ok());

        // Should fail with wrong domain
        assert!(key_manager.verify("oracle", data, &signature).is_err());
    }

    /// RFC 8032 section 7.1, test 1. Ed25519 is deterministic, so keys and
    /// signatures stored by earlier releases must still match byte for byte.
    #[test]
    fn test_rfc8032_known_answer() {
        let secret =
            hex::decode("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60")
                .unwrap();
        let keypair = EventIndexKeypair::from_secret_bytes("test", &secret).unwrap();
        assert_eq!(
            hex::encode(keypair.public_key_bytes()),
            "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
        );

        let signature = keypair.sign(b"");
        assert_eq!(
            hex::encode(signature.to_bytes()),
            "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
        );
        assert!(verify_signature(b"", &signature.to_bytes(), &keypair.public_key_bytes()).is_ok());
    }

    #[test]
    fn test_random_keys_differ() {
        let a = EventIndexKeypair::new("test");
        let b = EventIndexKeypair::new("test");
        assert_ne!(a.secret_key_bytes(), b.secret_key_bytes());
    }

    #[test]
    fn test_key_manager_from_keystore_reuses_keys_and_verifies_after_rotation() {
        use crate::keystore::{FileKeyStore, KeyStore};
        let dir = tempfile::tempdir().unwrap();
        let store = FileKeyStore::open(dir.path()).unwrap();

        let first = KeyManager::from_keystore(&store).unwrap();
        let again = KeyManager::from_keystore(&store).unwrap();
        for domain in crate::keystore::KEY_DOMAINS {
            assert_eq!(
                first.get_keypair(domain).unwrap().secret_key_bytes(),
                again.get_keypair(domain).unwrap().secret_key_bytes()
            );
        }
        let signature = first.sign("audit", b"before").unwrap();

        store.rotate("audit").unwrap();
        let rotated = KeyManager::from_keystore(&store).unwrap();
        assert_ne!(
            rotated.get_keypair("audit").unwrap().public_key_bytes(),
            first.get_keypair("audit").unwrap().public_key_bytes()
        );
        assert_eq!(
            rotated.retired_verifying_keys("audit").unwrap(),
            &[first.get_keypair("audit").unwrap().verifying_key]
        );
        assert_eq!(rotated.trusted_verifying_keys("audit").unwrap().len(), 2);
        rotated.verify("audit", b"before", &signature).unwrap();
        assert!(rotated.verify("audit", b"changed", &signature).is_err());
        // Retired keys are per domain.
        assert!(rotated.verify("oracle", b"before", &signature).is_err());
        // Other domains are untouched.
        assert_eq!(
            rotated.get_keypair("oracle").unwrap().public_key_bytes(),
            first.get_keypair("oracle").unwrap().public_key_bytes()
        );
    }

    #[test]
    fn test_deterministic_keys() {
        let seed = [0u8; 128];
        let km1 = KeyManager::from_seed(&seed).unwrap();
        let km2 = KeyManager::from_seed(&seed).unwrap();

        // Should generate same keys from same seed
        assert_eq!(
            km1.market_keypair.public_key_bytes(),
            km2.market_keypair.public_key_bytes()
        );
    }
}
