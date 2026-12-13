//! Market Data Feed Normalization
//!
//! Normalizes market data from multiple venue formats into a unified format
//! for consumption by trading strategies and analytics.

use crate::types::{MarketDataQuote, VenueId, VenueInstrumentId};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{debug, warn};

/// Normalized quote with unified format
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NormalizedQuote {
    /// Surface ID (internal identifier)
    pub surface_id: String,
    /// Best bid price
    pub bid_price: f64,
    /// Bid size
    pub bid_size: u64,
    /// Best ask price
    pub ask_price: f64,
    /// Ask size
    pub ask_size: u64,
    /// Mid price
    pub mid_price: f64,
    /// Spread in basis points
    pub spread_bps: f64,
    /// Source venues contributing to this quote
    pub source_venues: Vec<VenueId>,
    /// Quote timestamp
    pub timestamp: DateTime<Utc>,
    /// Staleness threshold exceeded
    pub is_stale: bool,
    /// Quote quality score (0-100)
    pub quality_score: u8,
}

impl NormalizedQuote {
    /// Calculate spread in basis points
    pub fn calculate_spread_bps(bid: f64, ask: f64) -> f64 {
        if bid > 0.0 {
            ((ask - bid) / bid) * 10_000.0
        } else {
            0.0
        }
    }

    /// Check if quote is tradeable (has valid bid/ask)
    pub fn is_tradeable(&self) -> bool {
        self.bid_price > 0.0 && self.ask_price > 0.0 && self.bid_size > 0 && self.ask_size > 0
    }
}

/// Normalized trade with unified format
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NormalizedTrade {
    /// Surface ID
    pub surface_id: String,
    /// Trade price
    pub price: f64,
    /// Trade size
    pub size: u64,
    /// Trade side (buy/sell)
    pub side: TradeSide,
    /// Venue where trade occurred
    pub venue_id: VenueId,
    /// Venue trade ID
    pub venue_trade_id: String,
    /// Trade timestamp
    pub timestamp: DateTime<Utc>,
    /// Aggressor side
    pub aggressor: Option<TradeSide>,
}

/// Trade side
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TradeSide {
    Buy,
    Sell,
}

/// Market data normalizer
pub struct MarketDataNormalizer {
    /// Normalized quotes by surface ID
    quotes: Arc<RwLock<HashMap<String, NormalizedQuote>>>,
    /// Raw venue quotes by surface_id -> venue_id -> quote
    venue_quotes: Arc<RwLock<HashMap<String, HashMap<VenueId, VenueQuote>>>>,
    /// Surface to venue instrument mappings
    #[allow(clippy::type_complexity)]
    mappings: Arc<RwLock<HashMap<String, Vec<(VenueId, VenueInstrumentId)>>>>,
    /// Normalization configuration
    config: NormalizerConfig,
    /// Recent trades
    recent_trades: Arc<RwLock<Vec<NormalizedTrade>>>,
}

/// Raw venue quote before normalization
#[derive(Debug, Clone)]
pub struct VenueQuote {
    pub venue_id: VenueId,
    pub instrument_id: VenueInstrumentId,
    pub bid_price: f64,
    pub bid_size: u64,
    pub ask_price: f64,
    pub ask_size: u64,
    pub timestamp: DateTime<Utc>,
}

/// Configuration for market data normalization
#[derive(Debug, Clone)]
pub struct NormalizerConfig {
    /// Staleness threshold in milliseconds
    pub staleness_threshold_ms: u64,
    /// Minimum quality score for tradeable quotes
    pub min_quality_score: u8,
    /// Maximum spread for valid quotes (basis points)
    pub max_spread_bps: f64,
    /// Use best bid/offer aggregation
    pub use_bbo_aggregation: bool,
    /// Weight venues by liquidity
    pub weight_by_liquidity: bool,
    /// Maximum trades to retain
    pub max_trades_retained: usize,
}

impl Default for NormalizerConfig {
    fn default() -> Self {
        Self {
            staleness_threshold_ms: 5000,
            min_quality_score: 50,
            max_spread_bps: 500.0, // 5%
            use_bbo_aggregation: true,
            weight_by_liquidity: true,
            max_trades_retained: 10000,
        }
    }
}

impl MarketDataNormalizer {
    /// Create a new market data normalizer
    pub fn new() -> Self {
        Self::with_config(NormalizerConfig::default())
    }

    /// Create with custom configuration
    pub fn with_config(config: NormalizerConfig) -> Self {
        Self {
            quotes: Arc::new(RwLock::new(HashMap::new())),
            venue_quotes: Arc::new(RwLock::new(HashMap::new())),
            mappings: Arc::new(RwLock::new(HashMap::new())),
            config,
            recent_trades: Arc::new(RwLock::new(Vec::new())),
        }
    }

    /// Register a surface to venue instrument mapping
    pub async fn register_mapping(
        &self,
        surface_id: &str,
        venue_id: VenueId,
        instrument_id: VenueInstrumentId,
    ) {
        let mut mappings = self.mappings.write().await;
        mappings
            .entry(surface_id.to_string())
            .or_insert_with(Vec::new)
            .push((venue_id, instrument_id));
    }

    /// Process a raw venue quote
    pub async fn process_venue_quote(&self, surface_id: &str, quote: VenueQuote) {
        // Store raw venue quote
        {
            let mut venue_quotes = self.venue_quotes.write().await;
            venue_quotes
                .entry(surface_id.to_string())
                .or_insert_with(HashMap::new)
                .insert(quote.venue_id.clone(), quote);
        }

        // Rebuild normalized quote
        self.rebuild_normalized_quote(surface_id).await;
    }

    /// Rebuild a normalized quote from all venue quotes
    async fn rebuild_normalized_quote(&self, surface_id: &str) {
        let venue_quotes = self.venue_quotes.read().await;

        if let Some(quotes_map) = venue_quotes.get(surface_id) {
            if quotes_map.is_empty() {
                return;
            }

            let now = Utc::now();
            let staleness_threshold =
                chrono::Duration::milliseconds(self.config.staleness_threshold_ms as i64);

            // Filter out stale quotes
            let valid_quotes: Vec<_> = quotes_map
                .values()
                .filter(|q| now - q.timestamp < staleness_threshold)
                .collect();

            if valid_quotes.is_empty() {
                warn!("All quotes stale for surface {}", surface_id);
                return;
            }

            // Calculate best bid/offer
            let (best_bid, best_bid_size, bid_venues) = if self.config.use_bbo_aggregation {
                self.calculate_best_bid(&valid_quotes)
            } else {
                // Use first quote
                let q = valid_quotes[0];
                (q.bid_price, q.bid_size, vec![q.venue_id.clone()])
            };

            let (best_ask, best_ask_size, ask_venues) = if self.config.use_bbo_aggregation {
                self.calculate_best_ask(&valid_quotes)
            } else {
                let q = valid_quotes[0];
                (q.ask_price, q.ask_size, vec![q.venue_id.clone()])
            };

            // Combine source venues
            let mut source_venues: Vec<_> = bid_venues;
            for v in ask_venues {
                if !source_venues.contains(&v) {
                    source_venues.push(v);
                }
            }

            let mid_price = (best_bid + best_ask) / 2.0;
            let spread_bps = NormalizedQuote::calculate_spread_bps(best_bid, best_ask);
            let quality_score = self.calculate_quality_score(&valid_quotes, spread_bps);
            let is_stale = valid_quotes
                .iter()
                .all(|q| now - q.timestamp > staleness_threshold / 2);

            let normalized = NormalizedQuote {
                surface_id: surface_id.to_string(),
                bid_price: best_bid,
                bid_size: best_bid_size,
                ask_price: best_ask,
                ask_size: best_ask_size,
                mid_price,
                spread_bps,
                source_venues,
                timestamp: now,
                is_stale,
                quality_score,
            };

            debug!(
                "Normalized quote for {}: bid={} ask={} spread={}bps quality={}",
                surface_id, best_bid, best_ask, spread_bps, quality_score
            );

            // Store normalized quote
            let mut quotes = self.quotes.write().await;
            quotes.insert(surface_id.to_string(), normalized);
        }
    }

    /// Calculate best bid from venue quotes
    fn calculate_best_bid(&self, quotes: &[&VenueQuote]) -> (f64, u64, Vec<VenueId>) {
        let mut best_bid = 0.0f64;
        let mut total_size = 0u64;
        let mut venues = Vec::new();

        for quote in quotes {
            if quote.bid_price > best_bid {
                best_bid = quote.bid_price;
                total_size = quote.bid_size;
                venues = vec![quote.venue_id.clone()];
            } else if (quote.bid_price - best_bid).abs() < f64::EPSILON {
                // Same price, aggregate size
                total_size += quote.bid_size;
                venues.push(quote.venue_id.clone());
            }
        }

        (best_bid, total_size, venues)
    }

    /// Calculate best ask from venue quotes
    fn calculate_best_ask(&self, quotes: &[&VenueQuote]) -> (f64, u64, Vec<VenueId>) {
        let mut best_ask = f64::MAX;
        let mut total_size = 0u64;
        let mut venues = Vec::new();

        for quote in quotes {
            if quote.ask_price < best_ask && quote.ask_price > 0.0 {
                best_ask = quote.ask_price;
                total_size = quote.ask_size;
                venues = vec![quote.venue_id.clone()];
            } else if (quote.ask_price - best_ask).abs() < f64::EPSILON {
                total_size += quote.ask_size;
                venues.push(quote.venue_id.clone());
            }
        }

        if best_ask == f64::MAX {
            best_ask = 0.0;
        }

        (best_ask, total_size, venues)
    }

    /// Calculate quote quality score
    fn calculate_quality_score(&self, quotes: &[&VenueQuote], spread_bps: f64) -> u8 {
        let mut score = 100u8;

        // Penalize for wide spread
        if spread_bps > self.config.max_spread_bps {
            score = score.saturating_sub(50);
        } else if spread_bps > self.config.max_spread_bps / 2.0 {
            score = score.saturating_sub(20);
        }

        // Bonus for multiple sources
        if quotes.len() > 1 {
            score = score.saturating_add(10).min(100);
        }

        // Penalize for single source
        if quotes.len() == 1 {
            score = score.saturating_sub(10);
        }

        score
    }

    /// Get a normalized quote
    pub async fn get_quote(&self, surface_id: &str) -> Option<NormalizedQuote> {
        let quotes = self.quotes.read().await;
        quotes.get(surface_id).cloned()
    }

    /// Get all normalized quotes
    pub async fn get_all_quotes(&self) -> HashMap<String, NormalizedQuote> {
        let quotes = self.quotes.read().await;
        quotes.clone()
    }

    /// Process a trade
    pub async fn process_trade(&self, trade: NormalizedTrade) {
        let mut trades = self.recent_trades.write().await;
        trades.push(trade);

        // Trim to max size
        if trades.len() > self.config.max_trades_retained {
            let excess = trades.len() - self.config.max_trades_retained;
            trades.drain(0..excess);
        }
    }

    /// Get recent trades for a surface
    pub async fn get_recent_trades(&self, surface_id: &str, limit: usize) -> Vec<NormalizedTrade> {
        let trades = self.recent_trades.read().await;
        trades
            .iter()
            .filter(|t| t.surface_id == surface_id)
            .rev()
            .take(limit)
            .cloned()
            .collect()
    }

    /// Get VWAP for a surface over recent trades
    pub async fn calculate_vwap(&self, surface_id: &str, num_trades: usize) -> Option<f64> {
        let trades = self.get_recent_trades(surface_id, num_trades).await;

        if trades.is_empty() {
            return None;
        }

        let (total_value, total_size): (f64, u64) = trades
            .iter()
            .map(|t| (t.price * t.size as f64, t.size))
            .fold((0.0, 0), |(v, s), (tv, ts)| (v + tv, s + ts));

        if total_size > 0 {
            Some(total_value / total_size as f64)
        } else {
            None
        }
    }

    /// Convert MarketDataQuote to VenueQuote
    pub fn from_market_data_quote(quote: &MarketDataQuote) -> Option<VenueQuote> {
        Some(VenueQuote {
            venue_id: quote.venue_id.clone(),
            instrument_id: quote.venue_instrument_id.clone(),
            bid_price: quote.bid_price?,
            bid_size: quote.bid_size?,
            ask_price: quote.ask_price?,
            ask_size: quote.ask_size?,
            timestamp: quote.timestamp,
        })
    }
}

impl Default for MarketDataNormalizer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_spread_calculation() {
        assert_eq!(NormalizedQuote::calculate_spread_bps(100.0, 101.0), 100.0);
        assert_eq!(NormalizedQuote::calculate_spread_bps(100.0, 100.5), 50.0);
        assert_eq!(NormalizedQuote::calculate_spread_bps(0.0, 100.0), 0.0);
    }

    #[tokio::test]
    async fn test_normalizer_creation() {
        let normalizer = MarketDataNormalizer::new();
        let quotes = normalizer.get_all_quotes().await;
        assert!(quotes.is_empty());
    }

    #[tokio::test]
    async fn test_register_mapping() {
        let normalizer = MarketDataNormalizer::new();
        normalizer
            .register_mapping("BTC-USD", "coinbase".to_string(), "BTC-USD".to_string())
            .await;
        normalizer
            .register_mapping("BTC-USD", "kraken".to_string(), "XBTUSD".to_string())
            .await;

        let mappings = normalizer.mappings.read().await;
        assert_eq!(mappings.get("BTC-USD").unwrap().len(), 2);
    }

    #[tokio::test]
    async fn test_process_venue_quote() {
        let normalizer = MarketDataNormalizer::new();

        let quote = VenueQuote {
            venue_id: "test_venue".to_string(),
            instrument_id: "TEST-USD".to_string(),
            bid_price: 100.0,
            bid_size: 1000,
            ask_price: 100.5,
            ask_size: 1000,
            timestamp: Utc::now(),
        };

        normalizer.process_venue_quote("TEST-USD", quote).await;

        let normalized = normalizer.get_quote("TEST-USD").await.unwrap();
        assert_eq!(normalized.bid_price, 100.0);
        assert_eq!(normalized.ask_price, 100.5);
        assert_eq!(normalized.mid_price, 100.25);
        assert!(normalized.spread_bps > 0.0);
    }

    #[tokio::test]
    async fn test_best_bid_aggregation() {
        let normalizer = MarketDataNormalizer::new();

        // Quote from venue A with lower bid
        let quote_a = VenueQuote {
            venue_id: "venue_a".to_string(),
            instrument_id: "TEST".to_string(),
            bid_price: 99.0,
            bid_size: 500,
            ask_price: 100.0,
            ask_size: 500,
            timestamp: Utc::now(),
        };

        // Quote from venue B with higher bid
        let quote_b = VenueQuote {
            venue_id: "venue_b".to_string(),
            instrument_id: "TEST".to_string(),
            bid_price: 99.5,
            bid_size: 1000,
            ask_price: 100.2,
            ask_size: 1000,
            timestamp: Utc::now(),
        };

        normalizer.process_venue_quote("TEST", quote_a).await;
        normalizer.process_venue_quote("TEST", quote_b).await;

        let normalized = normalizer.get_quote("TEST").await.unwrap();

        // Should use best bid (99.5) and best ask (100.0)
        assert_eq!(normalized.bid_price, 99.5);
        assert_eq!(normalized.ask_price, 100.0);
    }

    #[tokio::test]
    async fn test_trade_processing() {
        let normalizer = MarketDataNormalizer::new();

        let trade = NormalizedTrade {
            surface_id: "TEST".to_string(),
            price: 100.0,
            size: 100,
            side: TradeSide::Buy,
            venue_id: "venue_a".to_string(),
            venue_trade_id: "trade_1".to_string(),
            timestamp: Utc::now(),
            aggressor: Some(TradeSide::Buy),
        };

        normalizer.process_trade(trade).await;

        let trades = normalizer.get_recent_trades("TEST", 10).await;
        assert_eq!(trades.len(), 1);
        assert_eq!(trades[0].price, 100.0);
    }

    #[tokio::test]
    async fn test_vwap_calculation() {
        let normalizer = MarketDataNormalizer::new();

        // Add multiple trades
        for i in 0..5 {
            let trade = NormalizedTrade {
                surface_id: "TEST".to_string(),
                price: 100.0 + i as f64,
                size: 100,
                side: TradeSide::Buy,
                venue_id: "venue".to_string(),
                venue_trade_id: format!("trade_{}", i),
                timestamp: Utc::now(),
                aggressor: None,
            };
            normalizer.process_trade(trade).await;
        }

        let vwap = normalizer.calculate_vwap("TEST", 5).await.unwrap();
        // VWAP should be 102.0 (average of 100, 101, 102, 103, 104 with equal weights)
        assert!((vwap - 102.0).abs() < 0.001);
    }

    #[test]
    fn test_normalized_quote_tradeable() {
        let quote = NormalizedQuote {
            surface_id: "TEST".to_string(),
            bid_price: 100.0,
            bid_size: 1000,
            ask_price: 100.5,
            ask_size: 1000,
            mid_price: 100.25,
            spread_bps: 50.0,
            source_venues: vec!["venue".to_string()],
            timestamp: Utc::now(),
            is_stale: false,
            quality_score: 80,
        };

        assert!(quote.is_tradeable());

        // Zero bid makes it not tradeable
        let mut bad_quote = quote.clone();
        bad_quote.bid_price = 0.0;
        assert!(!bad_quote.is_tradeable());
    }

    #[test]
    fn test_config_defaults() {
        let config = NormalizerConfig::default();

        assert_eq!(config.staleness_threshold_ms, 5000);
        assert_eq!(config.min_quality_score, 50);
        assert!(config.use_bbo_aggregation);
    }
}
