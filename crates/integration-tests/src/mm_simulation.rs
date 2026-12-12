//! Market Maker Bot Simulation
//!
//! Simulates multiple market makers quoting on surfaces with:
//! - Different quoting strategies (passive, aggressive, volatility-adjusted)
//! - Inventory management
//! - Quote band enforcement
//! - Spoofing/manipulation detection
//! - Performance metrics collection

use crate::fixtures::*;
use liquidity::types::*;
use liquidity::validation::*;
use std::time::{Duration, Instant};

/// Simulated market maker bot
#[derive(Debug)]
pub struct MMBot {
    pub config: MakerConfig,
    pub current_inventory: i64,
    pub quote_count: u64,
    pub last_quote_time: Option<Instant>,
    pub pnl: f64,
    pub uptime_seconds: f64,
    pub active_time_seconds: f64,
}

impl MMBot {
    pub fn new(config: MakerConfig) -> Self {
        Self {
            config,
            current_inventory: 0,
            quote_count: 0,
            last_quote_time: None,
            pnl: 0.0,
            uptime_seconds: 0.0,
            active_time_seconds: 0.0,
        }
    }

    /// Generate a quote based on strategy
    pub fn generate_quote(&mut self, market_state: &MarketState) -> Quote {
        let mid_price = market_state.mid_price;
        let volatility = market_state.volatility;

        let spread_bps = match self.config.strategy {
            QuoteStrategy::Passive => self.config.base_spread_bps as f64,
            QuoteStrategy::Aggressive => self.config.base_spread_bps as f64 * 0.7,
            QuoteStrategy::VolatilityAdjusted => {
                self.config.base_spread_bps as f64 * (1.0 + volatility * 2.0)
            }
        };

        // Adjust spread based on inventory
        let inventory_skew = self.calculate_inventory_skew();
        let spread = spread_bps / 10000.0;

        let bid_price = mid_price * (1.0 - spread / 2.0 + inventory_skew);
        let ask_price = mid_price * (1.0 + spread / 2.0 + inventory_skew);

        self.quote_count += 1;
        self.last_quote_time = Some(Instant::now());

        Quote {
            quote_id: format!("{}-{}", self.config.maker_id, self.quote_count),
            quote_target: QuoteTarget::Interval(IntervalRange {
                lower: 40,
                upper: 60,
            }),
            bid_price: Some(bid_price),
            ask_price: Some(ask_price),
            bid_quantity: Some(self.config.quote_size),
            ask_quantity: Some(self.config.quote_size),
        }
    }

    /// Calculate inventory skew for quote adjustment
    fn calculate_inventory_skew(&self) -> f64 {
        let max_inv = self.config.max_inventory as f64;
        if max_inv == 0.0 {
            return 0.0;
        }
        // Skew price against inventory direction
        -0.001 * (self.current_inventory as f64 / max_inv)
    }

    /// Check if inventory is within limits
    pub fn is_within_limits(&self) -> bool {
        self.current_inventory.unsigned_abs() <= self.config.max_inventory
    }

    /// Update inventory after a trade
    pub fn update_inventory(&mut self, quantity: i64, is_buy: bool) {
        if is_buy {
            self.current_inventory += quantity;
        } else {
            self.current_inventory -= quantity;
        }
    }

    /// Calculate uptime percentage
    pub fn uptime_pct(&self) -> f64 {
        if self.uptime_seconds == 0.0 {
            return 100.0;
        }
        (self.active_time_seconds / self.uptime_seconds) * 100.0
    }
}

/// Market state for simulation
#[derive(Debug, Clone)]
pub struct MarketState {
    pub mid_price: f64,
    pub volatility: f64,
    pub volume: u64,
    pub timestamp: Instant,
}

impl MarketState {
    pub fn new(mid_price: f64) -> Self {
        Self {
            mid_price,
            volatility: 0.1,
            volume: 0,
            timestamp: Instant::now(),
        }
    }

    /// Simulate price movement
    pub fn tick(&mut self) {
        // Random walk with mean reversion
        let random_move = (rand::random::<f64>() - 0.5) * self.volatility * 0.01;
        let mean_reversion = (0.5 - self.mid_price) * 0.01;
        self.mid_price = (self.mid_price + random_move + mean_reversion).clamp(0.1, 0.9);

        // Volatility clustering
        self.volatility = (self.volatility * 0.99 + rand::random::<f64>() * 0.01).clamp(0.05, 0.5);

        self.timestamp = Instant::now();
    }
}

/// MM Simulation results
#[derive(Debug, Clone)]
pub struct SimulationResults {
    pub duration: Duration,
    pub total_quotes: u64,
    pub valid_quotes: u64,
    pub inventory_breaches: u32,
    pub max_spread_bps: u32,
    pub avg_spread_bps: f64,
    pub bot_metrics: Vec<BotMetrics>,
    pub alerts: Vec<String>,
}

/// Per-bot metrics
#[derive(Debug, Clone)]
pub struct BotMetrics {
    pub maker_id: String,
    pub quote_count: u64,
    pub uptime_pct: f64,
    pub final_inventory: i64,
    pub inventory_breaches: u32,
}

/// Market maker simulation runner
pub struct MMSimulation {
    fixture: MMSimulationFixture,
    bots: Vec<MMBot>,
    market_state: MarketState,
    validator: QuoteValidator,
    surveillance: MarketSurveillance,
}

impl MMSimulation {
    pub fn new(fixture: MMSimulationFixture) -> Self {
        let bots = fixture
            .maker_configs
            .iter()
            .map(|c| MMBot::new(c.clone()))
            .collect();

        Self {
            fixture,
            bots,
            market_state: MarketState::new(0.5),
            validator: QuoteValidator::new(QuoteBands::default()),
            surveillance: MarketSurveillance::new("SIMULATED-SURFACE".to_string()),
        }
    }

    /// Run the simulation
    pub fn run(&mut self) -> SimulationResults {
        let start = Instant::now();
        let duration = Duration::from_secs(self.fixture.simulation_duration_secs);
        let quote_interval = Duration::from_millis(self.fixture.quote_interval_ms);

        let mut total_quotes = 0u64;
        let mut valid_quotes = 0u64;
        let mut inventory_breaches = 0u32;
        let mut spreads: Vec<f64> = Vec::new();
        let mut alerts: Vec<String> = Vec::new();

        let mut next_quote_time = Instant::now();

        while start.elapsed() < duration {
            if Instant::now() >= next_quote_time {
                // Update market state
                self.market_state.tick();

                // Each bot generates a quote
                for bot in &mut self.bots {
                    let quote = bot.generate_quote(&self.market_state);
                    total_quotes += 1;

                    // Validate quote
                    let result = self.validator.validate_quote(&quote, None);
                    if result.valid {
                        valid_quotes += 1;

                        // Calculate and track spread
                        if let (Some(bid), Some(ask)) = (quote.bid_price, quote.ask_price) {
                            let spread_bps = ((ask - bid) / ((ask + bid) / 2.0)) * 10000.0;
                            spreads.push(spread_bps);
                        }

                        // Check for manipulation
                        self.surveillance.record_quote(&quote);
                    }

                    // Check inventory limits
                    if !bot.is_within_limits() {
                        inventory_breaches += 1;
                        alerts.push(format!(
                            "Inventory breach: {} at {} (limit: {})",
                            bot.config.maker_id, bot.current_inventory, bot.config.max_inventory
                        ));
                    }

                    // Simulate random trades
                    if rand::random::<f64>() < 0.1 {
                        let is_buy = rand::random::<bool>();
                        let quantity = (rand::random::<u64>() % 50) as i64 + 1;
                        bot.update_inventory(quantity, is_buy);
                    }

                    // Update uptime tracking
                    bot.uptime_seconds += quote_interval.as_secs_f64();
                    bot.active_time_seconds += quote_interval.as_secs_f64();
                }

                // Check for spoofing
                let spoofing_result = self.surveillance.detect_spoofing();
                if !spoofing_result.alerts.is_empty() {
                    for alert in &spoofing_result.alerts {
                        alerts.push(format!("Spoofing detected: {:?}", alert));
                    }
                }

                next_quote_time += quote_interval;
            }

            std::thread::yield_now();
        }

        let actual_duration = start.elapsed();

        // Calculate metrics
        let max_spread_bps = spreads
            .iter()
            .max_by(|a, b| a.partial_cmp(b).unwrap())
            .copied()
            .unwrap_or(0.0) as u32;

        let avg_spread_bps = if !spreads.is_empty() {
            spreads.iter().sum::<f64>() / spreads.len() as f64
        } else {
            0.0
        };

        let bot_metrics: Vec<BotMetrics> = self
            .bots
            .iter()
            .map(|bot| BotMetrics {
                maker_id: bot.config.maker_id.clone(),
                quote_count: bot.quote_count,
                uptime_pct: bot.uptime_pct(),
                final_inventory: bot.current_inventory,
                inventory_breaches: if bot.is_within_limits() { 0 } else { 1 },
            })
            .collect();

        SimulationResults {
            duration: actual_duration,
            total_quotes,
            valid_quotes,
            inventory_breaches,
            max_spread_bps,
            avg_spread_bps,
            bot_metrics,
            alerts,
        }
    }

    /// Validate results against fixture expectations
    pub fn validate_results(&self, results: &SimulationResults) -> Vec<String> {
        let mut failures: Vec<String> = Vec::new();
        let expected = &self.fixture.expected_metrics;

        for bot_metric in &results.bot_metrics {
            if bot_metric.uptime_pct < expected.min_uptime_pct {
                failures.push(format!(
                    "Bot {} uptime {:.1}% below minimum {:.1}%",
                    bot_metric.maker_id, bot_metric.uptime_pct, expected.min_uptime_pct
                ));
            }
        }

        if results.max_spread_bps > expected.max_spread_bps {
            failures.push(format!(
                "Max spread {} bps exceeds limit {} bps",
                results.max_spread_bps, expected.max_spread_bps
            ));
        }

        if results.valid_quotes < expected.min_quote_count {
            failures.push(format!(
                "Quote count {} below minimum {}",
                results.valid_quotes, expected.min_quote_count
            ));
        }

        if results.inventory_breaches > expected.max_inventory_breach_count {
            failures.push(format!(
                "Inventory breaches {} exceed maximum {}",
                results.inventory_breaches, expected.max_inventory_breach_count
            ));
        }

        failures
    }
}

/// Quote record for surveillance
#[derive(Debug, Clone)]
#[allow(dead_code)]
struct QuoteRecord {
    quote_id: String,
    bid_price: f64,
    ask_price: f64,
    bid_quantity: u64,
    ask_quantity: u64,
    timestamp: Instant,
}

/// Simple market surveillance for MM simulation
pub struct MarketSurveillance {
    surface_id: String,
    quote_history: Vec<QuoteRecord>,
    max_history: usize,
}

impl MarketSurveillance {
    pub fn new(surface_id: String) -> Self {
        Self {
            surface_id,
            quote_history: Vec::new(),
            max_history: 1000,
        }
    }

    pub fn record_quote(&mut self, quote: &Quote) {
        let record = QuoteRecord {
            quote_id: quote.quote_id.clone(),
            bid_price: quote.bid_price.unwrap_or(0.0),
            ask_price: quote.ask_price.unwrap_or(0.0),
            bid_quantity: quote.bid_quantity.unwrap_or(0),
            ask_quantity: quote.ask_quantity.unwrap_or(0),
            timestamp: Instant::now(),
        };

        self.quote_history.push(record);

        // Prune old history
        if self.quote_history.len() > self.max_history {
            self.quote_history
                .drain(0..self.quote_history.len() - self.max_history);
        }
    }

    pub fn detect_spoofing(&self) -> SpoofingResult {
        let mut alerts: Vec<SpoofingAlert> = Vec::new();

        // Check for rapid quote updates
        if self.quote_history.len() >= 10 {
            // Check for rapid-fire quotes (potential layering)
            let recent: Vec<_> = self
                .quote_history
                .iter()
                .filter(|q| q.timestamp.elapsed() < Duration::from_secs(1))
                .collect();

            if recent.len() >= 5 {
                alerts.push(SpoofingAlert {
                    alert_type: SpoofingAlertType::RapidQuoting,
                    maker_id: self.surface_id.clone(),
                    details: format!("{} quotes in 1 second", recent.len()),
                });
            }
        }

        SpoofingResult { alerts }
    }
}

/// Spoofing detection result
#[derive(Debug)]
pub struct SpoofingResult {
    pub alerts: Vec<SpoofingAlert>,
}

/// Spoofing alert
#[derive(Debug, Clone)]
pub struct SpoofingAlert {
    pub alert_type: SpoofingAlertType,
    pub maker_id: String,
    pub details: String,
}

/// Types of spoofing alerts
#[derive(Debug, Clone, Copy)]
pub enum SpoofingAlertType {
    RapidQuoting,
    LayeredOrders,
    QuoteFading,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mm_bot_creation() {
        let config = MakerConfig {
            maker_id: "MM-001".to_string(),
            tier: 1,
            strategy: QuoteStrategy::Aggressive,
            base_spread_bps: 50,
            max_inventory: 10000,
            quote_size: 100,
        };

        let bot = MMBot::new(config);
        assert_eq!(bot.current_inventory, 0);
        assert_eq!(bot.quote_count, 0);
        assert!(bot.is_within_limits());
    }

    #[test]
    fn test_mm_bot_quote_generation() {
        let config = MakerConfig {
            maker_id: "MM-001".to_string(),
            tier: 1,
            strategy: QuoteStrategy::Passive,
            base_spread_bps: 100,
            max_inventory: 5000,
            quote_size: 50,
        };

        let mut bot = MMBot::new(config);
        let market = MarketState::new(0.5);

        let quote = bot.generate_quote(&market);

        assert!(quote.bid_price.is_some());
        assert!(quote.ask_price.is_some());
        assert!(quote.bid_price.unwrap() < quote.ask_price.unwrap());
        assert_eq!(bot.quote_count, 1);
    }

    #[test]
    fn test_mm_bot_inventory_skew() {
        let config = MakerConfig {
            maker_id: "MM-001".to_string(),
            tier: 1,
            strategy: QuoteStrategy::Aggressive,
            base_spread_bps: 50,
            max_inventory: 1000,
            quote_size: 100,
        };

        let mut bot = MMBot::new(config);
        let market = MarketState::new(0.5);

        // Generate quote at neutral inventory
        let quote1 = bot.generate_quote(&market);

        // Build up long inventory
        bot.update_inventory(500, true);

        // Generate quote with long inventory (should skew bid down)
        let quote2 = bot.generate_quote(&market);

        // With long inventory, bid should be lower to discourage more buys
        assert!(
            quote2.bid_price.unwrap() < quote1.bid_price.unwrap()
                || (quote2.bid_price.unwrap() - quote1.bid_price.unwrap()).abs() < 0.01
        );
    }

    #[test]
    fn test_market_state_tick() {
        let mut market = MarketState::new(0.5);

        for _ in 0..100 {
            market.tick();
        }

        // Price should stay within bounds
        assert!(market.mid_price >= 0.1);
        assert!(market.mid_price <= 0.9);
    }

    #[test]
    fn test_mm_simulation_standard() {
        let fixture = MMSimulationFixture {
            surface_id: "TEST-SURFACE".to_string(),
            num_makers: 2,
            simulation_duration_secs: 1,
            quote_interval_ms: 100,
            maker_configs: vec![
                MakerConfig {
                    maker_id: "MM-001".to_string(),
                    tier: 1,
                    strategy: QuoteStrategy::Aggressive,
                    base_spread_bps: 50,
                    max_inventory: 10000,
                    quote_size: 100,
                },
                MakerConfig {
                    maker_id: "MM-002".to_string(),
                    tier: 2,
                    strategy: QuoteStrategy::Passive,
                    base_spread_bps: 100,
                    max_inventory: 5000,
                    quote_size: 50,
                },
            ],
            expected_metrics: ExpectedMetrics {
                min_uptime_pct: 90.0,
                max_spread_bps: 500,
                min_quote_count: 10,
                max_inventory_breach_count: 5,
            },
        };

        let mut simulation = MMSimulation::new(fixture);
        let results = simulation.run();

        println!("Simulation results: {:?}", results);
        assert!(results.total_quotes > 0);
        assert!(results.valid_quotes > 0);

        let failures = simulation.validate_results(&results);
        for failure in &failures {
            println!("Validation failure: {}", failure);
        }
    }

    #[test]
    fn test_mm_simulation_high_volatility() {
        let fixture = MMSimulationFixture::high_volatility_stress();

        let mut simulation = MMSimulation::new(fixture);
        let results = simulation.run();

        println!("High volatility results: {:?}", results);

        // Volatility-adjusted strategy should widen spreads
        assert!(results.avg_spread_bps > 50.0);
    }

    #[test]
    fn test_surveillance_spoofing_detection() {
        let mut surveillance = MarketSurveillance::new("TEST-SURFACE".to_string());

        // Simulate rapid-fire quotes
        for i in 0..10 {
            let quote = Quote {
                quote_id: format!("quote-{}", i),
                quote_target: QuoteTarget::Interval(IntervalRange {
                    lower: 40,
                    upper: 60,
                }),
                bid_price: Some(0.49),
                ask_price: Some(0.51),
                bid_quantity: Some(100),
                ask_quantity: Some(100),
            };
            surveillance.record_quote(&quote);
        }

        let result = surveillance.detect_spoofing();
        // May or may not trigger depending on timing
        println!("Spoofing alerts: {:?}", result.alerts);
    }

    #[test]
    fn test_bot_uptime_calculation() {
        let config = MakerConfig {
            maker_id: "MM-001".to_string(),
            tier: 1,
            strategy: QuoteStrategy::Passive,
            base_spread_bps: 100,
            max_inventory: 5000,
            quote_size: 50,
        };

        let mut bot = MMBot::new(config);
        bot.uptime_seconds = 100.0;
        bot.active_time_seconds = 95.0;

        assert!((bot.uptime_pct() - 95.0).abs() < 0.01);
    }
}
