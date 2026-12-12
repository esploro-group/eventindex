//! Real-Time Analytics Pipeline
//!
//! Processes incoming market data and generates analytics events in real-time.
//! Supports streaming computation of:
//! - OHLCV bar aggregation
//! - Moving averages
//! - Probability curve updates
//! - Alert generation

use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc, RwLock};
use tracing::{debug, info, warn};

use crate::heatmap::{HeatmapGenerator, SurfaceType};
use crate::probability::ProbabilityCalculator;
use crate::store::{AnalyticsResult, AnalyticsStore, TimeResolution};
use crate::types::*;

/// Pipeline configuration
#[derive(Debug, Clone)]
pub struct PipelineConfig {
    /// Bar aggregation interval
    pub bar_interval: TimeResolution,
    /// Probability curve update interval (seconds)
    pub probability_update_secs: u64,
    /// Heatmap update interval (seconds)
    pub heatmap_update_secs: u64,
    /// Maximum events to buffer before flush
    pub buffer_size: usize,
    /// Flush interval (milliseconds)
    pub flush_interval_ms: u64,
    /// Correlation alert threshold
    pub correlation_alert_threshold: f64,
}

impl Default for PipelineConfig {
    fn default() -> Self {
        Self {
            bar_interval: TimeResolution::Minute,
            probability_update_secs: 60,
            heatmap_update_secs: 300,
            buffer_size: 1000,
            flush_interval_ms: 100,
            correlation_alert_threshold: 0.9,
        }
    }
}

/// Surface metadata for analytics
#[derive(Debug, Clone)]
pub struct SurfaceMetadata {
    pub surface_id: String,
    pub surface_type: SurfaceType,
    pub resolution_date: DateTime<Utc>,
    pub category: String,
}

/// Real-time analytics pipeline
pub struct AnalyticsPipeline<S: AnalyticsStore> {
    /// Storage backend
    store: Arc<S>,
    /// Pipeline configuration
    config: PipelineConfig,
    /// Surface metadata registry
    surfaces: Arc<RwLock<HashMap<String, SurfaceMetadata>>>,
    /// Bar aggregation state
    bar_state: Arc<RwLock<HashMap<String, BarAggregator>>>,
    /// Event output channel
    event_tx: broadcast::Sender<AnalyticsEvent>,
    /// Input channel for prices
    price_rx: Option<mpsc::Receiver<PriceObservation>>,
    /// Price input sender (for external use)
    price_tx: mpsc::Sender<PriceObservation>,
    /// Probability calculator
    probability_calc: ProbabilityCalculator,
    /// Heatmap generator
    heatmap_gen: HeatmapGenerator,
    /// Running flag
    running: Arc<RwLock<bool>>,
}

impl<S: AnalyticsStore + 'static> AnalyticsPipeline<S> {
    /// Create a new analytics pipeline
    pub fn new(store: Arc<S>, config: PipelineConfig) -> Self {
        let (event_tx, _) = broadcast::channel(10000);
        let (price_tx, price_rx) = mpsc::channel(config.buffer_size);

        Self {
            store,
            config,
            surfaces: Arc::new(RwLock::new(HashMap::new())),
            bar_state: Arc::new(RwLock::new(HashMap::new())),
            event_tx,
            price_rx: Some(price_rx),
            price_tx,
            probability_calc: ProbabilityCalculator::default(),
            heatmap_gen: HeatmapGenerator::default(),
            running: Arc::new(RwLock::new(false)),
        }
    }

    /// Register a surface for analytics
    pub async fn register_surface(&self, metadata: SurfaceMetadata) {
        let mut surfaces = self.surfaces.write().await;
        surfaces.insert(metadata.surface_id.clone(), metadata);
    }

    /// Get input channel for sending prices
    pub fn price_sender(&self) -> mpsc::Sender<PriceObservation> {
        self.price_tx.clone()
    }

    /// Subscribe to analytics events
    pub fn subscribe(&self) -> broadcast::Receiver<AnalyticsEvent> {
        self.event_tx.subscribe()
    }

    /// Process a single price observation
    pub async fn process_price(&self, price: PriceObservation) -> AnalyticsResult<()> {
        // Store the price
        self.store.store_price(price.clone()).await?;

        // Update bar aggregation
        self.update_bar(&price).await?;

        // Emit price event
        let _ = self.event_tx.send(AnalyticsEvent::Price(price));

        Ok(())
    }

    /// Start the pipeline processing loop
    pub async fn start(&mut self) -> AnalyticsResult<()> {
        *self.running.write().await = true;
        info!("Analytics pipeline starting");

        // Take ownership of the receiver
        let mut price_rx = self
            .price_rx
            .take()
            .expect("Pipeline can only be started once");

        let store = Arc::clone(&self.store);
        let surfaces = Arc::clone(&self.surfaces);
        let bar_state = Arc::clone(&self.bar_state);
        let event_tx = self.event_tx.clone();
        let config = self.config.clone();
        let running = Arc::clone(&self.running);
        let probability_calc = self.probability_calc.clone();
        let heatmap_gen = self.heatmap_gen.clone();

        // Main processing task
        tokio::spawn(async move {
            let mut price_buffer: Vec<PriceObservation> = Vec::with_capacity(config.buffer_size);
            let mut last_flush = Utc::now();
            let mut last_prob_update = Utc::now();
            let mut last_heatmap_update = Utc::now();

            while *running.read().await {
                // Non-blocking receive with timeout
                match tokio::time::timeout(
                    std::time::Duration::from_millis(config.flush_interval_ms),
                    price_rx.recv(),
                )
                .await
                {
                    Ok(Some(price)) => {
                        price_buffer.push(price);
                    }
                    Ok(None) => {
                        // Channel closed
                        break;
                    }
                    Err(_) => {
                        // Timeout - continue with flush check
                    }
                }

                let now = Utc::now();

                // Flush buffer if needed
                if !price_buffer.is_empty()
                    && (price_buffer.len() >= config.buffer_size
                        || (now - last_flush).num_milliseconds() >= config.flush_interval_ms as i64)
                {
                    if let Err(e) = store.store_prices_batch(price_buffer.clone()).await {
                        warn!("Failed to store price batch: {}", e);
                    }

                    // Update bars and emit events
                    for price in &price_buffer {
                        Self::update_bar_static(&bar_state, &event_tx, price, &config).await;
                        let _ = event_tx.send(AnalyticsEvent::Price(price.clone()));
                    }

                    price_buffer.clear();
                    last_flush = now;
                }

                // Periodic probability curve updates
                if (now - last_prob_update).num_seconds() >= config.probability_update_secs as i64 {
                    Self::update_probability_curves(
                        &store,
                        &surfaces,
                        &event_tx,
                        &probability_calc,
                    )
                    .await;
                    last_prob_update = now;
                }

                // Periodic heatmap updates
                if (now - last_heatmap_update).num_seconds() >= config.heatmap_update_secs as i64 {
                    Self::update_heatmaps(&store, &surfaces, &event_tx, &heatmap_gen).await;
                    last_heatmap_update = now;
                }
            }

            info!("Analytics pipeline stopped");
        });

        Ok(())
    }

    /// Stop the pipeline
    pub async fn stop(&self) {
        *self.running.write().await = false;
    }

    /// Check if pipeline is running
    pub async fn is_running(&self) -> bool {
        *self.running.read().await
    }

    // ============ Internal Methods ============

    async fn update_bar(&self, price: &PriceObservation) -> AnalyticsResult<()> {
        Self::update_bar_static(&self.bar_state, &self.event_tx, price, &self.config).await;
        Ok(())
    }

    async fn update_bar_static(
        bar_state: &Arc<RwLock<HashMap<String, BarAggregator>>>,
        event_tx: &broadcast::Sender<AnalyticsEvent>,
        price: &PriceObservation,
        config: &PipelineConfig,
    ) {
        let mut state = bar_state.write().await;
        let aggregator = state
            .entry(price.surface_id.clone())
            .or_insert_with(|| BarAggregator::new(config.bar_interval));

        if let Some(completed_bar) = aggregator.add_price(price) {
            debug!(
                "Bar closed for {}: O={:.4} H={:.4} L={:.4} C={:.4}",
                price.surface_id,
                completed_bar.open,
                completed_bar.high,
                completed_bar.low,
                completed_bar.close
            );

            let _ = event_tx.send(AnalyticsEvent::BarClosed {
                surface_id: price.surface_id.clone(),
                bar: completed_bar,
            });
        }
    }

    async fn update_probability_curves(
        store: &Arc<S>,
        surfaces: &Arc<RwLock<HashMap<String, SurfaceMetadata>>>,
        event_tx: &broadcast::Sender<AnalyticsEvent>,
        calc: &ProbabilityCalculator,
    ) {
        let surfaces = surfaces.read().await;

        for (surface_id, metadata) in surfaces.iter() {
            match calc
                .calculate_from_store(store.as_ref(), surface_id, metadata.resolution_date, 7)
                .await
            {
                Ok(curve) => {
                    if let Err(e) = store.store_probability_curve(curve.clone()).await {
                        warn!(
                            "Failed to store probability curve for {}: {}",
                            surface_id, e
                        );
                    }
                    let _ = event_tx.send(AnalyticsEvent::ProbabilityCurve(curve));
                }
                Err(e) => {
                    debug!(
                        "Could not calculate probability curve for {}: {}",
                        surface_id, e
                    );
                }
            }
        }
    }

    async fn update_heatmaps(
        store: &Arc<S>,
        surfaces: &Arc<RwLock<HashMap<String, SurfaceMetadata>>>,
        event_tx: &broadcast::Sender<AnalyticsEvent>,
        gen: &HeatmapGenerator,
    ) {
        let surfaces = surfaces.read().await;

        for (surface_id, metadata) in surfaces.iter() {
            match gen
                .generate_from_store(
                    store.as_ref(),
                    surface_id,
                    metadata.resolution_date,
                    metadata.surface_type.clone(),
                    30,
                )
                .await
            {
                Ok(heatmap) => {
                    if let Err(e) = store.store_heatmap(heatmap.clone()).await {
                        warn!("Failed to store heatmap for {}: {}", surface_id, e);
                    }
                    let _ = event_tx.send(AnalyticsEvent::Heatmap(heatmap));
                }
                Err(e) => {
                    debug!("Could not generate heatmap for {}: {}", surface_id, e);
                }
            }
        }
    }
}

/// Clone implementation for ProbabilityCalculator
impl Clone for ProbabilityCalculator {
    fn clone(&self) -> Self {
        ProbabilityCalculator::default()
    }
}

/// Clone implementation for HeatmapGenerator
impl Clone for HeatmapGenerator {
    fn clone(&self) -> Self {
        HeatmapGenerator::default()
    }
}

/// Bar aggregation state for a single surface
struct BarAggregator {
    resolution: TimeResolution,
    current_bar: Option<OHLCVBar>,
    current_bucket: i64,
}

impl BarAggregator {
    fn new(resolution: TimeResolution) -> Self {
        Self {
            resolution,
            current_bar: None,
            current_bucket: 0,
        }
    }

    /// Add a price and return completed bar if bucket changed
    fn add_price(&mut self, price: &PriceObservation) -> Option<OHLCVBar> {
        let bucket = price.timestamp.timestamp() / self.resolution.as_seconds();

        // Check if we need to close the current bar
        if bucket != self.current_bucket && self.current_bar.is_some() {
            let completed = self.current_bar.take();
            self.current_bucket = bucket;
            self.start_new_bar(price);
            return completed;
        }

        // Update or start bar
        match &mut self.current_bar {
            Some(bar) => {
                bar.high = bar.high.max(price.mid);
                bar.low = bar.low.min(price.mid);
                bar.close = price.mid;
                bar.volume += price.volume.unwrap_or(0);
                if price.trade_price.is_some() {
                    bar.trade_count += 1;
                }
            }
            None => {
                self.current_bucket = bucket;
                self.start_new_bar(price);
            }
        }

        None
    }

    fn start_new_bar(&mut self, price: &PriceObservation) {
        let bucket_start =
            DateTime::from_timestamp(self.current_bucket * self.resolution.as_seconds(), 0)
                .unwrap_or(Utc::now());

        self.current_bar = Some(OHLCVBar {
            timestamp: bucket_start,
            open: price.mid,
            high: price.mid,
            low: price.mid,
            close: price.mid,
            volume: price.volume.unwrap_or(0),
            trade_count: if price.trade_price.is_some() { 1 } else { 0 },
        });
    }
}

/// Simple stream processor for analytics
pub struct StreamProcessor {
    /// Moving average window sizes
    ma_windows: Vec<usize>,
    /// Price history per surface
    price_history: HashMap<String, Vec<f64>>,
    /// Max history length
    max_history: usize,
}

impl Default for StreamProcessor {
    fn default() -> Self {
        Self {
            ma_windows: vec![5, 10, 20, 50],
            price_history: HashMap::new(),
            max_history: 100,
        }
    }
}

impl StreamProcessor {
    /// Process a price and return computed metrics
    pub fn process(&mut self, price: &PriceObservation) -> ProcessedMetrics {
        let history = self
            .price_history
            .entry(price.surface_id.clone())
            .or_default();

        history.push(price.mid);
        if history.len() > self.max_history {
            history.remove(0);
        }

        // Compute moving averages
        let moving_averages: HashMap<usize, f64> = self
            .ma_windows
            .iter()
            .filter_map(|&window| {
                if history.len() >= window {
                    let sum: f64 = history[history.len() - window..].iter().sum();
                    Some((window, sum / window as f64))
                } else {
                    None
                }
            })
            .collect();

        // Compute volatility
        let volatility = if history.len() >= 10 {
            let returns: Vec<f64> = history
                .windows(2)
                .map(|w| (w[1] - w[0]) / w[0].max(0.001))
                .collect();
            let mean: f64 = returns.iter().sum::<f64>() / returns.len() as f64;
            let var: f64 =
                returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / returns.len() as f64;
            Some(var.sqrt())
        } else {
            None
        };

        // Compute momentum
        let momentum = if history.len() >= 20 {
            Some(history[history.len() - 1] - history[history.len() - 20])
        } else {
            None
        };

        ProcessedMetrics {
            surface_id: price.surface_id.clone(),
            timestamp: price.timestamp,
            current_price: price.mid,
            moving_averages,
            volatility,
            momentum,
        }
    }
}

/// Computed metrics from stream processing
#[derive(Debug, Clone)]
pub struct ProcessedMetrics {
    pub surface_id: String,
    pub timestamp: DateTime<Utc>,
    pub current_price: f64,
    pub moving_averages: HashMap<usize, f64>,
    pub volatility: Option<f64>,
    pub momentum: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::MemoryStore;
    use chrono::Duration;

    #[tokio::test]
    async fn test_pipeline_creation() {
        let store = Arc::new(MemoryStore::new());
        let config = PipelineConfig::default();
        let pipeline = AnalyticsPipeline::new(store, config);

        assert!(!pipeline.is_running().await);
    }

    #[tokio::test]
    async fn test_surface_registration() {
        let store = Arc::new(MemoryStore::new());
        let pipeline = AnalyticsPipeline::new(store, PipelineConfig::default());

        let metadata = SurfaceMetadata {
            surface_id: "FDA-001".to_string(),
            surface_type: SurfaceType::FDAApproval,
            resolution_date: Utc::now() + Duration::days(30),
            category: "pharma".to_string(),
        };

        pipeline.register_surface(metadata).await;

        let surfaces = pipeline.surfaces.read().await;
        assert!(surfaces.contains_key("FDA-001"));
    }

    #[tokio::test]
    async fn test_price_processing() {
        let store = Arc::new(MemoryStore::new());
        let pipeline = AnalyticsPipeline::new(store.clone(), PipelineConfig::default());

        let price = PriceObservation::new("FDA-001", 0.65, "test");
        pipeline.process_price(price).await.unwrap();

        let latest = store.get_latest_price("FDA-001").await.unwrap();
        assert!(latest.is_some());
        assert_eq!(latest.unwrap().mid, 0.65);
    }

    #[test]
    fn test_bar_aggregation() {
        let mut aggregator = BarAggregator::new(TimeResolution::Minute);

        // First price starts a bar
        let p1 = PriceObservation::new("TEST", 0.50, "test");
        assert!(aggregator.add_price(&p1).is_none());
        assert!(aggregator.current_bar.is_some());

        // More prices update the bar
        let p2 = PriceObservation::new("TEST", 0.55, "test");
        let p3 = PriceObservation::new("TEST", 0.48, "test");
        let p4 = PriceObservation::new("TEST", 0.52, "test");

        aggregator.add_price(&p2);
        aggregator.add_price(&p3);
        aggregator.add_price(&p4);

        let bar = aggregator.current_bar.as_ref().unwrap();
        assert_eq!(bar.open, 0.50);
        assert_eq!(bar.high, 0.55);
        assert_eq!(bar.low, 0.48);
        assert_eq!(bar.close, 0.52);
    }

    #[test]
    fn test_stream_processor() {
        let mut processor = StreamProcessor::default();

        // Add prices
        for i in 0..25 {
            let price = PriceObservation::new("TEST", 0.50 + (i as f64 * 0.01), "test");
            let metrics = processor.process(&price);

            if i >= 4 {
                assert!(metrics.moving_averages.contains_key(&5));
            }
            if i >= 19 {
                assert!(metrics.momentum.is_some());
            }
        }
    }

    #[test]
    fn test_moving_averages() {
        let mut processor = StreamProcessor::default();

        // Add 10 prices
        for i in 0..10 {
            let price = PriceObservation::new("TEST", (i + 1) as f64, "test");
            processor.process(&price);
        }

        let final_price = PriceObservation::new("TEST", 11.0, "test");
        let metrics = processor.process(&final_price);

        // MA5 should be average of last 5: (7+8+9+10+11)/5 = 9
        let ma5 = metrics.moving_averages.get(&5).unwrap();
        assert!((ma5 - 9.0).abs() < 0.01);

        // MA10 should be average of last 10: (2+3+4+5+6+7+8+9+10+11)/10 = 6.5
        let ma10 = metrics.moving_averages.get(&10).unwrap();
        assert!((ma10 - 6.5).abs() < 0.01);
    }
}
