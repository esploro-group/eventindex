//! Persistent Ed25519 signing keys.
//!
//! A [`KeyStore`] holds one signing key per domain (`market`, `oracle`,
//! `audit`, `compliance`) plus the public keys that domain has used before,
//! so records signed before a rotation still verify after it.
//! [`FileKeyStore`] keeps them in a directory:
//!
//! - `<domain>.key`: the current signing key. Written with mode `0600`; on
//!   Unix it is refused if the group or others can read or write it.
//! - `<domain>.public.json`: every public key the domain has had, oldest
//!   first, the last one current. Retired keys carry the time they were
//!   retired, the key id of their successor and a signature, made with the
//!   retired key, over the rotation (see [`rotation_message`]).
//!
//! Public keys are read from the `.public.json` files only, so
//! [`KeyStore::public_keys`] works without access to any private key.
//!
//! The trait leaves room for other backends (PKCS#11, a cloud KMS) that
//! return the same [`DomainKeys`] and [`PublicKeyRecord`]s.

use crate::crypto::{verify_signature, EventIndexKeypair};
use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, SecondsFormat, SubsecRound, Utc};
use ed25519_dalek::VerifyingKey;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The domains the orchestrator signs for.
pub const KEY_DOMAINS: [&str; 4] = ["market", "oracle", "audit", "compliance"];

/// Format tag of a `<domain>.key` file.
pub const SIGNING_KEY_FORMAT: &str = "eventindex-signing-key/v1";
/// Format tag of a `<domain>.public.json` file.
pub const PUBLIC_KEYS_FORMAT: &str = "eventindex-public-keys/v1";
/// Format tag of the document written by `eventindex keys export-public`.
pub const PUBLIC_KEY_EXPORT_FORMAT: &str = "eventindex-public-key-export/v1";

const ROTATION_CONTEXT: &[u8] = b"eventindex-key-rotation-v1";

/// Key id: hex of the first 8 bytes of SHA-256 over the 32-byte public key.
pub fn key_id(verifying_key: &VerifyingKey) -> String {
    let digest = Sha256::digest(verifying_key.to_bytes());
    hex::encode(&digest[..8])
}

/// The bytes a retiring key signs to name its successor: a context string,
/// then the domain, the old and new public keys and the rotation time
/// (RFC 3339, UTC, seconds), separated by NUL bytes.
pub fn rotation_message(
    domain: &str,
    old_key: &VerifyingKey,
    new_key: &VerifyingKey,
    rotated_at: &DateTime<Utc>,
) -> Vec<u8> {
    let mut message = Vec::with_capacity(160);
    message.extend_from_slice(ROTATION_CONTEXT);
    message.push(0);
    message.extend_from_slice(domain.as_bytes());
    message.push(0);
    message.extend_from_slice(&old_key.to_bytes());
    message.extend_from_slice(&new_key.to_bytes());
    message.push(0);
    message.extend_from_slice(
        rotated_at
            .to_rfc3339_opts(SecondsFormat::Secs, true)
            .as_bytes(),
    );
    message
}

/// Whether a public key may still sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyStatus {
    /// Signs new records.
    Current,
    /// Verify-only: kept so records signed before a rotation still verify.
    Retired,
}

/// A public key and its history. Holds no private key material.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicKeyRecord {
    pub domain: String,
    pub key_id: String,
    /// Hex-encoded 32-byte Ed25519 public key.
    pub public_key: String,
    pub status: KeyStatus,
    pub created_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retired_at: Option<DateTime<Utc>>,
    /// Key id of the key that replaced this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotated_to: Option<String>,
    /// Hex-encoded signature by this key over [`rotation_message`] for the
    /// rotation to `rotated_to`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation_signature: Option<String>,
}

impl PublicKeyRecord {
    fn current(domain: &str, verifying_key: &VerifyingKey, created_at: DateTime<Utc>) -> Self {
        Self {
            domain: domain.to_string(),
            key_id: key_id(verifying_key),
            public_key: hex::encode(verifying_key.to_bytes()),
            status: KeyStatus::Current,
            created_at,
            retired_at: None,
            rotated_to: None,
            rotation_signature: None,
        }
    }

    /// Decode the public key.
    pub fn verifying_key(&self) -> Result<VerifyingKey> {
        let bytes: [u8; 32] = hex::decode(&self.public_key)
            .ok()
            .and_then(|b| b.try_into().ok())
            .ok_or_else(|| anyhow!("public key {} is not 32 bytes of hex", self.key_id))?;
        VerifyingKey::from_bytes(&bytes)
            .map_err(|e| anyhow!("public key {} is invalid: {}", self.key_id, e))
    }

    /// Check that this retired key signed the rotation to `successor`.
    pub fn verify_rotation(&self, successor: &PublicKeyRecord) -> Result<()> {
        let (Some(rotated_at), Some(rotated_to), Some(signature)) = (
            self.retired_at.as_ref(),
            self.rotated_to.as_deref(),
            self.rotation_signature.as_deref(),
        ) else {
            return Err(anyhow!("key {} has no rotation record", self.key_id));
        };
        if rotated_to != successor.key_id || self.domain != successor.domain {
            return Err(anyhow!(
                "key {} was rotated to {}, not {}",
                self.key_id,
                rotated_to,
                successor.key_id
            ));
        }
        let old_key = self.verifying_key()?;
        let new_key = successor.verifying_key()?;
        let signature = hex::decode(signature)
            .map_err(|_| anyhow!("rotation signature of key {} is not hex", self.key_id))?;
        verify_signature(
            &rotation_message(&self.domain, &old_key, &new_key, rotated_at),
            &signature,
            &old_key.to_bytes(),
        )
        .map_err(|e| anyhow!("rotation from key {}: {}", self.key_id, e))
    }
}

/// The keys of one domain: the signing key and the public keys it replaced.
#[derive(Debug, Clone)]
pub struct DomainKeys {
    /// Signs new records. Its `Debug` output does not include the secret.
    pub current: EventIndexKeypair,
    pub current_record: PublicKeyRecord,
    /// Verify-only keys, oldest first.
    pub retired: Vec<PublicKeyRecord>,
}

impl DomainKeys {
    /// The retired public keys, oldest first.
    pub fn retired_verifying_keys(&self) -> Result<Vec<VerifyingKey>> {
        self.retired
            .iter()
            .map(PublicKeyRecord::verifying_key)
            .collect()
    }
}

/// What a rotation changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RotationOutcome {
    pub domain: String,
    pub old_key_id: String,
    pub new_key_id: String,
    pub rotated_at: DateTime<Utc>,
}

/// Public keys of every domain, for auditors and publisher registries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicKeyExport {
    pub format: String,
    pub exported_at: DateTime<Utc>,
    pub keys: Vec<PublicKeyRecord>,
}

/// A store of per-domain signing keys.
pub trait KeyStore: Send + Sync {
    /// Load the domain's keys, creating and persisting a first key if the
    /// domain has none. Fails, rather than creating a key, if the domain has
    /// published public keys but its signing key is missing or unreadable.
    fn load_or_create(&self, domain: &str) -> Result<DomainKeys>;

    /// Replace the domain's signing key. The new key is persisted before
    /// this returns; the old public key stays available, verify-only.
    fn rotate(&self, domain: &str) -> Result<RotationOutcome>;

    /// Every current and retired public key, without reading private keys.
    fn public_keys(&self) -> Result<Vec<PublicKeyRecord>>;

    /// [`KeyStore::public_keys`] wrapped for export.
    fn export_public(&self) -> Result<PublicKeyExport> {
        Ok(PublicKeyExport {
            format: PUBLIC_KEY_EXPORT_FORMAT.to_string(),
            exported_at: Utc::now(),
            keys: self.public_keys()?,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SigningKeyFile {
    format: String,
    domain: String,
    key_id: String,
    /// Hex-encoded 32-byte Ed25519 secret key.
    secret_key: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PublicKeysFile {
    format: String,
    domain: String,
    keys: Vec<PublicKeyRecord>,
}

/// Removes the rotation lock file when dropped.
struct LockGuard(PathBuf);

impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// A [`KeyStore`] in a local directory. See the module docs for the layout.
///
/// Suitable for local use and single hosts. For production, keep the
/// directory on encrypted storage readable only by the service account, or
/// use a hardware-backed backend behind the same trait.
#[derive(Debug, Clone)]
pub struct FileKeyStore {
    dir: PathBuf,
}

impl FileKeyStore {
    /// Use `dir` as the key directory, creating it (mode `0700` on Unix) if
    /// it does not exist.
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self> {
        let dir = dir.into();
        if dir.as_os_str().is_empty() {
            return Err(anyhow!("keystore path is empty"));
        }
        if !dir.exists() {
            let mut builder = fs::DirBuilder::new();
            builder.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder
                .create(&dir)
                .with_context(|| format!("creating keystore directory {}", dir.display()))?;
        } else if !dir.is_dir() {
            return Err(anyhow!(
                "keystore path {} is not a directory",
                dir.display()
            ));
        }
        Ok(Self { dir })
    }

    /// The key directory.
    pub fn path(&self) -> &Path {
        &self.dir
    }

    fn key_path(&self, domain: &str) -> PathBuf {
        self.dir.join(format!("{domain}.key"))
    }

    fn pending_key_path(&self, domain: &str) -> PathBuf {
        self.dir.join(format!("{domain}.key.new"))
    }

    fn public_path(&self, domain: &str) -> PathBuf {
        self.dir.join(format!("{domain}.public.json"))
    }

    fn lock(&self, domain: &str) -> Result<LockGuard> {
        let path = self.dir.join(format!(".{domain}.lock"));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(_) => Ok(LockGuard(path)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(anyhow!(
                "another key operation on domain '{domain}' holds {}; if none is running, remove that file",
                path.display()
            )),
            Err(e) => Err(anyhow!("creating lock file {}: {}", path.display(), e)),
        }
    }

    fn create(&self, domain: &str) -> Result<DomainKeys> {
        let keypair = EventIndexKeypair::new(domain);
        let record = PublicKeyRecord::current(domain, &keypair.verifying_key, Utc::now());
        write_private_key(&self.key_path(domain), &keypair)?;
        write_public_keys(
            &self.public_path(domain),
            domain,
            std::slice::from_ref(&record),
        )?;
        sync_dir(&self.dir);
        tracing::info!(domain, key_id = %record.key_id, "Generated and stored a new signing key");
        Ok(DomainKeys {
            current: keypair,
            current_record: record,
            retired: Vec::new(),
        })
    }

    fn read_public(&self, domain: &str) -> Result<Vec<PublicKeyRecord>> {
        let path = self.public_path(domain);
        let raw = fs::read_to_string(&path)
            .with_context(|| format!("reading public key file {}", path.display()))?;
        let file: PublicKeysFile = serde_json::from_str(&raw)
            .map_err(|e| anyhow!("cannot parse {}: {}", path.display(), e))?;
        if file.format != PUBLIC_KEYS_FORMAT {
            return Err(anyhow!(
                "{}: unsupported format '{}'",
                path.display(),
                file.format
            ));
        }
        if file.domain != domain {
            return Err(anyhow!(
                "{}: holds keys for domain '{}', expected '{}'",
                path.display(),
                file.domain,
                domain
            ));
        }
        validate_history(&file.keys, domain).map_err(|e| anyhow!("{}: {}", path.display(), e))?;
        Ok(file.keys)
    }

    /// Load a domain that has a public key file. `holding_lock` says the
    /// caller already holds the domain's lock.
    fn load_existing(&self, domain: &str, holding_lock: bool) -> Result<DomainKeys> {
        let mut history = self.read_public(domain)?;
        let current_record = history.pop().expect("validated history is not empty");
        let key_path = self.key_path(domain);
        let keypair = read_private_key(&key_path, domain)?;
        let keypair = if key_id(&keypair.verifying_key) == current_record.key_id {
            keypair
        } else {
            self.complete_rotation(domain, &current_record, holding_lock)?
        };
        Ok(DomainKeys {
            current: keypair,
            current_record,
            retired: history,
        })
    }

    /// A rotation that stopped after publishing the new public key leaves
    /// the old private key in `<domain>.key` and the new one in
    /// `<domain>.key.new`. Install the new one if it is the published key.
    fn complete_rotation(
        &self,
        domain: &str,
        current: &PublicKeyRecord,
        holding_lock: bool,
    ) -> Result<EventIndexKeypair> {
        let key_path = self.key_path(domain);
        let pending = self.pending_key_path(domain);
        let mismatch = || {
            anyhow!(
                "{} does not hold key {}, the current key in {}",
                key_path.display(),
                current.key_id,
                self.public_path(domain).display()
            )
        };
        if !pending.exists() {
            return Err(mismatch());
        }
        let _lock = if holding_lock {
            None
        } else {
            Some(self.lock(domain)?)
        };
        let candidate = read_private_key(&pending, domain)?;
        if key_id(&candidate.verifying_key) != current.key_id {
            return Err(mismatch());
        }
        fs::rename(&pending, &key_path)
            .with_context(|| format!("completing rotation of {}", key_path.display()))?;
        sync_dir(&self.dir);
        tracing::warn!(domain, key_id = %current.key_id, "Completed an interrupted key rotation");
        Ok(candidate)
    }
}

impl KeyStore for FileKeyStore {
    fn load_or_create(&self, domain: &str) -> Result<DomainKeys> {
        validate_domain(domain)?;
        let key_exists = self.key_path(domain).exists();
        let public_exists = self.public_path(domain).exists();
        match (key_exists, public_exists) {
            (false, false) => {
                let _lock = self.lock(domain)?;
                self.create(domain)
            }
            (_, true) => self.load_existing(domain, false),
            (true, false) => Err(anyhow!(
                "{} exists but {} does not; restore the public key file rather than losing the key history",
                self.key_path(domain).display(),
                self.public_path(domain).display()
            )),
        }
    }

    fn rotate(&self, domain: &str) -> Result<RotationOutcome> {
        validate_domain(domain)?;
        let _lock = self.lock(domain)?;
        if !self.public_path(domain).exists() {
            return Err(anyhow!(
                "domain '{domain}' has no key in {} to rotate",
                self.dir.display()
            ));
        }
        let existing = self.load_existing(domain, true)?;

        // A `.key.new` left by a rotation that never published its public
        // key was never used to sign anything.
        let pending = self.pending_key_path(domain);
        if pending.exists() {
            fs::remove_file(&pending)
                .with_context(|| format!("removing stale {}", pending.display()))?;
        }

        let new_keypair = EventIndexKeypair::new(domain);
        // Whole seconds, as the signed rotation message encodes it.
        let rotated_at = Utc::now().trunc_subsecs(0);
        let signature = existing.current.sign(&rotation_message(
            domain,
            &existing.current.verifying_key,
            &new_keypair.verifying_key,
            &rotated_at,
        ));

        let new_record = PublicKeyRecord::current(domain, &new_keypair.verifying_key, rotated_at);
        let mut retired = existing.current_record.clone();
        retired.status = KeyStatus::Retired;
        retired.retired_at = Some(rotated_at);
        retired.rotated_to = Some(new_record.key_id.clone());
        retired.rotation_signature = Some(hex::encode(signature.to_bytes()));

        let mut history = existing.retired.clone();
        history.push(retired);
        history.push(new_record.clone());

        // 1. new private key, 2. public history, 3. swap the private key in.
        // A crash after 2 is completed by the next load.
        write_private_key(&pending, &new_keypair)?;
        sync_dir(&self.dir);
        write_public_keys(&self.public_path(domain), domain, &history)?;
        sync_dir(&self.dir);
        fs::rename(&pending, self.key_path(domain))
            .with_context(|| format!("installing new key for domain '{domain}'"))?;
        sync_dir(&self.dir);

        tracing::info!(
            domain,
            old_key_id = %existing.current_record.key_id,
            new_key_id = %new_record.key_id,
            "Rotated signing key"
        );
        Ok(RotationOutcome {
            domain: domain.to_string(),
            old_key_id: existing.current_record.key_id,
            new_key_id: new_record.key_id,
            rotated_at,
        })
    }

    fn public_keys(&self) -> Result<Vec<PublicKeyRecord>> {
        let mut domains = Vec::new();
        for entry in fs::read_dir(&self.dir)
            .with_context(|| format!("reading keystore directory {}", self.dir.display()))?
        {
            let name = entry?.file_name();
            if let Some(domain) = name.to_str().and_then(|n| n.strip_suffix(".public.json")) {
                if validate_domain(domain).is_ok() {
                    domains.push(domain.to_string());
                }
            }
        }
        domains.sort();
        let mut keys = Vec::new();
        for domain in domains {
            keys.extend(self.read_public(&domain)?);
        }
        Ok(keys)
    }
}

/// Domain names become file names: lowercase ASCII letters, digits and `-`.
fn validate_domain(domain: &str) -> Result<()> {
    if domain.is_empty()
        || domain.len() > 64
        || !domain
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(anyhow!(
            "invalid key domain '{domain}': use lowercase letters, digits and '-'"
        ));
    }
    Ok(())
}

fn validate_history(keys: &[PublicKeyRecord], domain: &str) -> Result<()> {
    let Some((current, retired)) = keys.split_last() else {
        return Err(anyhow!("no keys listed"));
    };
    if current.status != KeyStatus::Current {
        return Err(anyhow!("the last key listed is not the current key"));
    }
    for (i, record) in keys.iter().enumerate() {
        if record.domain != domain {
            return Err(anyhow!(
                "key {} belongs to domain '{}'",
                record.key_id,
                record.domain
            ));
        }
        let verifying_key = record.verifying_key()?;
        if key_id(&verifying_key) != record.key_id {
            return Err(anyhow!(
                "key id {} does not match its public key",
                record.key_id
            ));
        }
        if i < retired.len() {
            if record.status != KeyStatus::Retired {
                return Err(anyhow!(
                    "key {} is listed before the current key but is not retired",
                    record.key_id
                ));
            }
            record.verify_rotation(&keys[i + 1])?;
        }
    }
    Ok(())
}

/// Reject a private key file that the group or others can access.
#[cfg(unix)]
fn check_private_permissions(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let metadata =
        fs::metadata(path).with_context(|| format!("reading metadata of {}", path.display()))?;
    if !metadata.is_file() {
        return Err(anyhow!("{} is not a regular file", path.display()));
    }
    let mode = metadata.permissions().mode() & 0o777;
    if mode & 0o077 != 0 {
        return Err(anyhow!(
            "{} has mode {:o}: the group or others can access it; run `chmod 600 {}`",
            path.display(),
            mode,
            path.display()
        ));
    }
    Ok(())
}

#[cfg(not(unix))]
fn check_private_permissions(path: &Path) -> Result<()> {
    if !fs::metadata(path)?.is_file() {
        return Err(anyhow!("{} is not a regular file", path.display()));
    }
    Ok(())
}

fn read_private_key(path: &Path, domain: &str) -> Result<EventIndexKeypair> {
    if !path.exists() {
        return Err(anyhow!(
            "signing key {} is missing but the domain has published public keys; restore it from backup or rotate from a restored key (a new key will not be generated)",
            path.display()
        ));
    }
    check_private_permissions(path)?;
    let raw = fs::read(path).with_context(|| format!("reading signing key {}", path.display()))?;
    // Report only the position of a parse error: serde messages can quote
    // values from the file.
    let file: SigningKeyFile = serde_json::from_slice(&raw).map_err(|e| {
        anyhow!(
            "cannot parse signing key {} (line {}, column {})",
            path.display(),
            e.line(),
            e.column()
        )
    })?;
    if file.format != SIGNING_KEY_FORMAT || file.domain != domain {
        return Err(anyhow!(
            "signing key {} is not a {} key for domain '{}'",
            path.display(),
            SIGNING_KEY_FORMAT,
            domain
        ));
    }
    let secret = hex::decode(&file.secret_key)
        .ok()
        .filter(|s| s.len() == 32)
        .ok_or_else(|| anyhow!("signing key {} is not 32 bytes of hex", path.display()))?;
    let keypair = EventIndexKeypair::from_secret_bytes(domain, &secret)?;
    if key_id(&keypair.verifying_key) != file.key_id {
        return Err(anyhow!(
            "signing key {} does not match its key id {}",
            path.display(),
            file.key_id
        ));
    }
    Ok(keypair)
}

/// Write a new private key file (mode `0600`) and sync it. Fails if the
/// file exists.
fn write_private_key(path: &Path, keypair: &EventIndexKeypair) -> Result<()> {
    let file = SigningKeyFile {
        format: SIGNING_KEY_FORMAT.to_string(),
        domain: keypair.domain.clone(),
        key_id: key_id(&keypair.verifying_key),
        secret_key: hex::encode(keypair.secret_key_bytes()),
    };
    let bytes = serde_json::to_vec_pretty(&file)?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut out = options
        .open(path)
        .with_context(|| format!("creating signing key {}", path.display()))?;
    out.write_all(&bytes)
        .and_then(|_| out.write_all(b"\n"))
        .and_then(|_| out.sync_all())
        .with_context(|| format!("writing signing key {}", path.display()))?;
    Ok(())
}

/// Replace a public key file atomically (temporary file, sync, rename).
fn write_public_keys(path: &Path, domain: &str, keys: &[PublicKeyRecord]) -> Result<()> {
    let file = PublicKeysFile {
        format: PUBLIC_KEYS_FORMAT.to_string(),
        domain: domain.to_string(),
        keys: keys.to_vec(),
    };
    let mut bytes = serde_json::to_vec_pretty(&file)?;
    bytes.push(b'\n');
    let tmp = path.with_extension("json.tmp");
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o644);
    }
    let mut out = options
        .open(&tmp)
        .with_context(|| format!("creating {}", tmp.display()))?;
    out.write_all(&bytes)
        .and_then(|_| out.sync_all())
        .with_context(|| format!("writing {}", tmp.display()))?;
    fs::rename(&tmp, path).with_context(|| format!("replacing {}", path.display()))?;
    Ok(())
}

/// Sync a directory so renames in it survive a crash (best effort).
fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    if let Ok(d) = fs::File::open(dir) {
        let _ = d.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, FileKeyStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = FileKeyStore::open(dir.path().join("keys")).unwrap();
        (dir, store)
    }

    #[test]
    fn keys_round_trip_across_reopen() {
        let (dir, store) = store();
        let first = store.load_or_create("audit").unwrap();
        let reopened = FileKeyStore::open(dir.path().join("keys")).unwrap();
        let second = reopened.load_or_create("audit").unwrap();
        assert_eq!(
            first.current.secret_key_bytes(),
            second.current.secret_key_bytes()
        );
        assert_eq!(first.current_record, second.current_record);
        assert!(second.retired.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn key_files_are_private_and_directory_is_0700() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, store) = store();
        store.load_or_create("audit").unwrap();
        store.rotate("audit").unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&store.key_path("audit")), 0o600);
        assert_eq!(mode(store.path()), 0o700);
    }

    #[cfg(unix)]
    #[test]
    fn group_or_world_readable_key_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, store) = store();
        store.load_or_create("audit").unwrap();
        for mode in [0o644, 0o640, 0o604, 0o620] {
            fs::set_permissions(store.key_path("audit"), fs::Permissions::from_mode(mode)).unwrap();
            let err = store.load_or_create("audit").unwrap_err().to_string();
            assert!(err.contains("chmod 600"), "{mode:o}: {err}");
        }
    }

    #[test]
    fn unparseable_key_is_refused_without_quoting_it() {
        let (_dir, store) = store();
        store.load_or_create("audit").unwrap();
        let path = store.key_path("audit");
        let mut value: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        // A number where the secret belongs: serde's own message would quote it.
        value["secret_key"] = serde_json::json!(918273645546372819u64);
        fs::write(&path, value.to_string()).unwrap();
        let err = format!("{:#}", store.load_or_create("audit").unwrap_err());
        assert!(err.contains("cannot parse"), "{err}");
        assert!(!err.contains("918273645546372819"), "{err}");

        fs::write(&path, "not json").unwrap();
        let err = format!("{:#}", store.load_or_create("audit").unwrap_err());
        assert!(err.contains("cannot parse"), "{err}");
    }

    #[test]
    fn missing_key_with_published_history_is_refused() {
        let (_dir, store) = store();
        store.load_or_create("audit").unwrap();
        fs::remove_file(store.key_path("audit")).unwrap();
        let err = store.load_or_create("audit").unwrap_err().to_string();
        assert!(err.contains("will not be generated"), "{err}");
        assert!(!store.key_path("audit").exists());
    }

    #[test]
    fn key_not_matching_public_file_is_refused() {
        let (_dir, store) = store();
        store.load_or_create("audit").unwrap();
        let other = tempfile::tempdir().unwrap();
        let other_store = FileKeyStore::open(other.path()).unwrap();
        other_store.load_or_create("audit").unwrap();
        fs::copy(other_store.key_path("audit"), store.key_path("audit")).unwrap();
        let err = store.load_or_create("audit").unwrap_err().to_string();
        assert!(err.contains("does not hold key"), "{err}");
    }

    #[test]
    fn invalid_domain_is_refused() {
        let (_dir, store) = store();
        for domain in ["", "../audit", "Audit", "a/b"] {
            assert!(store.load_or_create(domain).is_err(), "{domain}");
        }
    }

    #[test]
    fn rotation_keeps_old_key_verify_only_and_signed_by_old_key() {
        let (_dir, store) = store();
        let before = store.load_or_create("audit").unwrap();
        let signature = before.current.sign(b"signed before rotation");

        let outcome = store.rotate("audit").unwrap();
        assert_eq!(outcome.old_key_id, before.current_record.key_id);

        let after = store.load_or_create("audit").unwrap();
        assert_eq!(after.current_record.key_id, outcome.new_key_id);
        assert_ne!(
            after.current.secret_key_bytes(),
            before.current.secret_key_bytes()
        );
        assert_eq!(after.retired.len(), 1);
        let retired = &after.retired[0];
        assert_eq!(retired.status, KeyStatus::Retired);
        assert_eq!(retired.key_id, before.current_record.key_id);
        retired.verify_rotation(&after.current_record).unwrap();

        let old_key = retired.verifying_key().unwrap();
        verify_signature(
            b"signed before rotation",
            &signature.to_bytes(),
            &old_key.to_bytes(),
        )
        .unwrap();

        // A second rotation keeps the whole history.
        store.rotate("audit").unwrap();
        let again = store.load_or_create("audit").unwrap();
        assert_eq!(again.retired.len(), 2);
        assert_eq!(again.retired[0].key_id, before.current_record.key_id);
    }

    #[test]
    fn tampered_rotation_record_is_refused() {
        let (_dir, store) = store();
        store.load_or_create("audit").unwrap();
        store.rotate("audit").unwrap();
        let path = store.public_path("audit");
        let mut file: PublicKeysFile =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        // Swap in a different successor key, as if the file had been edited.
        let intruder = EventIndexKeypair::new("audit");
        file.keys[1] = PublicKeyRecord::current("audit", &intruder.verifying_key, Utc::now());
        file.keys[0].rotated_to = Some(file.keys[1].key_id.clone());
        fs::write(&path, serde_json::to_vec(&file).unwrap()).unwrap();
        assert!(store.load_or_create("audit").is_err());
    }

    #[test]
    fn interrupted_rotation_is_completed_on_load() {
        let (_dir, store) = store();
        let before = store.load_or_create("audit").unwrap();
        store.rotate("audit").unwrap();
        let after = store.load_or_create("audit").unwrap();
        // Simulate a crash between publishing the public key and installing
        // the private key: new key back in `.key.new`, old key in place.
        fs::rename(store.key_path("audit"), store.pending_key_path("audit")).unwrap();
        write_private_key(&store.key_path("audit"), &before.current).unwrap();

        let recovered = store.load_or_create("audit").unwrap();
        assert_eq!(recovered.current_record.key_id, after.current_record.key_id);
        assert!(!store.pending_key_path("audit").exists());
    }

    #[test]
    fn rotation_is_refused_while_locked() {
        let (_dir, store) = store();
        store.load_or_create("audit").unwrap();
        let _held = store.lock("audit").unwrap();
        assert!(store.rotate("audit").is_err());
    }

    #[test]
    fn export_needs_no_private_keys_and_contains_none() {
        let (_dir, store) = store();
        let mut secrets = Vec::new();
        for domain in KEY_DOMAINS {
            secrets.push(hex::encode(
                store
                    .load_or_create(domain)
                    .unwrap()
                    .current
                    .secret_key_bytes(),
            ));
        }
        store.rotate("oracle").unwrap();
        secrets.push(hex::encode(
            store
                .load_or_create("oracle")
                .unwrap()
                .current
                .secret_key_bytes(),
        ));
        for domain in KEY_DOMAINS {
            fs::remove_file(store.key_path(domain)).unwrap();
        }

        let export = store.export_public().unwrap();
        assert_eq!(export.format, PUBLIC_KEY_EXPORT_FORMAT);
        assert_eq!(export.keys.len(), 5);
        let oracle: Vec<_> = export
            .keys
            .iter()
            .filter(|k| k.domain == "oracle")
            .collect();
        assert_eq!(oracle[0].status, KeyStatus::Retired);
        assert_eq!(oracle[1].status, KeyStatus::Current);
        let json = serde_json::to_string(&export).unwrap();
        for secret in secrets {
            assert!(!json.contains(&secret));
        }
    }

    #[test]
    fn debug_output_does_not_contain_the_secret() {
        let (_dir, store) = store();
        let keys = store.load_or_create("audit").unwrap();
        let secret = hex::encode(keys.current.secret_key_bytes());
        let debug = format!("{keys:?}");
        assert!(!debug.contains(&secret));
        let bytes = format!("{:?}", keys.current.secret_key_bytes());
        assert!(!debug.contains(&bytes));
    }
}
