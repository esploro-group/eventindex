use crate::events::*;
use anyhow::{Result, anyhow};
use ed25519_dalek::{SigningKey, VerifyingKey, Signature, Signer, Verifier};
use sled::{Db, Tree};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use tracing::{info, debug};

/// Tree names for sled storage
const EVENTS_TREE: &str = "audit_events";
const INDEX_BY_ACTOR: &str = "index_actor";
const INDEX_BY_SURFACE: &str = "index_surface";
const INDEX_BY_TYPE: &str = "index_type";
const METADATA_TREE: &str = "audit_metadata";

/// Tamper-proof audit ledger with Ed25519 signatures
pub struct AuditLedger {
    db: Db,
    events: Tree,
    index_actor: Tree,
    index_surface: Tree,
    index_type: Tree,
    metadata: Tree,
    signing_key: SigningKey,
    verifying_key: VerifyingKey,
    sequence: AtomicU64,
    last_hash: std::sync::RwLock<Vec<u8>>,
}

impl AuditLedger {
    /// Open or create an audit ledger at the given path
    pub fn open<P: AsRef<Path>>(path: P, signing_key: SigningKey) -> Result<Self> {
        let db = sled::open(path.as_ref())
            .map_err(|e| anyhow!("Failed to open audit ledger: {}", e))?;

        let events = db.open_tree(EVENTS_TREE)?;
        let index_actor = db.open_tree(INDEX_BY_ACTOR)?;
        let index_surface = db.open_tree(INDEX_BY_SURFACE)?;
        let index_type = db.open_tree(INDEX_BY_TYPE)?;
        let metadata = db.open_tree(METADATA_TREE)?;

        let verifying_key = signing_key.verifying_key();

        // Recover sequence number from metadata
        let sequence = match metadata.get(b"sequence")? {
            Some(bytes) => {
                let seq: u64 = bincode::deserialize(&bytes)?;
                AtomicU64::new(seq)
            }
            None => AtomicU64::new(0),
        };

        // Recover last hash from metadata
        let last_hash = match metadata.get(b"last_hash")? {
            Some(bytes) => bytes.to_vec(),
            None => vec![0u8; 8], // Genesis hash
        };

        info!(
            path = ?path.as_ref(),
            sequence = sequence.load(Ordering::SeqCst),
            "Audit ledger opened"
        );

        Ok(Self {
            db,
            events,
            index_actor,
            index_surface,
            index_type,
            metadata,
            signing_key,
            verifying_key,
            sequence,
            last_hash: std::sync::RwLock::new(last_hash),
        })
    }

    /// Create a temporary in-memory ledger (for testing)
    pub fn open_temporary(signing_key: SigningKey) -> Result<Self> {
        let config = sled::Config::new().temporary(true);
        let db = config.open()?;

        let events = db.open_tree(EVENTS_TREE)?;
        let index_actor = db.open_tree(INDEX_BY_ACTOR)?;
        let index_surface = db.open_tree(INDEX_BY_SURFACE)?;
        let index_type = db.open_tree(INDEX_BY_TYPE)?;
        let metadata = db.open_tree(METADATA_TREE)?;

        let verifying_key = signing_key.verifying_key();

        debug!("Temporary audit ledger created");

        Ok(Self {
            db,
            events,
            index_actor,
            index_surface,
            index_type,
            metadata,
            signing_key,
            verifying_key,
            sequence: AtomicU64::new(0),
            last_hash: std::sync::RwLock::new(vec![0u8; 8]),
        })
    }

    /// Generate a new signing key
    pub fn generate_signing_key() -> SigningKey {
        use rand::rngs::OsRng;
        SigningKey::generate(&mut OsRng)
    }

    /// Append an event to the ledger
    pub fn append(&self, builder: AuditEventBuilder) -> Result<AuditEvent> {
        // Get next sequence number
        let sequence = self.sequence.fetch_add(1, Ordering::SeqCst) + 1;

        // Get previous hash
        let previous_hash = {
            let hash = self.last_hash.read().unwrap();
            hash.clone()
        };

        // Build and sign the event
        let event = builder.build_with_context(
            sequence,
            previous_hash,
            |data| {
                let signature = self.signing_key.sign(data);
                (
                    signature.to_bytes().to_vec(),
                    self.verifying_key.to_bytes().to_vec(),
                )
            },
        );

        // Store the event
        self.store_event(&event)?;

        // Update last hash
        {
            let mut hash = self.last_hash.write().unwrap();
            *hash = event.event_hash.clone();
        }

        // Update metadata
        self.metadata.insert(b"sequence", bincode::serialize(&sequence)?)?;
        self.metadata.insert(b"last_hash", event.event_hash.as_slice())?;

        debug!(
            event_id = %event.id,
            sequence = event.sequence,
            event_type = ?event.event_type,
            "Event appended to audit ledger"
        );

        Ok(event)
    }

    /// Store an event and update indexes
    fn store_event(&self, event: &AuditEvent) -> Result<()> {
        let key = Self::sequence_key(event.sequence);
        let value = bincode::serialize(event)?;

        // Store event
        self.events.insert(&key, value)?;

        // Update actor index
        let actor_key = format!("{}:{:016x}", event.actor, event.sequence);
        self.index_actor.insert(actor_key.as_bytes(), &key)?;

        // Update surface index
        if let Some(ref surface_id) = event.surface_id {
            let surface_key = format!("{}:{:016x}", surface_id, event.sequence);
            self.index_surface.insert(surface_key.as_bytes(), &key)?;
        }

        // Update type index
        let type_key = format!("{:?}:{:016x}", event.event_type, event.sequence);
        self.index_type.insert(type_key.as_bytes(), &key)?;

        Ok(())
    }

    /// Get an event by sequence number
    pub fn get(&self, sequence: SequenceNumber) -> Result<Option<AuditEvent>> {
        let key = Self::sequence_key(sequence);
        match self.events.get(&key)? {
            Some(bytes) => {
                let event: AuditEvent = bincode::deserialize(&bytes)?;
                Ok(Some(event))
            }
            None => Ok(None),
        }
    }

    /// Get an event by ID
    pub fn get_by_id(&self, id: &AuditEventId) -> Result<Option<AuditEvent>> {
        // Scan for the event (could be optimized with an ID index)
        for result in self.events.iter() {
            let (_, bytes) = result?;
            let event: AuditEvent = bincode::deserialize(&bytes)?;
            if &event.id == id {
                return Ok(Some(event));
            }
        }
        Ok(None)
    }

    /// Query events matching criteria
    pub fn query(&self, query: &AuditQuery) -> Result<Vec<AuditEvent>> {
        let mut results = Vec::new();
        let offset = query.offset.unwrap_or(0);
        let limit = query.limit.unwrap_or(1000);
        let mut skipped = 0;

        for result in self.events.iter() {
            let (_, bytes) = result?;
            let event: AuditEvent = bincode::deserialize(&bytes)?;

            if query.matches(&event) {
                if skipped < offset {
                    skipped += 1;
                    continue;
                }

                results.push(event);

                if results.len() >= limit {
                    break;
                }
            }
        }

        Ok(results)
    }

    /// Get events by actor
    pub fn get_by_actor(&self, actor: &str, limit: usize) -> Result<Vec<AuditEvent>> {
        let prefix = format!("{}:", actor);
        let mut results = Vec::new();

        for result in self.index_actor.scan_prefix(prefix.as_bytes()) {
            let (_, key) = result?;
            if let Some(bytes) = self.events.get(&key)? {
                let event: AuditEvent = bincode::deserialize(&bytes)?;
                results.push(event);
                if results.len() >= limit {
                    break;
                }
            }
        }

        Ok(results)
    }

    /// Get events by surface
    pub fn get_by_surface(&self, surface_id: &str, limit: usize) -> Result<Vec<AuditEvent>> {
        let prefix = format!("{}:", surface_id);
        let mut results = Vec::new();

        for result in self.index_surface.scan_prefix(prefix.as_bytes()) {
            let (_, key) = result?;
            if let Some(bytes) = self.events.get(&key)? {
                let event: AuditEvent = bincode::deserialize(&bytes)?;
                results.push(event);
                if results.len() >= limit {
                    break;
                }
            }
        }

        Ok(results)
    }

    /// Verify an event's signature
    pub fn verify_event(&self, event: &AuditEvent) -> Result<bool> {
        if event.signer_key.len() != 32 {
            return Err(anyhow!("Invalid signer key length"));
        }

        let mut key_bytes = [0u8; 32];
        key_bytes.copy_from_slice(&event.signer_key);
        let verifying_key = VerifyingKey::from_bytes(&key_bytes)
            .map_err(|e| anyhow!("Invalid verifying key: {}", e))?;

        if event.signature.len() != 64 {
            return Err(anyhow!("Invalid signature length"));
        }

        let mut sig_bytes = [0u8; 64];
        sig_bytes.copy_from_slice(&event.signature);
        let signature = Signature::from_bytes(&sig_bytes);

        let signing_data = event.signing_data();
        match verifying_key.verify(&signing_data, &signature) {
            Ok(_) => Ok(true),
            Err(_) => Ok(false),
        }
    }

    /// Verify chain integrity from a starting sequence
    pub fn verify_chain(&self, start_sequence: SequenceNumber) -> Result<ChainVerificationResult> {
        let mut verified_count = 0;
        let mut last_hash: Option<Vec<u8>> = None;
        let mut errors = Vec::new();

        for result in self.events.iter() {
            let (_, value_bytes) = result?;
            let event: AuditEvent = bincode::deserialize(&value_bytes)?;

            if event.sequence < start_sequence {
                continue;
            }

            // Verify signature
            if !self.verify_event(&event)? {
                errors.push(ChainError::InvalidSignature {
                    sequence: event.sequence,
                    event_id: event.id,
                });
            }

            // Verify hash chain
            if let Some(ref expected_prev) = last_hash {
                if &event.previous_hash != expected_prev {
                    errors.push(ChainError::BrokenChain {
                        sequence: event.sequence,
                        expected_hash: hex::encode(expected_prev),
                        actual_hash: hex::encode(&event.previous_hash),
                    });
                }
            }

            // Verify event hash
            let calculated_hash = event.calculate_hash();
            if calculated_hash != event.event_hash {
                errors.push(ChainError::InvalidHash {
                    sequence: event.sequence,
                    event_id: event.id,
                });
            }

            last_hash = Some(event.event_hash.clone());
            verified_count += 1;
        }

        let is_valid = errors.is_empty();
        Ok(ChainVerificationResult {
            verified_count,
            errors,
            is_valid,
        })
    }

    /// Get current sequence number
    pub fn current_sequence(&self) -> SequenceNumber {
        self.sequence.load(Ordering::SeqCst)
    }

    /// Get total event count
    pub fn event_count(&self) -> usize {
        self.events.len()
    }

    /// Get ledger statistics
    pub fn stats(&self) -> LedgerStats {
        LedgerStats {
            event_count: self.events.len(),
            current_sequence: self.current_sequence(),
            db_size_bytes: self.db.size_on_disk().unwrap_or(0),
        }
    }

    /// Export events to JSON for regulators
    pub fn export_json(&self, query: &AuditQuery) -> Result<String> {
        let events = self.query(query)?;
        let json = serde_json::to_string_pretty(&events)?;
        Ok(json)
    }

    /// Flush to disk
    pub fn flush(&self) -> Result<()> {
        self.db.flush()?;
        Ok(())
    }

    fn sequence_key(sequence: SequenceNumber) -> [u8; 8] {
        sequence.to_be_bytes()
    }
}

/// Result of chain verification
#[derive(Debug, Clone)]
pub struct ChainVerificationResult {
    pub verified_count: usize,
    pub errors: Vec<ChainError>,
    pub is_valid: bool,
}

/// Errors found during chain verification
#[derive(Debug, Clone)]
pub enum ChainError {
    InvalidSignature {
        sequence: SequenceNumber,
        event_id: AuditEventId,
    },
    BrokenChain {
        sequence: SequenceNumber,
        expected_hash: String,
        actual_hash: String,
    },
    InvalidHash {
        sequence: SequenceNumber,
        event_id: AuditEventId,
    },
}

/// Ledger statistics
#[derive(Debug, Clone)]
pub struct LedgerStats {
    pub event_count: usize,
    pub current_sequence: SequenceNumber,
    pub db_size_bytes: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_ledger() -> AuditLedger {
        let signing_key = AuditLedger::generate_signing_key();
        AuditLedger::open_temporary(signing_key).unwrap()
    }

    #[test]
    fn test_append_and_retrieve() {
        let ledger = create_test_ledger();

        let event = ledger
            .append(
                AuditEventBuilder::new(AuditEventType::OrderPlaced)
                    .actor("hedger-1")
                    .surface_id("SURFACE-1")
                    .payload(serde_json::json!({"quantity": 100})),
            )
            .unwrap();

        assert_eq!(event.sequence, 1);
        assert_eq!(event.actor, "hedger-1");

        // Retrieve by sequence
        let retrieved = ledger.get(1).unwrap().unwrap();
        assert_eq!(retrieved.id, event.id);
    }

    #[test]
    fn test_signature_verification() {
        let ledger = create_test_ledger();

        let event = ledger
            .append(AuditEventBuilder::new(AuditEventType::SystemStart).actor("system"))
            .unwrap();

        assert!(ledger.verify_event(&event).unwrap());

        // Tamper with event
        let mut tampered = event.clone();
        tampered.actor = "tampered".to_string();
        assert!(!ledger.verify_event(&tampered).unwrap());
    }

    #[test]
    fn test_chain_integrity() {
        let ledger = create_test_ledger();

        // Append multiple events
        for i in 0..5 {
            ledger
                .append(
                    AuditEventBuilder::new(AuditEventType::OrderPlaced)
                        .actor(format!("hedger-{}", i)),
                )
                .unwrap();
        }

        // Verify chain
        let result = ledger.verify_chain(1).unwrap();
        assert!(result.is_valid);
        assert_eq!(result.verified_count, 5);
        assert!(result.errors.is_empty());
    }

    #[test]
    fn test_query_by_actor() {
        let ledger = create_test_ledger();

        // Add events from different actors
        ledger
            .append(AuditEventBuilder::new(AuditEventType::OrderPlaced).actor("hedger-1"))
            .unwrap();
        ledger
            .append(AuditEventBuilder::new(AuditEventType::OrderPlaced).actor("hedger-2"))
            .unwrap();
        ledger
            .append(AuditEventBuilder::new(AuditEventType::OrderCancelled).actor("hedger-1"))
            .unwrap();

        let events = ledger.get_by_actor("hedger-1", 100).unwrap();
        assert_eq!(events.len(), 2);
    }

    #[test]
    fn test_query_by_surface() {
        let ledger = create_test_ledger();

        ledger
            .append(
                AuditEventBuilder::new(AuditEventType::OrderPlaced)
                    .actor("hedger-1")
                    .surface_id("SURFACE-A"),
            )
            .unwrap();
        ledger
            .append(
                AuditEventBuilder::new(AuditEventType::OrderPlaced)
                    .actor("hedger-1")
                    .surface_id("SURFACE-B"),
            )
            .unwrap();
        ledger
            .append(
                AuditEventBuilder::new(AuditEventType::TradeExecuted)
                    .actor("system")
                    .surface_id("SURFACE-A"),
            )
            .unwrap();

        let events = ledger.get_by_surface("SURFACE-A", 100).unwrap();
        assert_eq!(events.len(), 2);
    }

    #[test]
    fn test_export_json() {
        let ledger = create_test_ledger();

        ledger
            .append(
                AuditEventBuilder::new(AuditEventType::SystemStart)
                    .severity(EventSeverity::Info),
            )
            .unwrap();

        let json = ledger.export_json(&AuditQuery::default()).unwrap();
        assert!(json.contains("SystemStart"));
    }

    #[test]
    fn test_stats() {
        let ledger = create_test_ledger();

        for _ in 0..3 {
            ledger
                .append(AuditEventBuilder::new(AuditEventType::OrderPlaced))
                .unwrap();
        }

        let stats = ledger.stats();
        assert_eq!(stats.event_count, 3);
        assert_eq!(stats.current_sequence, 3);
    }

    #[test]
    fn test_sequence_ordering() {
        let ledger = create_test_ledger();

        let e1 = ledger
            .append(AuditEventBuilder::new(AuditEventType::OrderPlaced))
            .unwrap();
        let e2 = ledger
            .append(AuditEventBuilder::new(AuditEventType::OrderAccepted))
            .unwrap();
        let e3 = ledger
            .append(AuditEventBuilder::new(AuditEventType::TradeExecuted))
            .unwrap();

        assert_eq!(e1.sequence, 1);
        assert_eq!(e2.sequence, 2);
        assert_eq!(e3.sequence, 3);

        // Previous hash should chain
        assert_eq!(e2.previous_hash, e1.event_hash);
        assert_eq!(e3.previous_hash, e2.event_hash);
    }
}
