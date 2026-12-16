//! In-Memory Analytics Storage Backend
//!
//! Simple in-memory implementation of the AnalyticsStore trait.
//! Useful for testing and development without external dependencies.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::sync::RwLock;

use crate::store::*;
use crate::types::*;

/// In-memory analytics store
pub struct MemoryStore {
    prices: RwLock<Vec<PriceObservation>>,
    probability_curves: RwLock<Vec<ProbabilityCurve>>,
    heatmaps: RwLock<Vec<DeltaHeatmap>>,
    max_records: usize,
}

impl MemoryStore {
    /// Create a new in-memory store with default capacity
    pub fn new() -> Self {
        Self {
            prices: RwLock::new(Vec::new()),
            probability_curves: RwLock::new(Vec::new()),
            heatmaps: RwLock::new(Vec::new()),
            max_records: 100_000,
        }
    }

    /// Create with custom max records limit
    pub fn with_capacity(max_records: usize) -> Self {
        Self {
            prices: RwLock::new(Vec::with_capacity(max_records / 10)),
            probability_curves: RwLock::new(Vec::new()),
            heatmaps: RwLock::new(Vec::new()),
            max_records,
        }
    }

    /// Trim oldest records if over capacity
    fn trim_if_needed<T>(data: &mut Vec<T>, max: usize) {
        if data.len() > max {
            let to_remove = data.len() - max;
            data.drain(0..to_remove);
        }
    }
}

impl Default for MemoryStore {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl AnalyticsStore for MemoryStore {
    fn backend_name(&self) -> &str {
        "memory"
    }

    async fn health_check(&self) -> AnalyticsResult<bool> {
        Ok(true)
    }

    // ============ Price/Trade Data ============

    async fn store_price(&self, price: PriceObservation) -> AnalyticsResult<()> {
        let mut prices = self.prices.write().unwrap();
        prices.push(price);
        Self::trim_if_needed(&mut prices, self.max_records);
        Ok(())
    }

    async fn store_prices_batch(&self, batch: Vec<PriceObservation>) -> AnalyticsResult<()> {
        let mut prices = self.prices.write().unwrap();
        prices.extend(batch);
        Self::trim_if_needed(&mut prices, self.max_records);
        Ok(())
    }

    async fn query_prices(
        &self,
        surface_id: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        _resolution: TimeResolution,
    ) -> AnalyticsResult<Vec<PriceObservation>> {
        let prices = self.prices.read().unwrap();
        let filtered: Vec<_> = prices
            .iter()
            .filter(|p| p.surface_id == surface_id && p.timestamp >= from && p.timestamp <= to)
            .cloned()
            .collect();
        Ok(filtered)
    }

    async fn get_latest_price(
        &self,
        surface_id: &str,
    ) -> AnalyticsResult<Option<PriceObservation>> {
        let prices = self.prices.read().unwrap();
        let latest = prices
            .iter()
            .filter(|p| p.surface_id == surface_id)
            .max_by_key(|p| p.timestamp)
            .cloned();
        Ok(latest)
    }

    // ============ Probability Curves ============

    async fn store_probability_curve(&self, curve: ProbabilityCurve) -> AnalyticsResult<()> {
        let mut curves = self.probability_curves.write().unwrap();
        curves.push(curve);
        Self::trim_if_needed(&mut curves, self.max_records / 10);
        Ok(())
    }

    async fn query_probability_curves(
        &self,
        surface_id: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> AnalyticsResult<Vec<ProbabilityCurve>> {
        let curves = self.probability_curves.read().unwrap();
        let filtered: Vec<_> = curves
            .iter()
            .filter(|c| c.surface_id == surface_id && c.timestamp >= from && c.timestamp <= to)
            .cloned()
            .collect();
        Ok(filtered)
    }

    async fn get_latest_probability_curve(
        &self,
        surface_id: &str,
    ) -> AnalyticsResult<Option<ProbabilityCurve>> {
        let curves = self.probability_curves.read().unwrap();
        let latest = curves
            .iter()
            .filter(|c| c.surface_id == surface_id)
            .max_by_key(|c| c.timestamp)
            .cloned();
        Ok(latest)
    }

    // ============ Heatmap Data ============

    async fn store_heatmap(&self, heatmap: DeltaHeatmap) -> AnalyticsResult<()> {
        let mut heatmaps = self.heatmaps.write().unwrap();
        heatmaps.push(heatmap);
        Self::trim_if_needed(&mut heatmaps, self.max_records / 100);
        Ok(())
    }

    async fn query_heatmaps(
        &self,
        surface_id: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> AnalyticsResult<Vec<DeltaHeatmap>> {
        let heatmaps = self.heatmaps.read().unwrap();
        let filtered: Vec<_> = heatmaps
            .iter()
            .filter(|h| h.surface_id == surface_id && h.timestamp >= from && h.timestamp <= to)
            .cloned()
            .collect();
        Ok(filtered)
    }

    async fn get_latest_heatmap(&self, surface_id: &str) -> AnalyticsResult<Option<DeltaHeatmap>> {
        let heatmaps = self.heatmaps.read().unwrap();
        let latest = heatmaps
            .iter()
            .filter(|h| h.surface_id == surface_id)
            .max_by_key(|h| h.timestamp)
            .cloned();
        Ok(latest)
    }

    // ============ Aggregations ============

    async fn get_ohlcv(
        &self,
        surface_id: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        resolution: TimeResolution,
    ) -> AnalyticsResult<Vec<OHLCVBar>> {
        let prices = self.prices.read().unwrap();
        let filtered: Vec<_> = prices
            .iter()
            .filter(|p| p.surface_id == surface_id && p.timestamp >= from && p.timestamp <= to)
            .collect();

        if filtered.is_empty() {
            return Ok(Vec::new());
        }

        // Group by time bucket
        let bucket_secs = resolution.as_seconds();
        let mut bars: HashMap<i64, Vec<&PriceObservation>> = HashMap::new();

        for price in &filtered {
            let bucket = price.timestamp.timestamp() / bucket_secs;
            bars.entry(bucket).or_default().push(price);
        }

        let mut result: Vec<OHLCVBar> = bars
            .into_iter()
            .map(|(bucket, prices)| {
                let timestamp =
                    DateTime::from_timestamp(bucket * bucket_secs, 0).unwrap_or(Utc::now());

                let open = prices.first().map(|p| p.mid).unwrap_or(0.0);
                let close = prices.last().map(|p| p.mid).unwrap_or(0.0);
                let high = prices
                    .iter()
                    .map(|p| p.mid)
                    .fold(f64::NEG_INFINITY, f64::max);
                let low = prices.iter().map(|p| p.mid).fold(f64::INFINITY, f64::min);
                let volume: u64 = prices.iter().filter_map(|p| p.volume).sum();
                let trade_count = prices.iter().filter(|p| p.trade_price.is_some()).count() as u64;

                OHLCVBar {
                    timestamp,
                    open,
                    high,
                    low,
                    close,
                    volume,
                    trade_count,
                }
            })
            .collect();

        result.sort_by_key(|b| b.timestamp);
        Ok(result)
    }

    async fn get_volume_profile(
        &self,
        surface_id: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        bucket_count: usize,
    ) -> AnalyticsResult<VolumeProfile> {
        let prices = self.prices.read().unwrap();
        let filtered: Vec<_> = prices
            .iter()
            .filter(|p| {
                p.surface_id == surface_id
                    && p.timestamp >= from
                    && p.timestamp <= to
                    && p.volume.is_some()
            })
            .collect();

        if filtered.is_empty() {
            return Ok(VolumeProfile {
                surface_id: surface_id.to_string(),
                from,
                to,
                buckets: Vec::new(),
                poc: 0.0,
                value_area_high: 0.0,
                value_area_low: 0.0,
            });
        }

        let min_price = filtered.iter().map(|p| p.mid).fold(f64::INFINITY, f64::min);
        let max_price = filtered
            .iter()
            .map(|p| p.mid)
            .fold(f64::NEG_INFINITY, f64::max);
        let bucket_size = (max_price - min_price) / bucket_count as f64;

        let mut buckets: Vec<VolumeBucket> = (0..bucket_count)
            .map(|i| {
                let price = min_price + (i as f64 + 0.5) * bucket_size;
                VolumeBucket {
                    price,
                    volume: 0,
                    buy_volume: 0,
                    sell_volume: 0,
                }
            })
            .collect();

        for price in &filtered {
            let bucket_idx = ((price.mid - min_price) / bucket_size) as usize;
            let bucket_idx = bucket_idx.min(bucket_count - 1);
            if let Some(vol) = price.volume {
                buckets[bucket_idx].volume += vol;
            }
        }

        // Find POC
        let poc = buckets
            .iter()
            .max_by_key(|b| b.volume)
            .map(|b| b.price)
            .unwrap_or(0.0);

        // Calculate value area (simplified)
        let total_volume: u64 = buckets.iter().map(|b| b.volume).sum();
        let value_area_target = (total_volume as f64 * 0.7) as u64;
        let mut value_area_volume = 0u64;
        let mut va_high = poc;
        let mut va_low = poc;

        // Expand from POC until 70% of volume
        let poc_idx = buckets.iter().position(|b| b.price == poc).unwrap_or(0);
        let mut high_idx = poc_idx;
        let mut low_idx = poc_idx;

        while value_area_volume < value_area_target {
            let high_vol = buckets.get(high_idx + 1).map(|b| b.volume).unwrap_or(0);
            let low_vol = if low_idx > 0 {
                buckets.get(low_idx - 1).map(|b| b.volume).unwrap_or(0)
            } else {
                0
            };

            if high_vol >= low_vol && high_idx + 1 < bucket_count {
                high_idx += 1;
                value_area_volume += buckets[high_idx].volume;
                va_high = buckets[high_idx].price;
            } else if low_idx > 0 {
                low_idx -= 1;
                value_area_volume += buckets[low_idx].volume;
                va_low = buckets[low_idx].price;
            } else {
                break;
            }
        }

        Ok(VolumeProfile {
            surface_id: surface_id.to_string(),
            from,
            to,
            buckets,
            poc,
            value_area_high: va_high,
            value_area_low: va_low,
        })
    }

    async fn get_twap(
        &self,
        surface_id: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> AnalyticsResult<f64> {
        let prices = self.prices.read().unwrap();
        let mut filtered: Vec<_> = prices
            .iter()
            .filter(|p| p.surface_id == surface_id && p.timestamp >= from && p.timestamp <= to)
            .map(|p| (p.timestamp, p.mid))
            .collect();
        drop(prices);

        filtered.sort_by_key(|&(timestamp, _)| timestamp);
        let Some(&(_, last_mid)) = filtered.last() else {
            return Err(AnalyticsError::NotFound(format!(
                "No prices for {} in range",
                surface_id
            )));
        };

        let mut end = to;
        let mut weighted = 0.0;
        for (timestamp, mid) in filtered.into_iter().rev() {
            weighted += mid * (end - timestamp).as_seconds_f64();
            end = timestamp;
        }
        if end == to {
            return Ok(last_mid);
        }
        Ok(weighted / (to - end).as_seconds_f64())
    }

    async fn get_vwap(
        &self,
        surface_id: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> AnalyticsResult<f64> {
        // Compute VWAP in a separate scope to avoid holding RwLock across await
        let vwap_result = {
            let prices = self.prices.read().unwrap();
            let filtered: Vec<_> = prices
                .iter()
                .filter(|p| {
                    p.surface_id == surface_id
                        && p.timestamp >= from
                        && p.timestamp <= to
                        && p.volume.is_some()
                })
                .collect();

            if filtered.is_empty() {
                None // Will fall back to TWAP
            } else {
                let total_volume: u64 = filtered.iter().filter_map(|p| p.volume).sum();
                if total_volume == 0 {
                    None // Will fall back to TWAP
                } else {
                    let weighted_sum: f64 = filtered
                        .iter()
                        .map(|p| p.mid * p.volume.unwrap_or(0) as f64)
                        .sum();
                    Some(weighted_sum / total_volume as f64)
                }
            }
        };

        match vwap_result {
            Some(vwap) => Ok(vwap),
            None => self.get_twap(surface_id, from, to).await,
        }
    }

    // ============ Cross-Surface Analytics ============

    async fn get_correlation_matrix(
        &self,
        surface_ids: &[String],
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> AnalyticsResult<CorrelationMatrix> {
        let prices = self.prices.read().unwrap();
        let n = surface_ids.len();

        // Get price series for each surface
        let mut series: HashMap<String, Vec<f64>> = HashMap::new();
        for surface_id in surface_ids {
            let prices_for_surface: Vec<f64> = prices
                .iter()
                .filter(|p| p.surface_id == *surface_id && p.timestamp >= from && p.timestamp <= to)
                .map(|p| p.mid)
                .collect();
            series.insert(surface_id.clone(), prices_for_surface);
        }

        // Calculate correlation matrix
        let mut correlations = vec![0.0; n * n];
        let min_len = series.values().map(|v| v.len()).min().unwrap_or(0);

        for i in 0..n {
            for j in 0..n {
                if i == j {
                    correlations[i * n + j] = 1.0;
                } else {
                    let series_i = &series[&surface_ids[i]];
                    let series_j = &series[&surface_ids[j]];

                    if series_i.len() >= 2 && series_j.len() >= 2 {
                        let corr = pearson_correlation(
                            &series_i[..min_len.min(series_i.len())],
                            &series_j[..min_len.min(series_j.len())],
                        );
                        correlations[i * n + j] = corr;
                    }
                }
            }
        }

        Ok(CorrelationMatrix {
            surface_ids: surface_ids.to_vec(),
            correlations,
            from,
            to,
            data_points: min_len as u64,
        })
    }

    async fn get_category_stats(
        &self,
        _category: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> AnalyticsResult<CategoryStats> {
        // Simplified implementation - would need category info in real version
        Ok(CategoryStats {
            category: _category.to_string(),
            surface_count: 0,
            total_volume: 0,
            avg_probability: 0.0,
            avg_spread: 0.0,
            volatility: 0.0,
            most_active_surface: None,
            from,
            to,
        })
    }

    // ============ Maintenance ============

    async fn compact(&self) -> AnalyticsResult<()> {
        // No-op for memory store
        Ok(())
    }

    async fn get_storage_stats(&self) -> AnalyticsResult<StorageStats> {
        let prices = self.prices.read().unwrap();
        let curves = self.probability_curves.read().unwrap();
        let heatmaps = self.heatmaps.read().unwrap();

        let total_records = prices.len() + curves.len() + heatmaps.len();

        let oldest = prices.iter().map(|p| p.timestamp).min();
        let newest = prices.iter().map(|p| p.timestamp).max();

        let surface_count = prices
            .iter()
            .map(|p| &p.surface_id)
            .collect::<std::collections::HashSet<_>>()
            .len();

        Ok(StorageStats {
            backend: "memory".to_string(),
            total_records: total_records as u64,
            disk_usage_bytes: None,
            memory_usage_bytes: Some((total_records * 200) as u64), // Rough estimate
            oldest_record: oldest,
            newest_record: newest,
            surface_count: surface_count as u64,
        })
    }
}

/// Calculate Pearson correlation coefficient
fn pearson_correlation(x: &[f64], y: &[f64]) -> f64 {
    let n = x.len().min(y.len());
    if n < 2 {
        return 0.0;
    }

    let mean_x: f64 = x[..n].iter().sum::<f64>() / n as f64;
    let mean_y: f64 = y[..n].iter().sum::<f64>() / n as f64;

    let mut cov = 0.0;
    let mut var_x = 0.0;
    let mut var_y = 0.0;

    for i in 0..n {
        let dx = x[i] - mean_x;
        let dy = y[i] - mean_y;
        cov += dx * dy;
        var_x += dx * dx;
        var_y += dy * dy;
    }

    if var_x == 0.0 || var_y == 0.0 {
        return 0.0;
    }

    cov / (var_x.sqrt() * var_y.sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    #[tokio::test]
    async fn test_memory_store_price_operations() {
        let store = MemoryStore::new();

        // Store prices
        let price1 = PriceObservation::new("SURFACE-001", 0.65, "test");
        let price2 = PriceObservation::new("SURFACE-001", 0.66, "test");
        let price3 = PriceObservation::new("SURFACE-002", 0.45, "test");

        store.store_price(price1).await.unwrap();
        store.store_price(price2).await.unwrap();
        store.store_price(price3).await.unwrap();

        // Query latest
        let latest = store.get_latest_price("SURFACE-001").await.unwrap();
        assert!(latest.is_some());
        assert_eq!(latest.unwrap().mid, 0.66);

        // Query range
        let from = Utc::now() - Duration::hours(1);
        let to = Utc::now() + Duration::hours(1);
        let prices = store
            .query_prices("SURFACE-001", from, to, TimeResolution::Minute)
            .await
            .unwrap();
        assert_eq!(prices.len(), 2);
    }

    #[tokio::test]
    async fn test_memory_store_twap() {
        let store = MemoryStore::new();
        crate::store::tests::check_twap(&store).await;
    }

    #[tokio::test]
    async fn test_memory_store_twap_boundaries() {
        let store = MemoryStore::new();
        crate::store::tests::check_twap_boundaries(&store).await;
    }

    #[tokio::test]
    async fn test_memory_store_ohlcv() {
        let store = MemoryStore::new();

        // Store trades
        let trade1 = PriceObservation::from_trade("SURFACE-001", 0.50, 100, "test");
        let trade2 = PriceObservation::from_trade("SURFACE-001", 0.55, 200, "test");
        let trade3 = PriceObservation::from_trade("SURFACE-001", 0.48, 150, "test");
        let trade4 = PriceObservation::from_trade("SURFACE-001", 0.52, 100, "test");

        store.store_price(trade1).await.unwrap();
        store.store_price(trade2).await.unwrap();
        store.store_price(trade3).await.unwrap();
        store.store_price(trade4).await.unwrap();

        let from = Utc::now() - Duration::hours(1);
        let to = Utc::now() + Duration::hours(1);
        let bars = store
            .get_ohlcv("SURFACE-001", from, to, TimeResolution::Hour)
            .await
            .unwrap();

        assert!(!bars.is_empty());
        let bar = &bars[0];
        assert_eq!(bar.high, 0.55);
        assert_eq!(bar.low, 0.48);
        assert_eq!(bar.volume, 550);
    }

    #[tokio::test]
    async fn test_pearson_correlation() {
        // Perfect positive correlation
        let x = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        let y = vec![2.0, 4.0, 6.0, 8.0, 10.0];
        let corr = pearson_correlation(&x, &y);
        assert!((corr - 1.0).abs() < 0.001);

        // Perfect negative correlation
        let y_neg = vec![10.0, 8.0, 6.0, 4.0, 2.0];
        let corr_neg = pearson_correlation(&x, &y_neg);
        assert!((corr_neg + 1.0).abs() < 0.001);
    }

    #[tokio::test]
    async fn test_storage_stats() {
        let store = MemoryStore::new();

        let price = PriceObservation::new("SURFACE-001", 0.65, "test");
        store.store_price(price).await.unwrap();

        let stats = store.get_storage_stats().await.unwrap();
        assert_eq!(stats.backend, "memory");
        assert_eq!(stats.total_records, 1);
        assert_eq!(stats.surface_count, 1);
    }
}
