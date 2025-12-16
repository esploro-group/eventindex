use rkyv::{Archive, Deserialize, Serialize};

/// Snapshot version for compatibility checking
pub const SNAPSHOT_VERSION: u32 = 1;

/// Magic bytes to identify snapshot files
pub const SNAPSHOT_MAGIC: &[u8; 8] = b"EVTSNAP\0";

/// Snapshot header containing metadata
#[derive(Archive, Deserialize, Serialize, Debug, Clone)]
#[archive(check_bytes)]
#[archive_attr(derive(Debug))]
pub struct SnapshotHeader {
    /// Magic bytes for file identification
    pub magic: [u8; 8],
    /// Snapshot format version
    pub version: u32,
    /// Timestamp when snapshot was created (Unix timestamp)
    pub created_at: i64,
    /// Sequence number at time of snapshot
    pub sequence_number: u64,
    /// Hash of the snapshot data (for integrity verification)
    pub data_hash: [u8; 32],
    /// Size of the snapshot data in bytes
    pub data_size: u64,
    /// Optional description/label
    pub description: String,
    /// Component that created this snapshot
    pub creator: String,
}

/// Order state for snapshotting
#[derive(Archive, Deserialize, Serialize, Debug, Clone)]
#[archive(check_bytes)]
#[archive_attr(derive(Debug))]
pub struct SnapshotOrder {
    pub id: [u8; 16],  // UUID bytes
    pub surface_id: String,
    pub hedger_id: String,
    pub side: u8,  // 0 = Buy, 1 = Sell
    pub order_type: u8,  // 0 = Market, 1 = Limit, 2 = IntervalClaim, 3 = EdgeStrike
    pub quantity: u64,
    pub price: Option<u64>,
    pub timestamp: i64,
    pub status: u8,  // 0 = Pending, 1 = PartiallyFilled, 2 = Filled, 3 = Cancelled
    pub filled_quantity: u64,
    /// Serialized order type details (for IntervalClaim/EdgeStrike)
    pub type_data: Vec<u8>,
}

/// Trade state for snapshotting
#[derive(Archive, Deserialize, Serialize, Debug, Clone)]
#[archive(check_bytes)]
#[archive_attr(derive(Debug))]
pub struct SnapshotTrade {
    pub id: [u8; 16],
    pub surface_id: String,
    pub buyer_order_id: [u8; 16],
    pub seller_order_id: [u8; 16],
    pub price: u64,
    pub quantity: u64,
    pub timestamp: i64,
}

/// Position state for snapshotting
#[derive(Archive, Deserialize, Serialize, Debug, Clone)]
#[archive(check_bytes)]
#[archive_attr(derive(Debug))]
pub struct SnapshotPosition {
    pub hedger_id: String,
    pub surface_id: String,
    pub position_type: u8,  // 0 = IntervalClaim, 1 = EdgeStrike
    pub quantity: i64,
    pub average_price: i64,  // Fixed point (multiply by 100)
    pub unrealized_pnl: i64,  // Fixed point
    pub last_updated: i64,
    /// Serialized position type details
    pub type_data: Vec<u8>,
}

/// Order book level for snapshotting
#[derive(Archive, Deserialize, Serialize, Debug, Clone)]
#[archive(check_bytes)]
#[archive_attr(derive(Debug))]
pub struct SnapshotOrderBookLevel {
    pub price: u64,
    pub total_quantity: u64,
    pub order_count: u32,
}

/// Order book state for snapshotting
#[derive(Archive, Deserialize, Serialize, Debug, Clone)]
#[archive(check_bytes)]
#[archive_attr(derive(Debug))]
pub struct SnapshotOrderBook {
    pub surface_id: String,
    pub market_key: String,  // Serialized market key
    pub bids: Vec<SnapshotOrderBookLevel>,
    pub asks: Vec<SnapshotOrderBookLevel>,
}

/// Surface state for snapshotting
#[derive(Archive, Deserialize, Serialize, Debug, Clone)]
#[archive(check_bytes)]
#[archive_attr(derive(Debug))]
pub struct SnapshotSurface {
    pub id: String,
    pub name: String,
    pub taxonomy: String,
    pub status: u8,  // 0 = Active, 1 = Suspended, 2 = Settled
    pub created_at: i64,
    pub settlement_value: Option<i64>,
    /// Additional surface metadata as JSON
    pub metadata_json: String,
}

/// Market engine state snapshot
#[derive(Archive, Deserialize, Serialize, Debug, Clone)]
#[archive(check_bytes)]
#[archive_attr(derive(Debug))]
pub struct MarketEngineSnapshot {
    /// All active orders
    pub orders: Vec<SnapshotOrder>,
    /// Order book state per surface/market
    pub order_books: Vec<SnapshotOrderBook>,
    /// All positions
    pub positions: Vec<SnapshotPosition>,
    /// Recent trades (configurable window)
    pub recent_trades: Vec<SnapshotTrade>,
    /// Current sequence number
    pub sequence_number: u64,
}

/// Compliance state snapshot
#[derive(Archive, Deserialize, Serialize, Debug, Clone)]
#[archive(check_bytes)]
#[archive_attr(derive(Debug))]
pub struct ComplianceSnapshot {
    /// Policy version
    pub policy_version: u32,
    /// Policy graph as JSON (for flexibility)
    pub policy_json: String,
    /// Active attestations
    pub attestations: Vec<SnapshotAttestation>,
}

/// Attestation state for snapshotting
#[derive(Archive, Deserialize, Serialize, Debug, Clone)]
#[archive(check_bytes)]
#[archive_attr(derive(Debug))]
pub struct SnapshotAttestation {
    pub hedger_id: String,
    pub attestation_type: String,
    pub attested_at: i64,
    pub expires_at: i64,
}

/// Full system state snapshot
#[derive(Archive, Deserialize, Serialize, Debug, Clone)]
#[archive(check_bytes)]
#[archive_attr(derive(Debug))]
pub struct SystemSnapshot {
    /// Snapshot header
    pub header: SnapshotHeader,
    /// All surfaces
    pub surfaces: Vec<SnapshotSurface>,
    /// Market engine state
    pub market_engine: MarketEngineSnapshot,
    /// Compliance state
    pub compliance: ComplianceSnapshot,
    /// Hedger states
    pub hedgers: Vec<SnapshotHedger>,
    /// Custom key-value metadata
    pub metadata: Vec<(String, String)>,
}

/// Hedger state for snapshotting
#[derive(Archive, Deserialize, Serialize, Debug, Clone)]
#[archive(check_bytes)]
#[archive_attr(derive(Debug))]
pub struct SnapshotHedger {
    pub id: String,
    pub tier: u8,  // 1, 2, 3
    pub jurisdiction: String,
    pub compliance_status: u8,  // 0 = Pending, 1 = Approved, 2 = Suspended
    pub created_at: i64,
    pub roles: Vec<String>,
    pub is_retail: bool,
}

/// Snapshot manifest for tracking multiple snapshots
#[derive(Archive, Deserialize, Serialize, Debug, Clone, Default)]
#[archive(check_bytes)]
#[archive_attr(derive(Debug))]
pub struct SnapshotManifest {
    /// List of available snapshots
    pub snapshots: Vec<SnapshotEntry>,
    /// ID of the latest snapshot
    pub latest_snapshot_id: Option<String>,
}

/// Entry in the snapshot manifest
#[derive(Archive, Deserialize, Serialize, Debug, Clone)]
#[archive(check_bytes)]
#[archive_attr(derive(Debug))]
pub struct SnapshotEntry {
    /// Unique snapshot ID
    pub id: String,
    /// Sequence number at snapshot
    pub sequence_number: u64,
    /// Timestamp of creation
    pub created_at: i64,
    /// File size in bytes
    pub size_bytes: u64,
    /// Data hash for verification
    pub hash: String,
    /// Optional description
    pub description: String,
}

impl SnapshotHeader {
    pub fn new(sequence_number: u64, description: String, creator: String) -> Self {
        Self {
            magic: *SNAPSHOT_MAGIC,
            version: SNAPSHOT_VERSION,
            created_at: chrono::Utc::now().timestamp(),
            sequence_number,
            data_hash: [0u8; 32],
            data_size: 0,
            description,
            creator,
        }
    }

    pub fn verify_magic(&self) -> bool {
        &self.magic == SNAPSHOT_MAGIC
    }

    pub fn verify_version(&self) -> bool {
        self.version == SNAPSHOT_VERSION
    }
}

impl Default for MarketEngineSnapshot {
    fn default() -> Self {
        Self {
            orders: Vec::new(),
            order_books: Vec::new(),
            positions: Vec::new(),
            recent_trades: Vec::new(),
            sequence_number: 0,
        }
    }
}

impl Default for ComplianceSnapshot {
    fn default() -> Self {
        Self {
            policy_version: 0,
            policy_json: "{}".to_string(),
            attestations: Vec::new(),
        }
    }
}

impl Default for SystemSnapshot {
    fn default() -> Self {
        Self {
            header: SnapshotHeader::new(0, "default".to_string(), "system".to_string()),
            surfaces: Vec::new(),
            market_engine: MarketEngineSnapshot::default(),
            compliance: ComplianceSnapshot::default(),
            hedgers: Vec::new(),
            metadata: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_snapshot_header() {
        let header = SnapshotHeader::new(100, "test snapshot".to_string(), "test".to_string());

        assert!(header.verify_magic());
        assert!(header.verify_version());
        assert_eq!(header.sequence_number, 100);
    }

    #[test]
    fn test_rkyv_serialization() {
        let snapshot = SystemSnapshot::default();

        // Serialize with rkyv
        let bytes = rkyv::to_bytes::<_, 256>(&snapshot).unwrap();

        // Verify we can access archived data
        let archived = rkyv::check_archived_root::<SystemSnapshot>(&bytes).unwrap();
        assert_eq!(archived.header.version, SNAPSHOT_VERSION);
    }

    #[test]
    fn test_order_snapshot() {
        let order = SnapshotOrder {
            id: [0u8; 16],
            surface_id: "TEST-SURFACE".to_string(),
            hedger_id: "hedger-1".to_string(),
            side: 0,
            order_type: 1,
            quantity: 100,
            price: Some(5000),
            timestamp: chrono::Utc::now().timestamp(),
            status: 0,
            filled_quantity: 0,
            type_data: vec![],
        };

        let bytes = rkyv::to_bytes::<_, 256>(&order).unwrap();
        let archived = rkyv::check_archived_root::<SnapshotOrder>(&bytes).unwrap();

        assert_eq!(archived.quantity, 100);
        assert_eq!(archived.surface_id.as_str(), "TEST-SURFACE");
    }
}
