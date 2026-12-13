use super::types::*;
use anyhow::{anyhow, Result};
use chrono::Utc;
use rkyv::Deserialize;
use sled::{Db, Tree};
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use tracing::{debug, info};
use uuid::Uuid;

/// Tree names for sled storage
const SNAPSHOTS_TREE: &str = "snapshots";
const MANIFEST_KEY: &[u8] = b"manifest";

/// Configuration for the snapshot manager
#[derive(Debug, Clone)]
pub struct SnapshotConfig {
    /// Directory to store snapshot files
    pub storage_path: PathBuf,
    /// Maximum number of snapshots to retain
    pub max_snapshots: usize,
    /// Whether to compress snapshots
    pub compress: bool,
    /// Auto-snapshot interval in seconds (0 = disabled)
    pub auto_snapshot_interval: u64,
}

impl Default for SnapshotConfig {
    fn default() -> Self {
        Self {
            storage_path: PathBuf::from("./data/snapshots"),
            max_snapshots: 10,
            compress: false,
            auto_snapshot_interval: 0,
        }
    }
}

/// Manages system state snapshots for deterministic replay
pub struct SnapshotManager {
    config: SnapshotConfig,
    db: Db,
    snapshots_tree: Tree,
}

impl SnapshotManager {
    /// Create a new snapshot manager
    pub fn new(config: SnapshotConfig) -> Result<Self> {
        // Ensure storage directory exists
        fs::create_dir_all(&config.storage_path)?;

        let db_path = config.storage_path.join("snapshot_index");
        let db =
            sled::open(&db_path).map_err(|e| anyhow!("Failed to open snapshot index: {}", e))?;

        let snapshots_tree = db.open_tree(SNAPSHOTS_TREE)?;

        info!(
            path = ?config.storage_path,
            max_snapshots = config.max_snapshots,
            "Snapshot manager initialized"
        );

        Ok(Self {
            config,
            db,
            snapshots_tree,
        })
    }

    /// Create an in-memory snapshot manager for testing
    pub fn new_temporary() -> Result<Self> {
        // Create a temporary directory for snapshot files
        let temp_dir =
            std::env::temp_dir().join(format!("eventindex_snapshots_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&temp_dir)?;

        let db_path = temp_dir.join("snapshot_index");
        let db = sled::open(&db_path)
            .map_err(|e| anyhow!("Failed to open temporary snapshot index: {}", e))?;
        let snapshots_tree = db.open_tree(SNAPSHOTS_TREE)?;

        let config = SnapshotConfig {
            storage_path: temp_dir,
            max_snapshots: 10,
            compress: false,
            auto_snapshot_interval: 0,
        };

        Ok(Self {
            config,
            db,
            snapshots_tree,
        })
    }

    /// Create a snapshot of the system state
    pub fn create_snapshot(
        &self,
        snapshot: SystemSnapshot,
        description: Option<String>,
    ) -> Result<SnapshotEntry> {
        let snapshot_id = Uuid::new_v4().to_string();
        let desc = description
            .unwrap_or_else(|| format!("Snapshot at seq {}", snapshot.header.sequence_number));

        // Serialize the snapshot with rkyv
        let bytes = rkyv::to_bytes::<_, 65536>(&snapshot)
            .map_err(|e| anyhow!("Failed to serialize snapshot: {}", e))?;

        // Calculate hash
        let hash = self.calculate_hash(&bytes);

        // Create snapshot entry
        let entry = SnapshotEntry {
            id: snapshot_id.clone(),
            sequence_number: snapshot.header.sequence_number,
            created_at: Utc::now().timestamp(),
            size_bytes: bytes.len() as u64,
            hash: hex::encode(hash),
            description: desc,
        };

        // Store snapshot data
        let snapshot_path = self.snapshot_path(&snapshot_id);
        fs::write(&snapshot_path, &bytes)?;

        // Store entry in index
        let entry_bytes = rkyv::to_bytes::<_, 1024>(&entry)
            .map_err(|e| anyhow!("Failed to serialize entry: {}", e))?;
        self.snapshots_tree
            .insert(snapshot_id.as_bytes(), entry_bytes.as_slice())?;

        // Update manifest
        self.update_manifest(&entry)?;

        // Cleanup old snapshots
        self.cleanup_old_snapshots()?;

        info!(
            snapshot_id = %snapshot_id,
            sequence = snapshot.header.sequence_number,
            size_bytes = bytes.len(),
            "Snapshot created"
        );

        Ok(entry)
    }

    /// Load a snapshot by ID
    pub fn load_snapshot(&self, snapshot_id: &str) -> Result<SystemSnapshot> {
        let snapshot_path = self.snapshot_path(snapshot_id);

        if !snapshot_path.exists() {
            return Err(anyhow!("Snapshot not found: {}", snapshot_id));
        }

        let bytes = fs::read(&snapshot_path)?;

        // Verify integrity
        let entry = self
            .get_snapshot_entry(snapshot_id)?
            .ok_or_else(|| anyhow!("Snapshot entry not found"))?;

        let calculated_hash = hex::encode(self.calculate_hash(&bytes));
        if calculated_hash != entry.hash {
            return Err(anyhow!(
                "Snapshot integrity check failed: expected {}, got {}",
                entry.hash,
                calculated_hash
            ));
        }

        // Deserialize with rkyv (zero-copy where possible)
        let archived = rkyv::check_archived_root::<SystemSnapshot>(&bytes)
            .map_err(|e| anyhow!("Failed to validate snapshot: {}", e))?;

        // Convert to owned type
        let snapshot: SystemSnapshot = archived
            .deserialize(&mut rkyv::Infallible)
            .map_err(|_| anyhow!("Failed to deserialize snapshot"))?;

        // Verify header
        if !snapshot.header.verify_magic() {
            return Err(anyhow!("Invalid snapshot magic bytes"));
        }

        if !snapshot.header.verify_version() {
            return Err(anyhow!(
                "Incompatible snapshot version: {} (expected {})",
                snapshot.header.version,
                SNAPSHOT_VERSION
            ));
        }

        info!(
            snapshot_id = %snapshot_id,
            sequence = snapshot.header.sequence_number,
            "Snapshot loaded"
        );

        Ok(snapshot)
    }

    /// Load the latest snapshot
    pub fn load_latest(&self) -> Result<Option<SystemSnapshot>> {
        let manifest = self.get_manifest()?;

        match manifest.latest_snapshot_id {
            Some(id) => Ok(Some(self.load_snapshot(&id)?)),
            None => Ok(None),
        }
    }

    /// Get snapshot entry by ID
    pub fn get_snapshot_entry(&self, snapshot_id: &str) -> Result<Option<SnapshotEntry>> {
        match self.snapshots_tree.get(snapshot_id.as_bytes())? {
            Some(bytes) => {
                let archived = rkyv::check_archived_root::<SnapshotEntry>(&bytes)
                    .map_err(|e| anyhow!("Failed to deserialize entry: {}", e))?;
                let entry: SnapshotEntry = archived
                    .deserialize(&mut rkyv::Infallible)
                    .map_err(|_| anyhow!("Deserialization failed"))?;
                Ok(Some(entry))
            }
            None => Ok(None),
        }
    }

    /// List all available snapshots
    pub fn list_snapshots(&self) -> Result<Vec<SnapshotEntry>> {
        let manifest = self.get_manifest()?;
        Ok(manifest.snapshots)
    }

    /// Delete a snapshot by ID
    pub fn delete_snapshot(&self, snapshot_id: &str) -> Result<()> {
        let snapshot_path = self.snapshot_path(snapshot_id);

        if snapshot_path.exists() {
            fs::remove_file(&snapshot_path)?;
        }

        self.snapshots_tree.remove(snapshot_id.as_bytes())?;

        // Update manifest
        let mut manifest = self.get_manifest()?;
        manifest.snapshots.retain(|e| e.id != snapshot_id);
        if manifest.latest_snapshot_id.as_deref() == Some(snapshot_id) {
            manifest.latest_snapshot_id = manifest.snapshots.last().map(|e| e.id.clone());
        }
        self.save_manifest(&manifest)?;

        info!(snapshot_id = %snapshot_id, "Snapshot deleted");

        Ok(())
    }

    /// Verify a snapshot's integrity without loading it fully
    pub fn verify_snapshot(&self, snapshot_id: &str) -> Result<VerificationResult> {
        let snapshot_path = self.snapshot_path(snapshot_id);

        if !snapshot_path.exists() {
            return Ok(VerificationResult {
                valid: false,
                error: Some("Snapshot file not found".to_string()),
                ..Default::default()
            });
        }

        let bytes = fs::read(&snapshot_path)?;

        // Get expected hash
        let entry = match self.get_snapshot_entry(snapshot_id)? {
            Some(e) => e,
            None => {
                return Ok(VerificationResult {
                    valid: false,
                    error: Some("Snapshot entry not found in index".to_string()),
                    ..Default::default()
                });
            }
        };

        // Verify hash
        let calculated_hash = hex::encode(self.calculate_hash(&bytes));
        if calculated_hash != entry.hash {
            return Ok(VerificationResult {
                valid: false,
                error: Some(format!(
                    "Hash mismatch: expected {}, got {}",
                    entry.hash, calculated_hash
                )),
                ..Default::default()
            });
        }

        // Try to parse the archived data
        match rkyv::check_archived_root::<SystemSnapshot>(&bytes) {
            Ok(archived) => Ok(VerificationResult {
                valid: true,
                snapshot_id: snapshot_id.to_string(),
                sequence_number: archived.header.sequence_number,
                size_bytes: bytes.len() as u64,
                hash: calculated_hash,
                error: None,
            }),
            Err(e) => Ok(VerificationResult {
                valid: false,
                error: Some(format!("Archive validation failed: {}", e)),
                ..Default::default()
            }),
        }
    }

    /// Get the manifest
    fn get_manifest(&self) -> Result<SnapshotManifest> {
        match self.snapshots_tree.get(MANIFEST_KEY)? {
            Some(bytes) => {
                let archived = rkyv::check_archived_root::<SnapshotManifest>(&bytes)
                    .map_err(|e| anyhow!("Failed to deserialize manifest: {}", e))?;
                let manifest: SnapshotManifest = archived
                    .deserialize(&mut rkyv::Infallible)
                    .map_err(|_| anyhow!("Deserialization failed"))?;
                Ok(manifest)
            }
            None => Ok(SnapshotManifest::default()),
        }
    }

    /// Save the manifest
    fn save_manifest(&self, manifest: &SnapshotManifest) -> Result<()> {
        let bytes = rkyv::to_bytes::<_, 4096>(manifest)
            .map_err(|e| anyhow!("Failed to serialize manifest: {}", e))?;
        self.snapshots_tree.insert(MANIFEST_KEY, bytes.as_slice())?;
        Ok(())
    }

    /// Update manifest with new snapshot
    fn update_manifest(&self, entry: &SnapshotEntry) -> Result<()> {
        let mut manifest = self.get_manifest()?;
        manifest.snapshots.push(entry.clone());
        manifest.latest_snapshot_id = Some(entry.id.clone());
        self.save_manifest(&manifest)
    }

    /// Cleanup old snapshots beyond max_snapshots
    fn cleanup_old_snapshots(&self) -> Result<()> {
        let mut manifest = self.get_manifest()?;

        while manifest.snapshots.len() > self.config.max_snapshots {
            if let Some(oldest) = manifest.snapshots.first().cloned() {
                let snapshot_path = self.snapshot_path(&oldest.id);
                if snapshot_path.exists() {
                    fs::remove_file(&snapshot_path)?;
                }
                self.snapshots_tree.remove(oldest.id.as_bytes())?;
                manifest.snapshots.remove(0);

                debug!(snapshot_id = %oldest.id, "Old snapshot cleaned up");
            } else {
                break;
            }
        }

        self.save_manifest(&manifest)?;
        Ok(())
    }

    /// Get the file path for a snapshot
    fn snapshot_path(&self, snapshot_id: &str) -> PathBuf {
        self.config
            .storage_path
            .join(format!("{}.snap", snapshot_id))
    }

    /// Calculate hash of data
    fn calculate_hash(&self, data: &[u8]) -> [u8; 8] {
        let mut hasher = DefaultHasher::new();
        data.hash(&mut hasher);
        hasher.finish().to_le_bytes()
    }

    /// Get storage statistics
    pub fn stats(&self) -> Result<SnapshotStats> {
        let manifest = self.get_manifest()?;
        let total_size: u64 = manifest.snapshots.iter().map(|e| e.size_bytes).sum();

        Ok(SnapshotStats {
            snapshot_count: manifest.snapshots.len(),
            total_size_bytes: total_size,
            latest_sequence: manifest.snapshots.last().map(|e| e.sequence_number),
            oldest_sequence: manifest.snapshots.first().map(|e| e.sequence_number),
        })
    }

    /// Flush all pending writes to disk
    pub fn flush(&self) -> Result<()> {
        self.db.flush()?;
        Ok(())
    }

    /// Get the storage path
    pub fn storage_path(&self) -> &std::path::Path {
        &self.config.storage_path
    }
}

/// Result of snapshot verification
#[derive(Debug, Clone, Default)]
pub struct VerificationResult {
    pub valid: bool,
    pub snapshot_id: String,
    pub sequence_number: u64,
    pub size_bytes: u64,
    pub hash: String,
    pub error: Option<String>,
}

/// Snapshot storage statistics
#[derive(Debug, Clone)]
pub struct SnapshotStats {
    pub snapshot_count: usize,
    pub total_size_bytes: u64,
    pub latest_sequence: Option<u64>,
    pub oldest_sequence: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_snapshot(seq: u64) -> SystemSnapshot {
        let mut snapshot = SystemSnapshot {
            header: SnapshotHeader::new(seq, format!("Test snapshot {}", seq), "test".to_string()),
            ..Default::default()
        };

        // Add some test data
        snapshot.market_engine.sequence_number = seq;
        snapshot.market_engine.orders.push(SnapshotOrder {
            id: [1u8; 16],
            surface_id: "TEST-SURFACE".to_string(),
            hedger_id: "hedger-1".to_string(),
            side: 0,
            order_type: 1,
            quantity: 100,
            price: Some(5000),
            timestamp: Utc::now().timestamp(),
            status: 0,
            filled_quantity: 0,
            type_data: vec![],
        });

        snapshot
    }

    #[test]
    fn test_create_and_load_snapshot() {
        let manager = SnapshotManager::new_temporary().unwrap();
        let snapshot = create_test_snapshot(100);

        let entry = manager
            .create_snapshot(snapshot.clone(), Some("Test".to_string()))
            .unwrap();
        assert_eq!(entry.sequence_number, 100);

        let loaded = manager.load_snapshot(&entry.id).unwrap();
        assert_eq!(loaded.header.sequence_number, 100);
        assert_eq!(loaded.market_engine.orders.len(), 1);
    }

    #[test]
    fn test_list_snapshots() {
        let manager = SnapshotManager::new_temporary().unwrap();

        manager
            .create_snapshot(create_test_snapshot(1), None)
            .unwrap();
        manager
            .create_snapshot(create_test_snapshot(2), None)
            .unwrap();
        manager
            .create_snapshot(create_test_snapshot(3), None)
            .unwrap();

        let snapshots = manager.list_snapshots().unwrap();
        assert_eq!(snapshots.len(), 3);
    }

    #[test]
    fn test_load_latest() {
        let manager = SnapshotManager::new_temporary().unwrap();

        manager
            .create_snapshot(create_test_snapshot(10), None)
            .unwrap();
        manager
            .create_snapshot(create_test_snapshot(20), None)
            .unwrap();

        let latest = manager.load_latest().unwrap().unwrap();
        assert_eq!(latest.header.sequence_number, 20);
    }

    #[test]
    fn test_verify_snapshot() {
        let manager = SnapshotManager::new_temporary().unwrap();
        let entry = manager
            .create_snapshot(create_test_snapshot(100), None)
            .unwrap();

        let result = manager.verify_snapshot(&entry.id).unwrap();
        assert!(result.valid);
        assert_eq!(result.sequence_number, 100);
    }

    #[test]
    fn test_delete_snapshot() {
        let manager = SnapshotManager::new_temporary().unwrap();
        let entry = manager
            .create_snapshot(create_test_snapshot(100), None)
            .unwrap();

        assert!(manager.get_snapshot_entry(&entry.id).unwrap().is_some());

        manager.delete_snapshot(&entry.id).unwrap();

        assert!(manager.get_snapshot_entry(&entry.id).unwrap().is_none());
    }

    #[test]
    fn test_stats() {
        let manager = SnapshotManager::new_temporary().unwrap();

        manager
            .create_snapshot(create_test_snapshot(10), None)
            .unwrap();
        manager
            .create_snapshot(create_test_snapshot(20), None)
            .unwrap();

        let stats = manager.stats().unwrap();
        assert_eq!(stats.snapshot_count, 2);
        assert_eq!(stats.latest_sequence, Some(20));
        assert_eq!(stats.oldest_sequence, Some(10));
    }
}
