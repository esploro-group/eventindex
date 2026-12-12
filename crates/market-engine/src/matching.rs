use crate::order_book::OrderBook;
use chrono::Utc;
use eventindex_shared::types::*;
use std::collections::HashMap;
use tracing::{debug, info};
use uuid::Uuid;

/// Result of order submission to the matching engine
#[derive(Debug, Clone)]
pub struct OrderResult {
    pub order_id: OrderId,
    pub trades: Vec<Trade>,
    pub remaining_quantity: u64,
    pub status: OrderStatus,
}

/// Price-time priority matching engine implementation
pub struct MatchingEngine {
    order_books: HashMap<SurfaceId, OrderBook>,
    orders: HashMap<OrderId, Order>,
    positions: HashMap<(HedgerId, SurfaceId), Position>,
}

impl MatchingEngine {
    pub fn new() -> Self {
        Self {
            order_books: HashMap::new(),
            orders: HashMap::new(),
            positions: HashMap::new(),
        }
    }

    /// Submit a new order to the matching engine
    pub fn add_order(&mut self, mut order: Order) -> OrderResult {
        let order_id = order.id;

        debug!(
            order_id = %order_id,
            surface_id = %order.surface_id,
            side = ?order.side,
            quantity = order.quantity,
            price = ?order.price,
            "Processing new order"
        );

        // Try to match the order (this modifies order.quantity to remaining)
        let trades = self.try_match_order(&mut order);
        let filled_quantity: u64 = trades.iter().map(|t| t.quantity).sum();
        let remaining_quantity = order.quantity; // Already updated by try_match_order

        // Update order status based on fill
        order.status = if remaining_quantity == 0 {
            OrderStatus::Filled
        } else if filled_quantity > 0 {
            OrderStatus::PartiallyFilled { filled_quantity }
        } else {
            OrderStatus::Pending
        };

        // If not fully filled, add remaining to order book
        if remaining_quantity > 0 {
            let resting_order = order.clone();

            let order_book = self
                .order_books
                .entry(order.surface_id.clone())
                .or_insert_with(|| OrderBook::new(order.surface_id.clone()));
            order_book.add_order(resting_order.clone());
            self.orders.insert(order_id, resting_order);
        }

        // Update positions for completed trades
        for trade in &trades {
            self.update_positions(trade);
        }

        info!(
            order_id = %order_id,
            trades_count = trades.len(),
            filled_quantity = filled_quantity,
            remaining_quantity = remaining_quantity,
            "Order processed"
        );

        OrderResult {
            order_id,
            trades,
            remaining_quantity,
            status: order.status.clone(),
        }
    }

    /// Cancel an existing order
    pub fn cancel_order(&mut self, surface_id: &SurfaceId, order_id: &OrderId) -> Option<Order> {
        if let Some(order_book) = self.order_books.get_mut(surface_id) {
            if let Some(mut order) = order_book.remove_order(order_id) {
                order.status = OrderStatus::Cancelled;
                self.orders.remove(order_id);
                info!(order_id = %order_id, "Order cancelled");
                return Some(order);
            }
        }
        None
    }

    /// Get an order by ID
    pub fn get_order(&self, order_id: &OrderId) -> Option<&Order> {
        self.orders.get(order_id)
    }

    /// Get order book for a surface
    pub fn get_order_book(&self, surface_id: &SurfaceId) -> Option<&OrderBook> {
        self.order_books.get(surface_id)
    }

    /// Get position for a hedger on a surface
    pub fn get_position(&self, hedger_id: &HedgerId, surface_id: &SurfaceId) -> Option<&Position> {
        self.positions.get(&(hedger_id.clone(), surface_id.clone()))
    }

    /// Price-time priority matching algorithm
    fn try_match_order(&mut self, incoming_order: &mut Order) -> Vec<Trade> {
        let surface_id = incoming_order.surface_id.clone();
        let order_book = match self.order_books.get_mut(&surface_id) {
            Some(book) => book,
            None => return Vec::new(), // No order book = no matches
        };

        let (trades, filled_order_ids) = match incoming_order.side {
            OrderSide::Buy => {
                // Buy orders match against asks (sells) - lowest price first
                Self::match_buy_order_internal(order_book, incoming_order)
            }
            OrderSide::Sell => {
                // Sell orders match against bids (buys) - highest price first
                Self::match_sell_order_internal(order_book, incoming_order)
            }
        };

        // Remove filled orders from the orders map
        for order_id in filled_order_ids {
            self.orders.remove(&order_id);
        }

        trades
    }

    /// Match a buy order against the ask side (internal static method)
    fn match_buy_order_internal(
        order_book: &mut OrderBook,
        buy_order: &mut Order,
    ) -> (Vec<Trade>, Vec<OrderId>) {
        let mut trades = Vec::new();
        let mut prices_to_remove = Vec::new();
        let mut filled_order_ids = Vec::new();
        let mut remaining_quantity = buy_order.quantity;

        // Get the buy order's limit price (None for market order = match any price)
        let limit_price = buy_order.price;

        // Iterate asks from lowest price to highest (ascending order)
        for (&ask_price, orders) in order_book.asks.iter_mut() {
            // For limit orders, stop if ask price exceeds our limit
            if let Some(limit) = limit_price {
                if ask_price > limit {
                    break;
                }
            }

            let mut order_indices_to_remove = Vec::new();

            // Match against orders at this price level (time priority - first in queue)
            for (idx, resting_order) in orders.iter_mut().enumerate() {
                if remaining_quantity == 0 {
                    break;
                }

                // Calculate trade quantity
                let trade_quantity = remaining_quantity.min(resting_order.quantity);

                // Create trade
                let trade = Trade {
                    id: Uuid::new_v4(),
                    surface_id: buy_order.surface_id.clone(),
                    buyer_order_id: buy_order.id,
                    seller_order_id: resting_order.id,
                    price: ask_price,
                    quantity: trade_quantity,
                    timestamp: Utc::now(),
                };
                trades.push(trade);

                // Update quantities
                remaining_quantity -= trade_quantity;
                resting_order.quantity -= trade_quantity;

                // Mark fully filled orders for removal
                if resting_order.quantity == 0 {
                    order_indices_to_remove.push(idx);
                    filled_order_ids.push(resting_order.id);
                }
            }

            // Remove filled orders from this price level (reverse order to maintain indices)
            for idx in order_indices_to_remove.into_iter().rev() {
                orders.remove(idx);
            }

            // Mark empty price levels for removal
            if orders.is_empty() {
                prices_to_remove.push(ask_price);
            }

            if remaining_quantity == 0 {
                break;
            }
        }

        // Remove empty price levels
        for price in prices_to_remove {
            order_book.asks.remove(&price);
        }

        // Update incoming order's remaining quantity
        buy_order.quantity = remaining_quantity;

        (trades, filled_order_ids)
    }

    /// Match a sell order against the bid side (internal static method)
    fn match_sell_order_internal(
        order_book: &mut OrderBook,
        sell_order: &mut Order,
    ) -> (Vec<Trade>, Vec<OrderId>) {
        let mut trades = Vec::new();
        let mut prices_to_remove = Vec::new();
        let mut filled_order_ids = Vec::new();
        let mut remaining_quantity = sell_order.quantity;

        // Get the sell order's limit price (None for market order = match any price)
        let limit_price = sell_order.price;

        // Iterate bids from highest price to lowest (descending order)
        for (&bid_price, orders) in order_book.bids.iter_mut().rev() {
            // For limit orders, stop if bid price is below our limit
            if let Some(limit) = limit_price {
                if bid_price < limit {
                    break;
                }
            }

            let mut order_indices_to_remove = Vec::new();

            // Match against orders at this price level (time priority)
            for (idx, resting_order) in orders.iter_mut().enumerate() {
                if remaining_quantity == 0 {
                    break;
                }

                // Calculate trade quantity
                let trade_quantity = remaining_quantity.min(resting_order.quantity);

                // Create trade
                let trade = Trade {
                    id: Uuid::new_v4(),
                    surface_id: sell_order.surface_id.clone(),
                    buyer_order_id: resting_order.id,
                    seller_order_id: sell_order.id,
                    price: bid_price,
                    quantity: trade_quantity,
                    timestamp: Utc::now(),
                };
                trades.push(trade);

                // Update quantities
                remaining_quantity -= trade_quantity;
                resting_order.quantity -= trade_quantity;

                // Mark fully filled orders for removal
                if resting_order.quantity == 0 {
                    order_indices_to_remove.push(idx);
                    filled_order_ids.push(resting_order.id);
                }
            }

            // Remove filled orders from this price level (reverse order to maintain indices)
            for idx in order_indices_to_remove.into_iter().rev() {
                orders.remove(idx);
            }

            // Mark empty price levels for removal
            if orders.is_empty() {
                prices_to_remove.push(bid_price);
            }

            if remaining_quantity == 0 {
                break;
            }
        }

        // Remove empty price levels
        for price in prices_to_remove {
            order_book.bids.remove(&price);
        }

        // Update incoming order's remaining quantity
        sell_order.quantity = remaining_quantity;

        (trades, filled_order_ids)
    }

    /// Update positions based on a trade
    fn update_positions(&mut self, trade: &Trade) {
        // We need hedger IDs from the orders - look them up
        let buyer_hedger_id = self
            .orders
            .get(&trade.buyer_order_id)
            .map(|o| o.hedger_id.clone());
        let seller_hedger_id = self
            .orders
            .get(&trade.seller_order_id)
            .map(|o| o.hedger_id.clone());

        // Update buyer position (long)
        if let Some(hedger_id) = buyer_hedger_id {
            let key = (hedger_id.clone(), trade.surface_id.clone());
            let position = self.positions.entry(key).or_insert_with(|| Position {
                hedger_id: hedger_id.clone(),
                surface_id: trade.surface_id.clone(),
                position_type: PositionType::IntervalClaim {
                    range: IntervalRange {
                        lower_bound: 0.0,
                        upper_bound: 0.0,
                        description: "Default".to_string(),
                    },
                },
                quantity: 0,
                average_price: 0.0,
                unrealized_pnl: 0.0,
                last_updated: Utc::now(),
            });

            // Update average price
            let old_notional = position.quantity as f64 * position.average_price;
            let new_notional = trade.quantity as f64 * trade.price as f64;
            position.quantity += trade.quantity as i64;
            if position.quantity != 0 {
                position.average_price = (old_notional + new_notional) / position.quantity as f64;
            }
            position.last_updated = Utc::now();
        }

        // Update seller position (short)
        if let Some(hedger_id) = seller_hedger_id {
            let key = (hedger_id.clone(), trade.surface_id.clone());
            let position = self.positions.entry(key).or_insert_with(|| Position {
                hedger_id: hedger_id.clone(),
                surface_id: trade.surface_id.clone(),
                position_type: PositionType::IntervalClaim {
                    range: IntervalRange {
                        lower_bound: 0.0,
                        upper_bound: 0.0,
                        description: "Default".to_string(),
                    },
                },
                quantity: 0,
                average_price: 0.0,
                unrealized_pnl: 0.0,
                last_updated: Utc::now(),
            });

            // Update average price for short position
            let old_notional = position.quantity.abs() as f64 * position.average_price;
            let new_notional = trade.quantity as f64 * trade.price as f64;
            position.quantity -= trade.quantity as i64;
            if position.quantity != 0 {
                position.average_price =
                    (old_notional + new_notional) / position.quantity.abs() as f64;
            }
            position.last_updated = Utc::now();
        }
    }

    /// Get best bid price for a surface
    pub fn get_best_bid(&self, surface_id: &SurfaceId) -> Option<u64> {
        self.order_books
            .get(surface_id)?
            .bids
            .keys()
            .rev()
            .next()
            .copied()
    }

    /// Get best ask price for a surface
    pub fn get_best_ask(&self, surface_id: &SurfaceId) -> Option<u64> {
        self.order_books
            .get(surface_id)?
            .asks
            .keys()
            .next()
            .copied()
    }

    /// Get the mid price for a surface
    pub fn get_mid_price(&self, surface_id: &SurfaceId) -> Option<f64> {
        let best_bid = self.get_best_bid(surface_id)? as f64;
        let best_ask = self.get_best_ask(surface_id)? as f64;
        Some((best_bid + best_ask) / 2.0)
    }

    /// Get the spread for a surface
    pub fn get_spread(&self, surface_id: &SurfaceId) -> Option<u64> {
        let best_bid = self.get_best_bid(surface_id)?;
        let best_ask = self.get_best_ask(surface_id)?;
        Some(best_ask.saturating_sub(best_bid))
    }
}

impl Default for MatchingEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_order(
        side: OrderSide,
        price: Option<u64>,
        quantity: u64,
        hedger_id: &str,
    ) -> Order {
        Order {
            id: Uuid::new_v4(),
            surface_id: "TEST-SURFACE".to_string(),
            hedger_id: hedger_id.to_string(),
            side,
            order_type: OrderType::Limit,
            quantity,
            price,
            timestamp: Utc::now(),
            status: OrderStatus::Pending,
        }
    }

    #[test]
    fn test_no_match_empty_book() {
        let mut engine = MatchingEngine::new();
        let order = create_test_order(OrderSide::Buy, Some(100), 10, "hedger1");

        let result = engine.add_order(order);

        assert!(result.trades.is_empty());
        assert_eq!(result.remaining_quantity, 10);
        assert_eq!(result.status, OrderStatus::Pending);
    }

    #[test]
    fn test_full_match_buy_order() {
        let mut engine = MatchingEngine::new();

        // Add sell order first
        let sell_order = create_test_order(OrderSide::Sell, Some(100), 10, "seller1");
        engine.add_order(sell_order);

        // Add buy order that should match
        let buy_order = create_test_order(OrderSide::Buy, Some(100), 10, "buyer1");
        let result = engine.add_order(buy_order);

        assert_eq!(result.trades.len(), 1);
        assert_eq!(result.trades[0].quantity, 10);
        assert_eq!(result.trades[0].price, 100);
        assert_eq!(result.remaining_quantity, 0);
        assert_eq!(result.status, OrderStatus::Filled);
    }

    #[test]
    fn test_full_match_sell_order() {
        let mut engine = MatchingEngine::new();

        // Add buy order first
        let buy_order = create_test_order(OrderSide::Buy, Some(100), 10, "buyer1");
        engine.add_order(buy_order);

        // Add sell order that should match
        let sell_order = create_test_order(OrderSide::Sell, Some(100), 10, "seller1");
        let result = engine.add_order(sell_order);

        assert_eq!(result.trades.len(), 1);
        assert_eq!(result.trades[0].quantity, 10);
        assert_eq!(result.remaining_quantity, 0);
        assert_eq!(result.status, OrderStatus::Filled);
    }

    #[test]
    fn test_partial_fill() {
        let mut engine = MatchingEngine::new();

        // Add sell order for 5 units
        let sell_order = create_test_order(OrderSide::Sell, Some(100), 5, "seller1");
        engine.add_order(sell_order);

        // Add buy order for 10 units - should partially fill
        let buy_order = create_test_order(OrderSide::Buy, Some(100), 10, "buyer1");
        let result = engine.add_order(buy_order);

        assert_eq!(result.trades.len(), 1);
        assert_eq!(result.trades[0].quantity, 5);
        assert_eq!(result.remaining_quantity, 5);
        match &result.status {
            OrderStatus::PartiallyFilled { filled_quantity } => {
                assert_eq!(*filled_quantity, 5);
            }
            _ => panic!("Expected PartiallyFilled status"),
        }
    }

    #[test]
    fn test_price_priority() {
        let mut engine = MatchingEngine::new();

        // Add sell orders at different prices
        let sell_order_110 = create_test_order(OrderSide::Sell, Some(110), 10, "seller1");
        let sell_order_100 = create_test_order(OrderSide::Sell, Some(100), 10, "seller2");
        let sell_order_105 = create_test_order(OrderSide::Sell, Some(105), 10, "seller3");

        engine.add_order(sell_order_110);
        engine.add_order(sell_order_100);
        engine.add_order(sell_order_105);

        // Buy order should match at best price (100) first
        let buy_order = create_test_order(OrderSide::Buy, Some(110), 10, "buyer1");
        let result = engine.add_order(buy_order);

        assert_eq!(result.trades.len(), 1);
        assert_eq!(result.trades[0].price, 100); // Best price
        assert_eq!(result.trades[0].quantity, 10);
    }

    #[test]
    fn test_time_priority() {
        let mut engine = MatchingEngine::new();

        // Add sell orders at same price
        let sell_order_1 = create_test_order(OrderSide::Sell, Some(100), 10, "seller1");
        let sell_order_2 = create_test_order(OrderSide::Sell, Some(100), 10, "seller2");
        let id1 = sell_order_1.id;

        engine.add_order(sell_order_1);
        engine.add_order(sell_order_2);

        // Buy order should match against first order (time priority)
        let buy_order = create_test_order(OrderSide::Buy, Some(100), 10, "buyer1");
        let result = engine.add_order(buy_order);

        assert_eq!(result.trades.len(), 1);
        assert_eq!(result.trades[0].seller_order_id, id1); // First order matched
    }

    #[test]
    fn test_no_match_when_price_mismatch() {
        let mut engine = MatchingEngine::new();

        // Add sell order at 110
        let sell_order = create_test_order(OrderSide::Sell, Some(110), 10, "seller1");
        engine.add_order(sell_order);

        // Buy order at 100 should not match
        let buy_order = create_test_order(OrderSide::Buy, Some(100), 10, "buyer1");
        let result = engine.add_order(buy_order);

        assert!(result.trades.is_empty());
        assert_eq!(result.remaining_quantity, 10);
    }

    #[test]
    fn test_multiple_fills() {
        let mut engine = MatchingEngine::new();

        // Add sell orders at different prices
        let sell_order_100 = create_test_order(OrderSide::Sell, Some(100), 5, "seller1");
        let sell_order_102 = create_test_order(OrderSide::Sell, Some(102), 5, "seller2");

        engine.add_order(sell_order_100);
        engine.add_order(sell_order_102);

        // Buy order for 10 should fill against both
        let buy_order = create_test_order(OrderSide::Buy, Some(105), 10, "buyer1");
        let result = engine.add_order(buy_order);

        assert_eq!(result.trades.len(), 2);
        assert_eq!(result.trades[0].price, 100);
        assert_eq!(result.trades[0].quantity, 5);
        assert_eq!(result.trades[1].price, 102);
        assert_eq!(result.trades[1].quantity, 5);
        assert_eq!(result.remaining_quantity, 0);
    }

    #[test]
    fn test_cancel_order() {
        let mut engine = MatchingEngine::new();

        let order = create_test_order(OrderSide::Buy, Some(100), 10, "hedger1");
        let order_id = order.id;
        let surface_id = order.surface_id.clone();

        engine.add_order(order);

        let cancelled = engine.cancel_order(&surface_id, &order_id);
        assert!(cancelled.is_some());
        assert_eq!(cancelled.unwrap().status, OrderStatus::Cancelled);

        // Should not be able to cancel again
        let cancelled_again = engine.cancel_order(&surface_id, &order_id);
        assert!(cancelled_again.is_none());
    }

    #[test]
    fn test_best_bid_ask() {
        let mut engine = MatchingEngine::new();
        let surface_id = "TEST-SURFACE".to_string();

        // Add orders
        engine.add_order(create_test_order(OrderSide::Buy, Some(100), 10, "buyer1"));
        engine.add_order(create_test_order(OrderSide::Buy, Some(98), 10, "buyer2"));
        engine.add_order(create_test_order(OrderSide::Sell, Some(102), 10, "seller1"));
        engine.add_order(create_test_order(OrderSide::Sell, Some(105), 10, "seller2"));

        assert_eq!(engine.get_best_bid(&surface_id), Some(100));
        assert_eq!(engine.get_best_ask(&surface_id), Some(102));
        assert_eq!(engine.get_mid_price(&surface_id), Some(101.0));
        assert_eq!(engine.get_spread(&surface_id), Some(2));
    }

    #[test]
    fn test_market_order() {
        let mut engine = MatchingEngine::new();

        // Add sell order
        let sell_order = create_test_order(OrderSide::Sell, Some(100), 10, "seller1");
        engine.add_order(sell_order);

        // Market buy order (no price limit)
        let mut market_buy = create_test_order(OrderSide::Buy, None, 10, "buyer1");
        market_buy.order_type = OrderType::Market;

        let result = engine.add_order(market_buy);

        assert_eq!(result.trades.len(), 1);
        assert_eq!(result.trades[0].price, 100);
        assert_eq!(result.remaining_quantity, 0);
    }
}
