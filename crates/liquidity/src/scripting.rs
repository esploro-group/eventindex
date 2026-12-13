use crate::types::*;
use anyhow::{anyhow, Result};
use mlua::{Function, Lua, Table, Value};
use tracing::{debug, info};

/// Lua scripting engine for market maker strategies
pub struct LuaMMEngine {
    lua: Lua,
    strategy_name: String,
}

impl LuaMMEngine {
    /// Create a new Lua MM engine
    pub fn new() -> Result<Self> {
        let lua = Lua::new();

        // Set up sandbox (restrict dangerous operations)
        Self::setup_sandbox(&lua)?;

        // Register helper functions
        Self::register_helpers(&lua)?;

        Ok(Self {
            lua,
            strategy_name: "unnamed".to_string(),
        })
    }

    /// Set up Lua sandbox to restrict dangerous operations
    fn setup_sandbox(lua: &Lua) -> Result<()> {
        // Remove dangerous globals
        lua.globals().set("os", Value::Nil)?;
        lua.globals().set("io", Value::Nil)?;
        lua.globals().set("loadfile", Value::Nil)?;
        lua.globals().set("dofile", Value::Nil)?;
        lua.globals().set("require", Value::Nil)?;

        Ok(())
    }

    /// Register helper functions for MM strategies
    fn register_helpers(lua: &Lua) -> Result<()> {
        let globals = lua.globals();

        // Math helpers
        let clamp =
            lua.create_function(|_, (val, min, max): (f64, f64, f64)| Ok(val.max(min).min(max)))?;
        globals.set("clamp", clamp)?;

        // Round to tick size
        let round_to_tick =
            lua.create_function(|_, (price, tick): (f64, f64)| Ok((price / tick).round() * tick))?;
        globals.set("round_to_tick", round_to_tick)?;

        // Calculate mid price
        let mid_price = lua.create_function(|_, (bid, ask): (f64, f64)| Ok((bid + ask) / 2.0))?;
        globals.set("mid_price", mid_price)?;

        // Calculate spread in percentage
        let spread_pct = lua.create_function(|_, (bid, ask): (f64, f64)| {
            let mid = (bid + ask) / 2.0;
            if mid > 0.0 {
                Ok((ask - bid) / mid * 100.0)
            } else {
                Ok(0.0)
            }
        })?;
        globals.set("spread_pct", spread_pct)?;

        // Exponential weighted moving average
        let ewma = lua.create_function(|_, (old_val, new_val, alpha): (f64, f64, f64)| {
            Ok(alpha * new_val + (1.0 - alpha) * old_val)
        })?;
        globals.set("ewma", ewma)?;

        // Log function for debugging
        let log_fn = lua.create_function(|_, msg: String| {
            debug!(lua_log = %msg, "Lua strategy log");
            Ok(())
        })?;
        globals.set("log", log_fn)?;

        Ok(())
    }

    /// Load a strategy script
    pub fn load_strategy(&mut self, name: &str, script: &str) -> Result<()> {
        self.lua
            .load(script)
            .exec()
            .map_err(|e| anyhow!("Failed to load strategy '{}': {}", name, e))?;

        self.strategy_name = name.to_string();
        info!(strategy = %name, "Loaded MM strategy");
        Ok(())
    }

    /// Execute the quote generation function
    pub fn generate_quotes(&self, request: &MakerQuoteRequest) -> Result<Vec<Quote>> {
        // Convert request to Lua table
        let request_table = self.request_to_lua(request)?;

        // Call the generate_quotes function
        let generate_fn: Function = self
            .lua
            .globals()
            .get("generate_quotes")
            .map_err(|_| anyhow!("Strategy must define 'generate_quotes' function"))?;

        let result: Table = generate_fn
            .call(request_table)
            .map_err(|e| anyhow!("Error calling generate_quotes: {}", e))?;

        // Convert result back to Rust
        self.lua_to_quotes(result)
    }

    /// Convert quote request to Lua table
    fn request_to_lua(&self, request: &MakerQuoteRequest) -> Result<Table<'_>> {
        let table = self.lua.create_table()?;

        table.set("request_id", request.request_id.clone())?;
        table.set("surface_id", request.surface_id.clone())?;

        // Market state
        let market = self.lua.create_table()?;
        if let Some(prob) = request.market_state.implied_probability {
            market.set("implied_probability", prob)?;
        }
        if let Some(vol) = request.market_state.volatility {
            market.set("volatility", vol)?;
        }
        market.set("daily_volume", request.market_state.daily_volume)?;
        market.set("open_interest", request.market_state.open_interest)?;

        // Best bids/asks
        let bids = self.lua.create_table()?;
        for (interval, price) in &request.market_state.best_bids {
            let key = format!("{}_{}", interval.lower, interval.upper);
            bids.set(key, *price)?;
        }
        market.set("best_bids", bids)?;

        let asks = self.lua.create_table()?;
        for (interval, price) in &request.market_state.best_asks {
            let key = format!("{}_{}", interval.lower, interval.upper);
            asks.set(key, *price)?;
        }
        market.set("best_asks", asks)?;

        table.set("market", market)?;

        // Inventory state
        let inventory = self.lua.create_table()?;
        inventory.set("total_notional", request.current_inventory.total_notional)?;
        inventory.set("net_delta", request.current_inventory.net_delta)?;
        inventory.set("unrealized_pnl", request.current_inventory.unrealized_pnl)?;

        let positions = self.lua.create_table()?;
        for (interval, pos) in &request.current_inventory.interval_positions {
            let key = format!("{}_{}", interval.lower, interval.upper);
            positions.set(key, *pos)?;
        }
        inventory.set("positions", positions)?;

        table.set("inventory", inventory)?;

        // Intervals to quote
        let intervals = self.lua.create_table()?;
        for (i, interval) in request.interval_ranges.iter().enumerate() {
            let int_table = self.lua.create_table()?;
            int_table.set("lower", interval.lower)?;
            int_table.set("upper", interval.upper)?;
            intervals.set(i + 1, int_table)?;
        }
        table.set("intervals", intervals)?;

        Ok(table)
    }

    /// Convert Lua table result to quotes
    fn lua_to_quotes(&self, result: Table) -> Result<Vec<Quote>> {
        let mut quotes = Vec::new();

        for pair in result.pairs::<i64, Table>() {
            let (_, quote_table) = pair?;

            let lower: u64 = quote_table.get("interval_lower")?;
            let upper: u64 = quote_table.get("interval_upper")?;

            let quote = Quote {
                quote_id: uuid::Uuid::new_v4().to_string(),
                quote_target: QuoteTarget::Interval(IntervalRange::new(lower, upper)),
                bid_price: quote_table.get("bid_price").ok(),
                bid_quantity: quote_table.get("bid_quantity").ok(),
                ask_price: quote_table.get("ask_price").ok(),
                ask_quantity: quote_table.get("ask_quantity").ok(),
            };

            quotes.push(quote);
        }

        Ok(quotes)
    }

    /// Get strategy name
    pub fn strategy_name(&self) -> &str {
        &self.strategy_name
    }
}

impl Default for LuaMMEngine {
    fn default() -> Self {
        Self::new().expect("Failed to create default Lua engine")
    }
}

/// Pre-built MM strategy templates
pub mod strategies {
    /// Simple market making strategy
    pub const SIMPLE_MM: &str = r#"
-- Simple Market Making Strategy
-- Provides symmetric quotes around implied probability

config = {
    base_spread = 0.02,      -- 2% base spread
    inventory_skew = 0.005,  -- 0.5% skew per unit of inventory
    min_spread = 0.005,      -- 0.5% minimum spread
    max_spread = 0.10,       -- 10% maximum spread
    base_quantity = 100,     -- Base quote quantity
    tick_size = 0.01         -- Price tick size
}

function generate_quotes(request)
    local quotes = {}
    local market = request.market
    local inventory = request.inventory

    -- Get implied probability or use 0.5 as default
    local fair_value = market.implied_probability or 0.5

    -- Calculate inventory-adjusted spread
    local net_position = inventory.net_delta or 0
    local skew = net_position * config.inventory_skew

    -- Calculate spread based on volatility
    local vol_factor = 1.0
    if market.volatility then
        vol_factor = 1.0 + market.volatility
    end

    local spread = clamp(
        config.base_spread * vol_factor,
        config.min_spread,
        config.max_spread
    )

    -- Generate quotes for each interval
    for i, interval in ipairs(request.intervals) do
        local interval_key = interval.lower .. "_" .. interval.upper

        -- Get current position in this interval
        local position = 0
        if inventory.positions and inventory.positions[interval_key] then
            position = inventory.positions[interval_key]
        end

        -- Adjust fair value for interval
        local interval_mid = (interval.lower + interval.upper) / 200  -- Normalize to 0-1
        local adjusted_fair = fair_value

        -- Calculate bid/ask with inventory skew
        local bid = adjusted_fair - spread/2 - skew
        local ask = adjusted_fair + spread/2 - skew

        -- Round to tick size
        bid = round_to_tick(bid, config.tick_size)
        ask = round_to_tick(ask, config.tick_size)

        -- Ensure prices are valid (0-1 range for probabilities)
        bid = clamp(bid, 0.01, 0.99)
        ask = clamp(ask, 0.01, 0.99)

        -- Adjust quantity based on position
        local bid_qty = config.base_quantity
        local ask_qty = config.base_quantity

        if position > 0 then
            -- Long position, want to sell more
            ask_qty = ask_qty * 1.5
            bid_qty = bid_qty * 0.5
        elseif position < 0 then
            -- Short position, want to buy more
            bid_qty = bid_qty * 1.5
            ask_qty = ask_qty * 0.5
        end

        table.insert(quotes, {
            interval_lower = interval.lower,
            interval_upper = interval.upper,
            bid_price = bid,
            bid_quantity = math.floor(bid_qty),
            ask_price = ask,
            ask_quantity = math.floor(ask_qty)
        })

        log("Generated quote for " .. interval_key .. ": " .. bid .. "/" .. ask)
    end

    return quotes
end
"#;

    /// Volatility-adjusted market making strategy
    pub const VOLATILITY_MM: &str = r#"
-- Volatility-Adjusted Market Making Strategy
-- Widens spreads in high volatility, tightens in low volatility

config = {
    base_spread = 0.015,
    vol_multiplier = 2.0,
    min_spread = 0.003,
    max_spread = 0.15,
    base_quantity = 50,
    max_position = 500,
    tick_size = 0.01
}

function generate_quotes(request)
    local quotes = {}
    local market = request.market
    local inventory = request.inventory

    local fair_value = market.implied_probability or 0.5
    local volatility = market.volatility or 0.1

    -- Volatility-adjusted spread
    local spread = config.base_spread * (1.0 + volatility * config.vol_multiplier)
    spread = clamp(spread, config.min_spread, config.max_spread)

    for i, interval in ipairs(request.intervals) do
        local interval_key = interval.lower .. "_" .. interval.upper
        local position = 0
        if inventory.positions and inventory.positions[interval_key] then
            position = inventory.positions[interval_key]
        end

        -- Skip if at max position
        if math.abs(position) >= config.max_position then
            goto continue
        end

        local bid = fair_value - spread/2
        local ask = fair_value + spread/2

        -- Inventory adjustment
        local position_pct = position / config.max_position
        local skew = position_pct * spread * 0.5
        bid = bid - skew
        ask = ask - skew

        bid = round_to_tick(clamp(bid, 0.01, 0.99), config.tick_size)
        ask = round_to_tick(clamp(ask, 0.01, 0.99), config.tick_size)

        -- Reduce size near position limits
        local size_factor = 1.0 - math.abs(position_pct) * 0.5
        local qty = math.floor(config.base_quantity * size_factor)

        table.insert(quotes, {
            interval_lower = interval.lower,
            interval_upper = interval.upper,
            bid_price = bid,
            bid_quantity = qty,
            ask_price = ask,
            ask_quantity = qty
        })

        ::continue::
    end

    return quotes
end
"#;

    /// Aggressive liquidity provider strategy
    pub const AGGRESSIVE_LP: &str = r#"
-- Aggressive Liquidity Provider Strategy
-- Tight spreads, high volume, active inventory management

config = {
    spread = 0.008,           -- Very tight 0.8% spread
    quantity = 200,           -- Large quote size
    max_inventory = 1000,
    rebalance_threshold = 0.3, -- Rebalance at 30% of max
    tick_size = 0.01
}

function generate_quotes(request)
    local quotes = {}
    local market = request.market
    local inventory = request.inventory

    local fair_value = market.implied_probability or 0.5
    local total_position = inventory.net_delta or 0

    -- Check if need to rebalance
    local position_ratio = math.abs(total_position) / config.max_inventory
    local needs_rebalance = position_ratio > config.rebalance_threshold

    for i, interval in ipairs(request.intervals) do
        local bid = fair_value - config.spread/2
        local ask = fair_value + config.spread/2

        local bid_qty = config.quantity
        local ask_qty = config.quantity

        if needs_rebalance then
            if total_position > 0 then
                -- Want to reduce long, aggressive asks
                ask = ask - 0.005
                ask_qty = ask_qty * 2
                bid_qty = bid_qty * 0.25
            else
                -- Want to reduce short, aggressive bids
                bid = bid + 0.005
                bid_qty = bid_qty * 2
                ask_qty = ask_qty * 0.25
            end
        end

        bid = round_to_tick(clamp(bid, 0.01, 0.99), config.tick_size)
        ask = round_to_tick(clamp(ask, 0.01, 0.99), config.tick_size)

        table.insert(quotes, {
            interval_lower = interval.lower,
            interval_upper = interval.upper,
            bid_price = bid,
            bid_quantity = math.floor(bid_qty),
            ask_price = ask,
            ask_quantity = math.floor(ask_qty)
        })
    end

    return quotes
end
"#;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn create_test_request() -> MakerQuoteRequest {
        MakerQuoteRequest {
            request_id: "req-1".to_string(),
            surface_id: "SURFACE-1".to_string(),
            interval_ranges: vec![
                IntervalRange::new(0, 25),
                IntervalRange::new(25, 50),
                IntervalRange::new(50, 75),
                IntervalRange::new(75, 100),
            ],
            edge_strikes: vec![],
            current_inventory: InventoryState::default(),
            market_state: MarketState {
                best_bids: HashMap::new(),
                best_asks: HashMap::new(),
                last_trades: vec![],
                implied_probability: Some(0.5),
                volatility: Some(0.1),
                time_to_resolution: None,
                daily_volume: 10000,
                open_interest: 50000,
                timestamp: chrono::Utc::now(),
            },
            timestamp: chrono::Utc::now(),
        }
    }

    #[test]
    fn test_lua_engine_creation() {
        let engine = LuaMMEngine::new().unwrap();
        assert_eq!(engine.strategy_name(), "unnamed");
    }

    #[test]
    fn test_load_simple_strategy() {
        let mut engine = LuaMMEngine::new().unwrap();
        engine
            .load_strategy("simple", strategies::SIMPLE_MM)
            .unwrap();
        assert_eq!(engine.strategy_name(), "simple");
    }

    #[test]
    fn test_generate_quotes_simple() {
        let mut engine = LuaMMEngine::new().unwrap();
        engine
            .load_strategy("simple", strategies::SIMPLE_MM)
            .unwrap();

        let request = create_test_request();
        let quotes = engine.generate_quotes(&request).unwrap();

        assert_eq!(quotes.len(), 4); // One for each interval

        for quote in &quotes {
            assert!(quote.bid_price.is_some());
            assert!(quote.ask_price.is_some());
            assert!(quote.bid_quantity.is_some());
            assert!(quote.ask_quantity.is_some());

            let bid = quote.bid_price.unwrap();
            let ask = quote.ask_price.unwrap();
            assert!(bid < ask, "Bid should be less than ask");
            assert!(
                (0.01..=0.99).contains(&bid),
                "Bid should be valid probability"
            );
            assert!(
                (0.01..=0.99).contains(&ask),
                "Ask should be valid probability"
            );
        }
    }

    #[test]
    fn test_generate_quotes_volatility() {
        let mut engine = LuaMMEngine::new().unwrap();
        engine
            .load_strategy("volatility", strategies::VOLATILITY_MM)
            .unwrap();

        let request = create_test_request();
        let quotes = engine.generate_quotes(&request).unwrap();

        assert!(!quotes.is_empty());
    }

    #[test]
    fn test_generate_quotes_aggressive() {
        let mut engine = LuaMMEngine::new().unwrap();
        engine
            .load_strategy("aggressive", strategies::AGGRESSIVE_LP)
            .unwrap();

        let request = create_test_request();
        let quotes = engine.generate_quotes(&request).unwrap();

        assert!(!quotes.is_empty());

        // Aggressive strategy should have larger quantities
        for quote in &quotes {
            assert!(quote.bid_quantity.unwrap_or(0) >= 50);
            assert!(quote.ask_quantity.unwrap_or(0) >= 50);
        }
    }

    #[test]
    fn test_inventory_affects_quotes() {
        let mut engine = LuaMMEngine::new().unwrap();
        engine
            .load_strategy("simple", strategies::SIMPLE_MM)
            .unwrap();

        // Request with no position
        let request1 = create_test_request();
        let quotes1 = engine.generate_quotes(&request1).unwrap();

        // Request with long position
        let mut request2 = create_test_request();
        request2.current_inventory.net_delta = 500.0;
        request2
            .current_inventory
            .interval_positions
            .insert(IntervalRange::new(0, 25), 500);
        let quotes2 = engine.generate_quotes(&request2).unwrap();

        // With long position, ask quantity should be higher than bid
        let _q1 = &quotes1[0];
        let q2 = &quotes2[0];

        // The skew should make bid lower and ask lower (to sell more)
        assert!(q2.ask_quantity.unwrap_or(0) >= q2.bid_quantity.unwrap_or(0));
    }

    #[test]
    fn test_helper_functions() {
        let engine = LuaMMEngine::new().unwrap();

        // Test clamp
        let result: f64 = engine.lua.load("return clamp(1.5, 0, 1)").eval().unwrap();
        assert_eq!(result, 1.0);

        // Test round_to_tick
        let result: f64 = engine
            .lua
            .load("return round_to_tick(0.456, 0.01)")
            .eval()
            .unwrap();
        assert!((result - 0.46).abs() < 0.001);

        // Test mid_price
        let result: f64 = engine
            .lua
            .load("return mid_price(0.4, 0.6)")
            .eval()
            .unwrap();
        assert_eq!(result, 0.5);

        // Test spread_pct
        let result: f64 = engine
            .lua
            .load("return spread_pct(0.45, 0.55)")
            .eval()
            .unwrap();
        assert!((result - 20.0).abs() < 0.1); // 20% spread
    }

    #[test]
    fn test_sandbox_security() {
        let engine = LuaMMEngine::new().unwrap();

        // os should be nil
        let result: Value = engine.lua.load("return os").eval().unwrap();
        assert!(matches!(result, Value::Nil));

        // io should be nil
        let result: Value = engine.lua.load("return io").eval().unwrap();
        assert!(matches!(result, Value::Nil));
    }
}
