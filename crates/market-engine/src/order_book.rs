use eventindex_shared::types::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Key for identifying a specific market within a surface
/// Markets are segmented by instrument type (interval range or edge strike)
#[derive(Debug, Clone, Hash, Eq, PartialEq, Serialize, Deserialize)]
pub enum MarketKey {
    /// Standard limit/market orders (no specific interval/strike)
    Standard,
    /// Interval claim market with specific range
    IntervalClaim {
        lower_bound_cents: i64, // Using cents for hashability
        upper_bound_cents: i64,
    },
    /// Edge strike market with specific parameters
    EdgeStrike {
        threshold_cents: i64,
        direction: StrikeDirection,
    },
}

impl MarketKey {
    /// Create a market key from an order type
    pub fn from_order_type(order_type: &OrderType) -> Self {
        match order_type {
            OrderType::IntervalClaim { range } => MarketKey::IntervalClaim {
                lower_bound_cents: (range.lower_bound * 100.0) as i64,
                upper_bound_cents: (range.upper_bound * 100.0) as i64,
            },
            OrderType::EdgeStrike { strike } => MarketKey::EdgeStrike {
                threshold_cents: (strike.threshold * 100.0) as i64,
                direction: strike.direction.clone(),
            },
            OrderType::Market | OrderType::Limit => MarketKey::Standard,
        }
    }
}

/// Price-level entry in the order book
#[derive(Debug, Clone, Default)]
pub struct PriceLevel {
    pub orders: Vec<Order>,
    pub total_quantity: u64,
}

impl PriceLevel {
    pub fn new() -> Self {
        Self {
            orders: Vec::new(),
            total_quantity: 0,
        }
    }

    pub fn add(&mut self, order: Order) {
        self.total_quantity += order.quantity;
        self.orders.push(order);
    }

    pub fn remove(&mut self, order_id: &OrderId) -> Option<Order> {
        if let Some(pos) = self.orders.iter().position(|o| o.id == *order_id) {
            let order = self.orders.remove(pos);
            self.total_quantity = self.total_quantity.saturating_sub(order.quantity);
            return Some(order);
        }
        None
    }

    pub fn is_empty(&self) -> bool {
        self.orders.is_empty()
    }
}

/// Single-sided order book (bids or asks)
#[derive(Debug, Clone)]
pub struct HalfBook {
    pub levels: BTreeMap<u64, PriceLevel>, // price -> level
}

impl HalfBook {
    pub fn new() -> Self {
        Self {
            levels: BTreeMap::new(),
        }
    }

    pub fn add_order(&mut self, order: Order) {
        let price = order.price.unwrap_or(0);
        self.levels
            .entry(price)
            .or_insert_with(PriceLevel::new)
            .add(order);
    }

    pub fn remove_order(&mut self, order_id: &OrderId) -> Option<Order> {
        for (price, level) in self.levels.iter_mut() {
            if let Some(order) = level.remove(order_id) {
                let _price = *price;
                // Clean up empty levels
                if level.is_empty() {
                    // Can't remove during iteration, mark for later
                }
                return Some(order);
            }
        }
        None
    }

    /// Remove empty price levels
    pub fn cleanup(&mut self) {
        self.levels.retain(|_, level| !level.is_empty());
    }

    pub fn best_price(&self, ascending: bool) -> Option<u64> {
        if ascending {
            self.levels.keys().next().copied()
        } else {
            self.levels.keys().rev().next().copied()
        }
    }

    pub fn total_depth(&self) -> u64 {
        self.levels.values().map(|l| l.total_quantity).sum()
    }

    pub fn level_count(&self) -> usize {
        self.levels.len()
    }
}

impl Default for HalfBook {
    fn default() -> Self {
        Self::new()
    }
}

/// Market-specific order book (handles one instrument within a surface)
#[derive(Debug, Clone)]
pub struct MarketOrderBook {
    pub market_key: MarketKey,
    pub bids: HalfBook,
    pub asks: HalfBook,
}

impl MarketOrderBook {
    pub fn new(market_key: MarketKey) -> Self {
        Self {
            market_key,
            bids: HalfBook::new(),
            asks: HalfBook::new(),
        }
    }

    pub fn add_order(&mut self, order: Order) {
        match order.side {
            OrderSide::Buy => self.bids.add_order(order),
            OrderSide::Sell => self.asks.add_order(order),
        }
    }

    pub fn remove_order(&mut self, order_id: &OrderId) -> Option<Order> {
        if let Some(order) = self.bids.remove_order(order_id) {
            self.bids.cleanup();
            return Some(order);
        }
        if let Some(order) = self.asks.remove_order(order_id) {
            self.asks.cleanup();
            return Some(order);
        }
        None
    }

    pub fn best_bid(&self) -> Option<u64> {
        self.bids.best_price(false) // Descending - highest first
    }

    pub fn best_ask(&self) -> Option<u64> {
        self.asks.best_price(true) // Ascending - lowest first
    }

    pub fn spread(&self) -> Option<u64> {
        match (self.best_bid(), self.best_ask()) {
            (Some(bid), Some(ask)) => Some(ask.saturating_sub(bid)),
            _ => None,
        }
    }

    pub fn mid_price(&self) -> Option<f64> {
        match (self.best_bid(), self.best_ask()) {
            (Some(bid), Some(ask)) => Some((bid as f64 + ask as f64) / 2.0),
            _ => None,
        }
    }
}

/// Order book for a specific surface, containing multiple markets
/// (interval claims at different ranges, edge strikes at different thresholds)
#[derive(Debug, Clone)]
pub struct OrderBook {
    pub surface_id: SurfaceId,
    /// Markets keyed by instrument type
    markets: HashMap<MarketKey, MarketOrderBook>,
    /// Legacy flat structure for backward compatibility
    pub bids: BTreeMap<u64, Vec<Order>>,
    pub asks: BTreeMap<u64, Vec<Order>>,
}

impl OrderBook {
    pub fn new(surface_id: SurfaceId) -> Self {
        Self {
            surface_id,
            markets: HashMap::new(),
            bids: BTreeMap::new(),
            asks: BTreeMap::new(),
        }
    }

    /// Add an order to the appropriate market
    pub fn add_order(&mut self, order: Order) {
        let market_key = MarketKey::from_order_type(&order.order_type);
        let price = order.price.unwrap_or(0);

        // Add to segmented market
        self.markets
            .entry(market_key)
            .or_insert_with(|| MarketOrderBook::new(MarketKey::from_order_type(&order.order_type)))
            .add_order(order.clone());

        // Also maintain legacy flat structure for backward compatibility
        match order.side {
            OrderSide::Buy => {
                self.bids.entry(price).or_insert_with(Vec::new).push(order);
            }
            OrderSide::Sell => {
                self.asks.entry(price).or_insert_with(Vec::new).push(order);
            }
        }
    }

    /// Remove an order by ID (searches all markets)
    pub fn remove_order(&mut self, order_id: &OrderId) -> Option<Order> {
        // Search in segmented markets
        for (_, market) in self.markets.iter_mut() {
            if let Some(order) = market.remove_order(order_id) {
                // Also remove from legacy structure
                self.remove_from_legacy(order_id);
                return Some(order);
            }
        }

        // Fallback: search in legacy structure
        self.remove_from_legacy(order_id)
    }

    fn remove_from_legacy(&mut self, order_id: &OrderId) -> Option<Order> {
        // Search bids
        for (price, orders) in self.bids.iter_mut() {
            if let Some(pos) = orders.iter().position(|o| o.id == *order_id) {
                let order = orders.remove(pos);
                if orders.is_empty() {
                    let _price = *price;
                    // Will clean up later
                }
                return Some(order);
            }
        }

        // Search asks
        for (_price, orders) in self.asks.iter_mut() {
            if let Some(pos) = orders.iter().position(|o| o.id == *order_id) {
                let order = orders.remove(pos);
                return Some(order);
            }
        }

        // Clean up empty levels
        self.bids.retain(|_, orders| !orders.is_empty());
        self.asks.retain(|_, orders| !orders.is_empty());

        None
    }

    /// Get market for a specific instrument type
    pub fn get_market(&self, market_key: &MarketKey) -> Option<&MarketOrderBook> {
        self.markets.get(market_key)
    }

    /// Get mutable market for a specific instrument type
    pub fn get_market_mut(&mut self, market_key: &MarketKey) -> Option<&mut MarketOrderBook> {
        self.markets.get_mut(market_key)
    }

    /// Get or create market for a specific instrument type
    pub fn get_or_create_market(&mut self, market_key: MarketKey) -> &mut MarketOrderBook {
        self.markets
            .entry(market_key.clone())
            .or_insert_with(|| MarketOrderBook::new(market_key))
    }

    /// List all active markets in this order book
    pub fn list_markets(&self) -> Vec<&MarketKey> {
        self.markets.keys().collect()
    }

    /// Get best bid across all markets (legacy)
    pub fn get_best_bid(&self) -> Option<&Order> {
        self.bids
            .iter()
            .rev()
            .find_map(|(_, orders)| orders.first())
    }

    /// Get best ask across all markets (legacy)
    pub fn get_best_ask(&self) -> Option<&Order> {
        self.asks.iter().find_map(|(_, orders)| orders.first())
    }

    /// Get total order count
    pub fn order_count(&self) -> usize {
        self.bids.values().map(|v| v.len()).sum::<usize>()
            + self.asks.values().map(|v| v.len()).sum::<usize>()
    }

    /// Get order book summary
    pub fn summary(&self) -> OrderBookSummary {
        OrderBookSummary {
            surface_id: self.surface_id.clone(),
            bid_levels: self.bids.len(),
            ask_levels: self.asks.len(),
            total_bid_quantity: self
                .bids
                .values()
                .flat_map(|v| v.iter())
                .map(|o| o.quantity)
                .sum(),
            total_ask_quantity: self
                .asks
                .values()
                .flat_map(|v| v.iter())
                .map(|o| o.quantity)
                .sum(),
            market_count: self.markets.len(),
            best_bid: self.bids.keys().rev().next().copied(),
            best_ask: self.asks.keys().next().copied(),
        }
    }
}

/// Order book summary statistics
#[derive(Debug, Clone)]
pub struct OrderBookSummary {
    pub surface_id: SurfaceId,
    pub bid_levels: usize,
    pub ask_levels: usize,
    pub total_bid_quantity: u64,
    pub total_ask_quantity: u64,
    pub market_count: usize,
    pub best_bid: Option<u64>,
    pub best_ask: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use uuid::Uuid;

    fn create_test_order(side: OrderSide, price: u64, quantity: u64) -> Order {
        Order {
            id: Uuid::new_v4(),
            surface_id: "TEST".to_string(),
            hedger_id: "hedger1".to_string(),
            side,
            order_type: OrderType::Limit,
            quantity,
            price: Some(price),
            timestamp: Utc::now(),
            status: OrderStatus::Pending,
        }
    }

    fn create_interval_order(side: OrderSide, price: u64, lower: f64, upper: f64) -> Order {
        Order {
            id: Uuid::new_v4(),
            surface_id: "TEST".to_string(),
            hedger_id: "hedger1".to_string(),
            side,
            order_type: OrderType::IntervalClaim {
                range: IntervalRange {
                    lower_bound: lower,
                    upper_bound: upper,
                    description: format!("{}-{}", lower, upper),
                },
            },
            quantity: 10,
            price: Some(price),
            timestamp: Utc::now(),
            status: OrderStatus::Pending,
        }
    }

    fn create_edge_strike_order(
        side: OrderSide,
        price: u64,
        threshold: f64,
        direction: StrikeDirection,
    ) -> Order {
        Order {
            id: Uuid::new_v4(),
            surface_id: "TEST".to_string(),
            hedger_id: "hedger1".to_string(),
            side,
            order_type: OrderType::EdgeStrike {
                strike: EdgeStrike {
                    threshold,
                    direction,
                    description: format!("{:?} {}", direction, threshold),
                },
            },
            quantity: 10,
            price: Some(price),
            timestamp: Utc::now(),
            status: OrderStatus::Pending,
        }
    }

    #[test]
    fn test_market_key_creation() {
        let limit_order = create_test_order(OrderSide::Buy, 100, 10);
        assert_eq!(
            MarketKey::from_order_type(&limit_order.order_type),
            MarketKey::Standard
        );

        let interval_order = create_interval_order(OrderSide::Buy, 100, 0.0, 100.0);
        match MarketKey::from_order_type(&interval_order.order_type) {
            MarketKey::IntervalClaim {
                lower_bound_cents,
                upper_bound_cents,
            } => {
                assert_eq!(lower_bound_cents, 0);
                assert_eq!(upper_bound_cents, 10000);
            }
            _ => panic!("Expected IntervalClaim"),
        }

        let edge_order =
            create_edge_strike_order(OrderSide::Buy, 100, 50.0, StrikeDirection::Above);
        match MarketKey::from_order_type(&edge_order.order_type) {
            MarketKey::EdgeStrike {
                threshold_cents,
                direction,
            } => {
                assert_eq!(threshold_cents, 5000);
                assert_eq!(direction, StrikeDirection::Above);
            }
            _ => panic!("Expected EdgeStrike"),
        }
    }

    #[test]
    fn test_order_book_add_and_remove() {
        let mut book = OrderBook::new("TEST".to_string());

        let order = create_test_order(OrderSide::Buy, 100, 10);
        let order_id = order.id;

        book.add_order(order);
        assert_eq!(book.order_count(), 1);

        let removed = book.remove_order(&order_id);
        assert!(removed.is_some());
        assert_eq!(book.order_count(), 0);
    }

    #[test]
    fn test_market_segmentation() {
        let mut book = OrderBook::new("TEST".to_string());

        // Add orders for different markets
        let standard_order = create_test_order(OrderSide::Buy, 100, 10);
        let interval_order_1 = create_interval_order(OrderSide::Buy, 50, 0.0, 50.0);
        let interval_order_2 = create_interval_order(OrderSide::Buy, 60, 50.0, 100.0);
        let edge_order =
            create_edge_strike_order(OrderSide::Sell, 40, 75.0, StrikeDirection::Above);

        book.add_order(standard_order);
        book.add_order(interval_order_1);
        book.add_order(interval_order_2);
        book.add_order(edge_order);

        // Should have 4 different markets
        assert_eq!(book.markets.len(), 4);
        assert_eq!(book.order_count(), 4);

        // Check specific markets
        let standard_market = book.get_market(&MarketKey::Standard);
        assert!(standard_market.is_some());

        let interval_market = book.get_market(&MarketKey::IntervalClaim {
            lower_bound_cents: 0,
            upper_bound_cents: 5000,
        });
        assert!(interval_market.is_some());
    }

    #[test]
    fn test_order_book_summary() {
        let mut book = OrderBook::new("TEST".to_string());

        book.add_order(create_test_order(OrderSide::Buy, 100, 10));
        book.add_order(create_test_order(OrderSide::Buy, 99, 20));
        book.add_order(create_test_order(OrderSide::Sell, 101, 15));

        let summary = book.summary();
        assert_eq!(summary.bid_levels, 2);
        assert_eq!(summary.ask_levels, 1);
        assert_eq!(summary.total_bid_quantity, 30);
        assert_eq!(summary.total_ask_quantity, 15);
        assert_eq!(summary.best_bid, Some(100));
        assert_eq!(summary.best_ask, Some(101));
    }

    #[test]
    fn test_half_book_operations() {
        let mut half = HalfBook::new();

        let order1 = create_test_order(OrderSide::Buy, 100, 10);
        let order2 = create_test_order(OrderSide::Buy, 100, 20);
        let order3 = create_test_order(OrderSide::Buy, 99, 15);
        let id1 = order1.id;

        half.add_order(order1);
        half.add_order(order2);
        half.add_order(order3);

        assert_eq!(half.level_count(), 2);
        assert_eq!(half.total_depth(), 45);
        assert_eq!(half.best_price(false), Some(100)); // Descending

        // Remove order
        let removed = half.remove_order(&id1);
        assert!(removed.is_some());
        half.cleanup();

        assert_eq!(half.total_depth(), 35);
    }
}
