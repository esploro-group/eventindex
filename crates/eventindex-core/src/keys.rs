//! Signing keys for the orchestrator and the `eventindex keys` commands.

use anyhow::{anyhow, Result};
use eventindex_shared::{
    FileKeyStore, KeyManager, KeyStore, PublicKeyExport, RotationOutcome, KEY_DOMAINS,
};
use tracing::{info, warn};

use crate::config::CryptoConfig;

/// Environment variable holding a hex seed for deterministic keys (tests and
/// throwaway environments). When set, the keystore is not used.
pub const SEED_ENV: &str = "EVENTINDEX_KEY_DERIVATION_SEED";

/// Where the orchestrator's keys came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeySource {
    Keystore(String),
    SeedFromEnv,
    SeedFromConfig,
}

/// Build the orchestrator's key manager.
///
/// A seed from [`SEED_ENV`] wins, then `[crypto].key_derivation_seed`
/// (deprecated). Otherwise keys are loaded from `[crypto].keystore_path`,
/// and a domain's first key is created and written there before anything is
/// signed with it. Any keystore error stops start-up: there is no fallback to
/// an in-memory key.
pub fn load_key_manager(
    crypto: &CryptoConfig,
    env_seed: Option<String>,
) -> Result<(KeyManager, KeySource)> {
    if let Some(seed_hex) = env_seed.filter(|s| !s.trim().is_empty()) {
        warn!(
            "Using deterministic signing keys from {}; {} is not used",
            SEED_ENV, crypto.keystore_path
        );
        return Ok((from_seed_hex(&seed_hex, SEED_ENV)?, KeySource::SeedFromEnv));
    }
    if let Some(seed_hex) = &crypto.key_derivation_seed {
        warn!(
            "[crypto].key_derivation_seed is deprecated: it keeps the root secret in the \
             configuration file. Remove it to use the keystore at {}, or set {} for tests",
            crypto.keystore_path, SEED_ENV
        );
        return Ok((
            from_seed_hex(seed_hex, "[crypto].key_derivation_seed")?,
            KeySource::SeedFromConfig,
        ));
    }

    let store = open_store(crypto)?;
    let manager = KeyManager::from_keystore(&store)?;
    for domain in KEY_DOMAINS {
        let keypair = manager.get_keypair(domain)?;
        info!(
            domain,
            key_id = %eventindex_shared::key_id(&keypair.verifying_key),
            retired_keys = manager.retired_verifying_keys(domain)?.len(),
            "Loaded signing key"
        );
    }
    Ok((manager, KeySource::Keystore(crypto.keystore_path.clone())))
}

fn from_seed_hex(seed_hex: &str, origin: &str) -> Result<KeyManager> {
    // The decode error is not included: it can quote part of the seed.
    let seed = hex::decode(seed_hex.trim()).map_err(|_| anyhow!("{} is not valid hex", origin))?;
    KeyManager::from_seed(&seed).map_err(|e| anyhow!("{}: {}", origin, e))
}

fn open_store(crypto: &CryptoConfig) -> Result<FileKeyStore> {
    if crypto.keystore_path.trim().is_empty() {
        return Err(anyhow!("[crypto].keystore_path is empty"));
    }
    FileKeyStore::open(&crypto.keystore_path)
        .map_err(|e| anyhow!("[crypto].keystore_path: {:#}", e))
}

/// `eventindex keys rotate --domain <domain>`.
pub fn rotate(crypto: &CryptoConfig, domain: &str) -> Result<RotationOutcome> {
    if !KEY_DOMAINS.contains(&domain) {
        return Err(anyhow!(
            "unknown key domain '{}'; expected one of {}",
            domain,
            KEY_DOMAINS.join(", ")
        ));
    }
    open_store(crypto)?.rotate(domain)
}

/// `eventindex keys export-public`: public keys only, read from the public
/// key files.
pub fn export_public(crypto: &CryptoConfig) -> Result<PublicKeyExport> {
    open_store(crypto)?.export_public()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn crypto(dir: &tempfile::TempDir) -> CryptoConfig {
        let mut crypto = Config::default().crypto;
        crypto.keystore_path = dir.path().join("keys").to_string_lossy().into_owned();
        crypto
    }

    #[test]
    fn keystore_keys_are_reused_across_loads() {
        let dir = tempfile::tempdir().unwrap();
        let crypto = crypto(&dir);
        let (first, source) = load_key_manager(&crypto, None).unwrap();
        assert_eq!(source, KeySource::Keystore(crypto.keystore_path.clone()));
        let (second, _) = load_key_manager(&crypto, None).unwrap();
        for domain in KEY_DOMAINS {
            assert_eq!(
                first.get_keypair(domain).unwrap().public_key_bytes(),
                second.get_keypair(domain).unwrap().public_key_bytes()
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn world_readable_keystore_file_stops_start_up() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let crypto = crypto(&dir);
        load_key_manager(&crypto, None).unwrap();
        let key = dir.path().join("keys/audit.key");
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o644)).unwrap();
        let err = format!("{:#}", load_key_manager(&crypto, None).unwrap_err());
        assert!(err.contains("audit"), "{err}");
        assert!(err.contains("chmod 600"), "{err}");
    }

    #[test]
    fn corrupt_or_missing_key_stops_start_up_instead_of_generating() {
        let dir = tempfile::tempdir().unwrap();
        let crypto = crypto(&dir);
        load_key_manager(&crypto, None).unwrap();
        let key = dir.path().join("keys/oracle.key");
        std::fs::write(&key, "{").unwrap();
        assert!(load_key_manager(&crypto, None).is_err());
        std::fs::remove_file(&key).unwrap();
        assert!(load_key_manager(&crypto, None).is_err());
        assert!(!key.exists(), "no replacement key is written");
    }

    #[test]
    fn env_seed_wins_and_touches_no_keystore() {
        let dir = tempfile::tempdir().unwrap();
        let crypto = crypto(&dir);
        let seed = "00".repeat(128);
        let (manager, source) = load_key_manager(&crypto, Some(seed.clone())).unwrap();
        assert_eq!(source, KeySource::SeedFromEnv);
        let expected = KeyManager::from_seed(&[0u8; 128]).unwrap();
        assert_eq!(
            manager.get_keypair("audit").unwrap().public_key_bytes(),
            expected.get_keypair("audit").unwrap().public_key_bytes()
        );
        assert!(!dir.path().join("keys").exists());

        let err = load_key_manager(&crypto, Some("zz".repeat(128)))
            .unwrap_err()
            .to_string();
        assert!(!err.contains("zz"), "{err}");
    }

    #[test]
    fn config_seed_still_works() {
        let dir = tempfile::tempdir().unwrap();
        let mut crypto = crypto(&dir);
        crypto.key_derivation_seed = Some("11".repeat(128));
        let (_, source) = load_key_manager(&crypto, None).unwrap();
        assert_eq!(source, KeySource::SeedFromConfig);
    }

    #[test]
    fn rotate_and_export_through_config() {
        let dir = tempfile::tempdir().unwrap();
        let crypto = crypto(&dir);
        let (before, _) = load_key_manager(&crypto, None).unwrap();
        assert!(rotate(&crypto, "ledger").is_err());
        let outcome = rotate(&crypto, "audit").unwrap();

        let (after, _) = load_key_manager(&crypto, None).unwrap();
        assert_eq!(
            eventindex_shared::key_id(&after.get_keypair("audit").unwrap().verifying_key),
            outcome.new_key_id
        );
        assert_eq!(
            after.retired_verifying_keys("audit").unwrap(),
            &[before.get_keypair("audit").unwrap().verifying_key]
        );

        let export = export_public(&crypto).unwrap();
        assert_eq!(export.keys.len(), KEY_DOMAINS.len() + 1);
        let json = serde_json::to_string(&export).unwrap();
        for domain in KEY_DOMAINS {
            let secret = hex::encode(after.get_keypair(domain).unwrap().secret_key_bytes());
            assert!(!json.contains(&secret));
        }
    }

    /// An audit ledger written before a rotation still verifies after it,
    /// with the retired key the keystore kept.
    #[cfg(feature = "audit")]
    #[test]
    fn audit_ledger_written_before_rotation_verifies_after_it() {
        use audit::{AuditEventBuilder, AuditEventType, AuditLedger, ChainStatus};

        let dir = tempfile::tempdir().unwrap();
        let crypto = crypto(&dir);
        let ledger_path = dir.path().join("ledger");

        let (before, _) = load_key_manager(&crypto, None).unwrap();
        {
            let ledger = AuditLedger::open(
                &ledger_path,
                before.get_keypair("audit").unwrap().signing_key.clone(),
            )
            .unwrap();
            for actor in ["alice", "bob"] {
                ledger
                    .append(AuditEventBuilder::new(AuditEventType::OrderPlaced).actor(actor))
                    .unwrap();
            }
            ledger.flush().unwrap();
        }

        rotate(&crypto, "audit").unwrap();
        let (after, _) = load_key_manager(&crypto, None).unwrap();
        let audit_key = after.get_keypair("audit").unwrap();
        assert_ne!(
            audit_key.public_key_bytes(),
            before.get_keypair("audit").unwrap().public_key_bytes()
        );

        // Without the retired key the earlier events are untrusted.
        let current_only =
            AuditLedger::verify_path(&ledger_path, &[audit_key.verifying_key], 1).unwrap();
        assert_ne!(current_only.status, ChainStatus::Valid);

        let ledger = AuditLedger::open(&ledger_path, audit_key.signing_key.clone())
            .unwrap()
            .with_trusted_keys(
                after
                    .retired_verifying_keys("audit")
                    .unwrap()
                    .iter()
                    .copied(),
            );
        ledger
            .append(AuditEventBuilder::new(AuditEventType::OrderPlaced).actor("carol"))
            .unwrap();
        let result = ledger.verify_chain(1).unwrap();
        assert_eq!(result.status, ChainStatus::Valid, "{:?}", result.errors);
        assert_eq!(result.verified_count, 3);
    }
}
