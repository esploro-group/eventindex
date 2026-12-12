use anyhow::{anyhow, Result};
use eventindex_shared::types::*;
use sled::{Db, Tree};
use std::path::Path;
use tracing::{debug, info, warn};

/// Storage keys for different data types
const ORDERS_TREE: &str = "orders";
const TRADES_TREE: &str = "trades";
const POSITIONS_TREE: &str = "positions";
const ORDER_BOOKS_TREE: &str = "order_books";
const METADATA_TREE: &str = "metadata";

/// Sled-backed storage for market engine data
pub struct MarketStorage {
    db: Db,
    orders: Tree,
    trades: Tree,
    positions: Tree,
    order_books: Tree,
    metadata: Tree,
}

impl MarketStorage {
    /// Open or create a new storage database at the given path
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        let db = sled::open(path.as_ref())
            .map_err(|e| anyhow!("Failed to open sled database: {}", e))?;

        let orders = db
            .open_tree(ORDERS_TREE)
            .map_err(|e| anyhow!("Failed to open orders tree: {}", e))?;
        let trades = db
            .open_tree(TRADES_TREE)
            .map_err(|e| anyhow!("Failed to open trades tree: {}", e))?;
        let positions = db
            .open_tree(POSITIONS_TREE)
            .map_err(|e| anyhow!("Failed to open positions tree: {}", e))?;
        let order_books = db
            .open_tree(ORDER_BOOKS_TREE)
            .map_err(|e| anyhow!("Failed to open order_books tree: {}", e))?;
        let metadata = db
            .open_tree(METADATA_TREE)
            .map_err(|e| anyhow!("Failed to open metadata tree: {}", e))?;

        info!("Market storage opened at {:?}", path.as_ref());

        Ok(Self {
            db,
            orders,
            trades,
            positions,
            order_books,
            metadata,
        })
    }

    /// Create an in-memory temporary storage (useful for testing)
    pub fn open_temporary() -> Result<Self> {
        let config = sled::Config::new().temporary(true);
        let db = config
            .open()
            .map_err(|e| anyhow!("Failed to open temporary sled database: {}", e))?;

        let orders = db.open_tree(ORDERS_TREE)?;
        let trades = db.open_tree(TRADES_TREE)?;
        let positions = db.open_tree(POSITIONS_TREE)?;
        let order_books = db.open_tree(ORDER_BOOKS_TREE)?;
        let metadata = db.open_tree(METADATA_TREE)?;

        debug!("Temporary market storage created");

        Ok(Self {
            db,
            orders,
            trades,
            positions,
            order_books,
            metadata,
        })
    }

    // =====================
    // Order operations
    // =====================

    /// Store an order
    pub fn store_order(&self, order: &Order) -> Result<()> {
        let key = order.id.as_bytes();
        let value =
            bincode::serialize(order).map_err(|e| anyhow!("Failed to serialize order: {}", e))?;

        self.orders
            .insert(key, value)
            .map_err(|e| anyhow!("Failed to store order: {}", e))?;

        debug!(order_id = %order.id, "Order stored");
        Ok(())
    }

    /// Get an order by ID
    pub fn get_order(&self, order_id: &OrderId) -> Result<Option<Order>> {
        let key = order_id.as_bytes();

        match self.orders.get(key)? {
            Some(value) => {
                let order: Order = bincode::deserialize(&value)
                    .map_err(|e| anyhow!("Failed to deserialize order: {}", e))?;
                Ok(Some(order))
            }
            None => Ok(None),
        }
    }

    /// Update an order
    pub fn update_order(&self, order: &Order) -> Result<()> {
        self.store_order(order)
    }

    /// Delete an order
    pub fn delete_order(&self, order_id: &OrderId) -> Result<Option<Order>> {
        let key = order_id.as_bytes();

        match self.orders.remove(key)? {
            Some(value) => {
                let order: Order = bincode::deserialize(&value)
                    .map_err(|e| anyhow!("Failed to deserialize order: {}", e))?;
                debug!(order_id = %order_id, "Order deleted");
                Ok(Some(order))
            }
            None => Ok(None),
        }
    }

    /// Get all orders for a surface
    pub fn get_orders_by_surface(&self, surface_id: &SurfaceId) -> Result<Vec<Order>> {
        let mut orders = Vec::new();

        for result in self.orders.iter() {
            let (_, value) = result?;
            let order: Order = bincode::deserialize(&value)?;
            if order.surface_id == *surface_id {
                orders.push(order);
            }
        }

        Ok(orders)
    }

    /// Get all orders for a hedger
    pub fn get_orders_by_hedger(&self, hedger_id: &HedgerId) -> Result<Vec<Order>> {
        let mut orders = Vec::new();

        for result in self.orders.iter() {
            let (_, value) = result?;
            let order: Order = bincode::deserialize(&value)?;
            if order.hedger_id == *hedger_id {
                orders.push(order);
            }
        }

        Ok(orders)
    }

    /// Get active (pending or partially filled) orders
    pub fn get_active_orders(&self) -> Result<Vec<Order>> {
        let mut orders = Vec::new();

        for result in self.orders.iter() {
            let (_, value) = result?;
            let order: Order = bincode::deserialize(&value)?;
            match order.status {
                OrderStatus::Pending | OrderStatus::PartiallyFilled { .. } => {
                    orders.push(order);
                }
                _ => {}
            }
        }

        Ok(orders)
    }

    // =====================
    // Trade operations
    // =====================

    /// Store a trade
    pub fn store_trade(&self, trade: &Trade) -> Result<()> {
        let key = trade.id.as_bytes();
        let value =
            bincode::serialize(trade).map_err(|e| anyhow!("Failed to serialize trade: {}", e))?;

        self.trades
            .insert(key, value)
            .map_err(|e| anyhow!("Failed to store trade: {}", e))?;

        debug!(trade_id = %trade.id, "Trade stored");
        Ok(())
    }

    /// Get a trade by ID
    pub fn get_trade(&self, trade_id: &uuid::Uuid) -> Result<Option<Trade>> {
        let key = trade_id.as_bytes();

        match self.trades.get(key)? {
            Some(value) => {
                let trade: Trade = bincode::deserialize(&value)
                    .map_err(|e| anyhow!("Failed to deserialize trade: {}", e))?;
                Ok(Some(trade))
            }
            None => Ok(None),
        }
    }

    /// Get all trades for a surface
    pub fn get_trades_by_surface(&self, surface_id: &SurfaceId) -> Result<Vec<Trade>> {
        let mut trades = Vec::new();

        for result in self.trades.iter() {
            let (_, value) = result?;
            let trade: Trade = bincode::deserialize(&value)?;
            if trade.surface_id == *surface_id {
                trades.push(trade);
            }
        }

        Ok(trades)
    }

    /// Get trades for an order
    pub fn get_trades_by_order(&self, order_id: &OrderId) -> Result<Vec<Trade>> {
        let mut trades = Vec::new();

        for result in self.trades.iter() {
            let (_, value) = result?;
            let trade: Trade = bincode::deserialize(&value)?;
            if trade.buyer_order_id == *order_id || trade.seller_order_id == *order_id {
                trades.push(trade);
            }
        }

        Ok(trades)
    }

    // =====================
    // Position operations
    // =====================

    /// Store a position
    pub fn store_position(&self, position: &Position) -> Result<()> {
        let key = format!("{}:{}", position.hedger_id, position.surface_id);
        let value = bincode::serialize(position)
            .map_err(|e| anyhow!("Failed to serialize position: {}", e))?;

        self.positions
            .insert(key.as_bytes(), value)
            .map_err(|e| anyhow!("Failed to store position: {}", e))?;

        debug!(hedger_id = %position.hedger_id, surface_id = %position.surface_id, "Position stored");
        Ok(())
    }

    /// Get a position
    pub fn get_position(
        &self,
        hedger_id: &HedgerId,
        surface_id: &SurfaceId,
    ) -> Result<Option<Position>> {
        let key = format!("{}:{}", hedger_id, surface_id);

        match self.positions.get(key.as_bytes())? {
            Some(value) => {
                let position: Position = bincode::deserialize(&value)
                    .map_err(|e| anyhow!("Failed to deserialize position: {}", e))?;
                Ok(Some(position))
            }
            None => Ok(None),
        }
    }

    /// Get all positions for a hedger
    pub fn get_positions_by_hedger(&self, hedger_id: &HedgerId) -> Result<Vec<Position>> {
        let prefix = format!("{}:", hedger_id);
        let mut positions = Vec::new();

        for result in self.positions.scan_prefix(prefix.as_bytes()) {
            let (_, value) = result?;
            let position: Position = bincode::deserialize(&value)?;
            positions.push(position);
        }

        Ok(positions)
    }

    /// Get all positions for a surface
    pub fn get_positions_by_surface(&self, surface_id: &SurfaceId) -> Result<Vec<Position>> {
        let mut positions = Vec::new();

        for result in self.positions.iter() {
            let (_, value) = result?;
            let position: Position = bincode::deserialize(&value)?;
            if position.surface_id == *surface_id {
                positions.push(position);
            }
        }

        Ok(positions)
    }

    // =====================
    // Metadata operations
    // =====================

    /// Store metadata
    pub fn set_metadata(&self, key: &str, value: &[u8]) -> Result<()> {
        self.metadata.insert(key.as_bytes(), value)?;
        Ok(())
    }

    /// Get metadata
    pub fn get_metadata(&self, key: &str) -> Result<Option<Vec<u8>>> {
        Ok(self.metadata.get(key.as_bytes())?.map(|v| v.to_vec()))
    }

    /// Get the last sequence number (for replay)
    pub fn get_sequence_number(&self) -> Result<u64> {
        match self.get_metadata("sequence_number")? {
            Some(bytes) => {
                let seq: u64 = bincode::deserialize(&bytes)?;
                Ok(seq)
            }
            None => Ok(0),
        }
    }

    /// Set the sequence number
    pub fn set_sequence_number(&self, seq: u64) -> Result<()> {
        let bytes = bincode::serialize(&seq)?;
        self.set_metadata("sequence_number", &bytes)
    }

    /// Increment and get next sequence number
    pub fn next_sequence_number(&self) -> Result<u64> {
        let current = self.get_sequence_number()?;
        let next = current + 1;
        self.set_sequence_number(next)?;
        Ok(next)
    }

    // =====================
    // Utility operations
    // =====================

    /// Flush all pending writes to disk
    pub fn flush(&self) -> Result<()> {
        self.db
            .flush()
            .map_err(|e| anyhow!("Failed to flush database: {}", e))?;
        debug!("Database flushed");
        Ok(())
    }

    /// Get database statistics
    pub fn stats(&self) -> StorageStats {
        StorageStats {
            order_count: self.orders.len(),
            trade_count: self.trades.len(),
            position_count: self.positions.len(),
            db_size_on_disk: self.db.size_on_disk().unwrap_or(0),
        }
    }

    /// Clear all data (use with caution!)
    pub fn clear_all(&self) -> Result<()> {
        warn!("Clearing all market storage data");
        self.orders.clear()?;
        self.trades.clear()?;
        self.positions.clear()?;
        self.order_books.clear()?;
        self.metadata.clear()?;
        self.flush()?;
        Ok(())
    }
}

/// Storage statistics
#[derive(Debug, Clone)]
pub struct StorageStats {
    pub order_count: usize,
    pub trade_count: usize,
    pub position_count: usize,
    pub db_size_on_disk: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use uuid::Uuid;

    fn create_test_order() -> Order {
        Order {
            id: Uuid::new_v4(),
            surface_id: "TEST-SURFACE".to_string(),
            hedger_id: "hedger1".to_string(),
            side: OrderSide::Buy,
            order_type: OrderType::Limit,
            quantity: 100,
            price: Some(1000),
            timestamp: Utc::now(),
            status: OrderStatus::Pending,
        }
    }

    fn create_test_trade(buyer_id: OrderId, seller_id: OrderId) -> Trade {
        Trade {
            id: Uuid::new_v4(),
            surface_id: "TEST-SURFACE".to_string(),
            buyer_order_id: buyer_id,
            seller_order_id: seller_id,
            price: 1000,
            quantity: 50,
            timestamp: Utc::now(),
        }
    }

    fn create_test_position() -> Position {
        Position {
            hedger_id: "hedger1".to_string(),
            surface_id: "TEST-SURFACE".to_string(),
            position_type: PositionType::IntervalClaim {
                range: IntervalRange {
                    lower_bound: 0.0,
                    upper_bound: 100.0,
                    description: "Test range".to_string(),
                },
            },
            quantity: 100,
            average_price: 50.0,
            unrealized_pnl: 0.0,
            last_updated: Utc::now(),
        }
    }

    #[test]
    fn test_temporary_storage() {
        let storage = MarketStorage::open_temporary().unwrap();
        assert_eq!(storage.stats().order_count, 0);
    }

    #[test]
    fn test_order_crud() {
        let storage = MarketStorage::open_temporary().unwrap();
        let order = create_test_order();

        // Create
        storage.store_order(&order).unwrap();

        // Read
        let retrieved = storage.get_order(&order.id).unwrap();
        assert!(retrieved.is_some());
        let retrieved = retrieved.unwrap();
        assert_eq!(retrieved.id, order.id);
        assert_eq!(retrieved.quantity, order.quantity);

        // Update
        let mut updated_order = order.clone();
        updated_order.status = OrderStatus::Filled;
        storage.update_order(&updated_order).unwrap();

        let retrieved = storage.get_order(&order.id).unwrap().unwrap();
        assert_eq!(retrieved.status, OrderStatus::Filled);

        // Delete
        let deleted = storage.delete_order(&order.id).unwrap();
        assert!(deleted.is_some());

        let not_found = storage.get_order(&order.id).unwrap();
        assert!(not_found.is_none());
    }

    #[test]
    fn test_trade_storage() {
        let storage = MarketStorage::open_temporary().unwrap();

        let buyer_id = Uuid::new_v4();
        let seller_id = Uuid::new_v4();
        let trade = create_test_trade(buyer_id, seller_id);

        storage.store_trade(&trade).unwrap();

        let retrieved = storage.get_trade(&trade.id).unwrap();
        assert!(retrieved.is_some());

        let trades = storage
            .get_trades_by_surface(&"TEST-SURFACE".to_string())
            .unwrap();
        assert_eq!(trades.len(), 1);
    }

    #[test]
    fn test_position_storage() {
        let storage = MarketStorage::open_temporary().unwrap();
        let position = create_test_position();

        storage.store_position(&position).unwrap();

        let retrieved = storage
            .get_position(&position.hedger_id, &position.surface_id)
            .unwrap();
        assert!(retrieved.is_some());
        let retrieved = retrieved.unwrap();
        assert_eq!(retrieved.quantity, 100);

        let positions = storage
            .get_positions_by_hedger(&"hedger1".to_string())
            .unwrap();
        assert_eq!(positions.len(), 1);
    }

    #[test]
    fn test_sequence_numbers() {
        let storage = MarketStorage::open_temporary().unwrap();

        assert_eq!(storage.get_sequence_number().unwrap(), 0);

        let seq1 = storage.next_sequence_number().unwrap();
        assert_eq!(seq1, 1);

        let seq2 = storage.next_sequence_number().unwrap();
        assert_eq!(seq2, 2);
    }

    #[test]
    fn test_queries_by_surface() {
        let storage = MarketStorage::open_temporary().unwrap();

        // Create orders for different surfaces
        let mut order1 = create_test_order();
        order1.surface_id = "SURFACE-A".to_string();

        let mut order2 = create_test_order();
        order2.surface_id = "SURFACE-B".to_string();

        let mut order3 = create_test_order();
        order3.surface_id = "SURFACE-A".to_string();

        storage.store_order(&order1).unwrap();
        storage.store_order(&order2).unwrap();
        storage.store_order(&order3).unwrap();

        let surface_a_orders = storage
            .get_orders_by_surface(&"SURFACE-A".to_string())
            .unwrap();
        assert_eq!(surface_a_orders.len(), 2);

        let surface_b_orders = storage
            .get_orders_by_surface(&"SURFACE-B".to_string())
            .unwrap();
        assert_eq!(surface_b_orders.len(), 1);
    }

    #[test]
    fn test_active_orders_filter() {
        let storage = MarketStorage::open_temporary().unwrap();

        let mut pending_order = create_test_order();
        pending_order.status = OrderStatus::Pending;

        let mut filled_order = create_test_order();
        filled_order.status = OrderStatus::Filled;

        let mut partial_order = create_test_order();
        partial_order.status = OrderStatus::PartiallyFilled {
            filled_quantity: 50,
        };

        storage.store_order(&pending_order).unwrap();
        storage.store_order(&filled_order).unwrap();
        storage.store_order(&partial_order).unwrap();

        let active = storage.get_active_orders().unwrap();
        assert_eq!(active.len(), 2); // pending + partially filled
    }
}
