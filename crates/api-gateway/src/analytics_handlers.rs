//! Analytics API handlers for Data Terminals
//!
//! Provides HTTP endpoints for:
//! - Price data queries
//! - Probability curve retrieval
//! - Delta-of-delay heatmaps
//! - OHLCV aggregations
//! - Cross-surface analytics

use axum::{
    extract::{Path, Query, State},
    Json,
};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use analytics::{
    AnalyticsStore, CorrelationMatrix, DeltaHeatmap, HeatmapGenerator, MemoryStore, OHLCVBar,
    PriceObservation, ProbabilityCalculator, ProbabilityCurve, StorageStats, SurfaceType,
    TimeResolution, VolumeProfile,
};

use crate::handlers::{ApiError, ApiResponse};

/// Analytics state shared across handlers
pub struct AnalyticsState {
    pub store: Arc<MemoryStore>,
    pub probability_calc: ProbabilityCalculator,
    pub heatmap_gen: HeatmapGenerator,
}

impl AnalyticsState {
    pub fn new() -> Self {
        Self {
            store: Arc::new(MemoryStore::new()),
            probability_calc: ProbabilityCalculator::default(),
            heatmap_gen: HeatmapGenerator::default(),
        }
    }

    /// Initialize with sample data for testing
    pub fn with_sample_data() -> Self {
        let state = Self::new();

        // Add sample prices in a blocking context
        let store = Arc::clone(&state.store);
        tokio::spawn(async move {
            // Simulated sample prices (no live venue feed) for the FDA surface
            for i in 0..100 {
                let price = PriceObservation::from_trade(
                    "FDA-DRUG-001",
                    0.55 + (i as f64 * 0.002) + ((i as f64 * 0.1).sin() * 0.05),
                    (100 + i * 10) as u64,
                    "sim-venue",
                );
                let _ = store.store_price(price).await;
            }

            // Add sample prices for macro surface
            for i in 0..100 {
                let price = PriceObservation::from_trade(
                    "CPI-2024-Q1",
                    0.45 + (i as f64 * 0.001) + ((i as f64 * 0.15).cos() * 0.03),
                    (200 + i * 5) as u64,
                    "sim-venue",
                );
                let _ = store.store_price(price).await;
            }
        });

        state
    }
}

impl Default for AnalyticsState {
    fn default() -> Self {
        Self::new()
    }
}

// ============ Query Parameters ============

/// Time range query parameters
#[derive(Debug, Deserialize)]
pub struct TimeRangeQuery {
    /// Start time (ISO 8601)
    pub from: Option<String>,
    /// End time (ISO 8601)
    pub to: Option<String>,
    /// Lookback in hours (alternative to from/to)
    pub lookback_hours: Option<i64>,
}

impl TimeRangeQuery {
    pub fn resolve(&self) -> (DateTime<Utc>, DateTime<Utc>) {
        let to = self
            .to
            .as_ref()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or_else(Utc::now);

        let from = self
            .from
            .as_ref()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or_else(|| {
                let hours = self.lookback_hours.unwrap_or(24);
                to - Duration::hours(hours)
            });

        (from, to)
    }
}

/// OHLCV query parameters
#[derive(Debug, Deserialize)]
pub struct OHLCVQuery {
    #[serde(flatten)]
    pub time_range: TimeRangeQuery,
    /// Resolution: second, minute, 5min, 15min, hour, 4hour, day, week
    pub resolution: Option<String>,
}

/// Correlation query parameters
#[derive(Debug, Deserialize)]
pub struct CorrelationQuery {
    #[serde(flatten)]
    pub time_range: TimeRangeQuery,
    /// Comma-separated surface IDs
    pub surfaces: String,
}

/// Heatmap query parameters
#[derive(Debug, Deserialize)]
pub struct HeatmapQuery {
    /// Resolution date (ISO 8601)
    pub resolution_date: String,
    /// Surface type: fda, clinical, earnings, economic, regulatory, generic
    pub surface_type: Option<String>,
}

// ============ Response Types ============

/// Price history response
#[derive(Debug, Serialize)]
pub struct PriceHistoryResponse {
    pub surface_id: String,
    pub prices: Vec<PriceDataPoint>,
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    pub count: usize,
}

/// Simplified price data point for API response
#[derive(Debug, Serialize)]
pub struct PriceDataPoint {
    pub timestamp: DateTime<Utc>,
    pub mid: f64,
    pub bid: Option<f64>,
    pub ask: Option<f64>,
    pub volume: Option<u64>,
}

impl From<&PriceObservation> for PriceDataPoint {
    fn from(obs: &PriceObservation) -> Self {
        Self {
            timestamp: obs.timestamp,
            mid: obs.mid,
            bid: obs.bid,
            ask: obs.ask,
            volume: obs.volume,
        }
    }
}

/// OHLCV response
#[derive(Debug, Serialize)]
pub struct OHLCVResponse {
    pub surface_id: String,
    pub resolution: String,
    pub bars: Vec<OHLCVBar>,
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
}

/// Probability curve response (wraps analytics type)
#[derive(Debug, Serialize)]
pub struct ProbabilityCurveResponse {
    pub surface_id: String,
    pub implied_probability: f64,
    pub confidence_lower: f64,
    pub confidence_upper: f64,
    pub days_to_resolution: i32,
    pub method: String,
    pub curve_points: Vec<CurvePointResponse>,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct CurvePointResponse {
    pub days_offset: i32,
    pub date: DateTime<Utc>,
    pub probability: f64,
    pub std_error: f64,
}

impl From<ProbabilityCurve> for ProbabilityCurveResponse {
    fn from(curve: ProbabilityCurve) -> Self {
        Self {
            surface_id: curve.surface_id,
            implied_probability: curve.implied_probability,
            confidence_lower: curve.confidence_lower,
            confidence_upper: curve.confidence_upper,
            days_to_resolution: curve.days_to_resolution,
            method: format!("{:?}", curve.method),
            curve_points: curve
                .curve_points
                .into_iter()
                .map(|p| CurvePointResponse {
                    days_offset: p.days_offset,
                    date: p.date,
                    probability: p.probability,
                    std_error: p.std_error,
                })
                .collect(),
            timestamp: curve.timestamp,
        }
    }
}

/// Heatmap response (wraps analytics type)
#[derive(Debug, Serialize)]
pub struct HeatmapResponse {
    pub surface_id: String,
    pub resolution_date: DateTime<Utc>,
    pub cells: Vec<HeatmapCellResponse>,
    pub max_delta: f64,
    pub min_delta: f64,
    pub avg_delta: f64,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct HeatmapCellResponse {
    pub delay_days: i32,
    pub delta: f64,
    pub dollar_impact: f64,
    pub confidence: f64,
}

impl From<DeltaHeatmap> for HeatmapResponse {
    fn from(heatmap: DeltaHeatmap) -> Self {
        Self {
            surface_id: heatmap.surface_id,
            resolution_date: heatmap.resolution_date,
            cells: heatmap
                .cells
                .into_iter()
                .map(|c| HeatmapCellResponse {
                    delay_days: c.delay_days,
                    delta: c.delta,
                    dollar_impact: c.dollar_impact,
                    confidence: c.confidence,
                })
                .collect(),
            max_delta: heatmap.max_delta,
            min_delta: heatmap.min_delta,
            avg_delta: heatmap.avg_delta,
            timestamp: heatmap.timestamp,
        }
    }
}

// ============ Handlers ============

/// Get price history for a surface
pub async fn get_price_history(
    State(state): State<Arc<AnalyticsState>>,
    Path(surface_id): Path<String>,
    Query(query): Query<TimeRangeQuery>,
) -> Result<Json<ApiResponse<PriceHistoryResponse>>, ApiError> {
    let (from, to) = query.resolve();

    let prices = state
        .store
        .query_prices(&surface_id, from, to, TimeResolution::Minute)
        .await
        .map_err(|e| ApiError::new(&e.to_string()))?;

    let response = PriceHistoryResponse {
        surface_id: surface_id.clone(),
        prices: prices.iter().map(|p| p.into()).collect(),
        from,
        to,
        count: prices.len(),
    };

    Ok(Json(ApiResponse::success(response)))
}

/// Get latest price for a surface
pub async fn get_latest_price(
    State(state): State<Arc<AnalyticsState>>,
    Path(surface_id): Path<String>,
) -> Result<Json<ApiResponse<PriceDataPoint>>, ApiError> {
    let price = state
        .store
        .get_latest_price(&surface_id)
        .await
        .map_err(|e| ApiError::new(&e.to_string()))?
        .ok_or_else(|| ApiError::not_found("Price"))?;

    Ok(Json(ApiResponse::success((&price).into())))
}

/// Get OHLCV bars for a surface
pub async fn get_ohlcv(
    State(state): State<Arc<AnalyticsState>>,
    Path(surface_id): Path<String>,
    Query(query): Query<OHLCVQuery>,
) -> Result<Json<ApiResponse<OHLCVResponse>>, ApiError> {
    let (from, to) = query.time_range.resolve();

    let resolution = match query.resolution.as_deref() {
        Some("second") => TimeResolution::Second,
        Some("minute") | None => TimeResolution::Minute,
        Some("5min") => TimeResolution::FiveMinutes,
        Some("15min") => TimeResolution::FifteenMinutes,
        Some("hour") => TimeResolution::Hour,
        Some("4hour") => TimeResolution::FourHours,
        Some("day") => TimeResolution::Day,
        Some("week") => TimeResolution::Week,
        Some(other) => return Err(ApiError::new(&format!("Invalid resolution: {}", other))),
    };

    let bars = state
        .store
        .get_ohlcv(&surface_id, from, to, resolution)
        .await
        .map_err(|e| ApiError::new(&e.to_string()))?;

    let response = OHLCVResponse {
        surface_id,
        resolution: format!("{:?}", resolution),
        bars,
        from,
        to,
    };

    Ok(Json(ApiResponse::success(response)))
}

/// Get TWAP for a surface
pub async fn get_twap(
    State(state): State<Arc<AnalyticsState>>,
    Path(surface_id): Path<String>,
    Query(query): Query<TimeRangeQuery>,
) -> Result<Json<ApiResponse<f64>>, ApiError> {
    let (from, to) = query.resolve();

    let twap = state
        .store
        .get_twap(&surface_id, from, to)
        .await
        .map_err(|e| ApiError::new(&e.to_string()))?;

    Ok(Json(ApiResponse::success(twap)))
}

/// Get VWAP for a surface
pub async fn get_vwap(
    State(state): State<Arc<AnalyticsState>>,
    Path(surface_id): Path<String>,
    Query(query): Query<TimeRangeQuery>,
) -> Result<Json<ApiResponse<f64>>, ApiError> {
    let (from, to) = query.resolve();

    let vwap = state
        .store
        .get_vwap(&surface_id, from, to)
        .await
        .map_err(|e| ApiError::new(&e.to_string()))?;

    Ok(Json(ApiResponse::success(vwap)))
}

/// Get volume profile for a surface
pub async fn get_volume_profile(
    State(state): State<Arc<AnalyticsState>>,
    Path(surface_id): Path<String>,
    Query(query): Query<TimeRangeQuery>,
) -> Result<Json<ApiResponse<VolumeProfile>>, ApiError> {
    let (from, to) = query.resolve();

    let profile = state
        .store
        .get_volume_profile(&surface_id, from, to, 20)
        .await
        .map_err(|e| ApiError::new(&e.to_string()))?;

    Ok(Json(ApiResponse::success(profile)))
}

/// Get probability curve for a surface
pub async fn get_probability_curve(
    State(state): State<Arc<AnalyticsState>>,
    Path(surface_id): Path<String>,
    Query(query): Query<HeatmapQuery>,
) -> Result<Json<ApiResponse<ProbabilityCurveResponse>>, ApiError> {
    let resolution_date = DateTime::parse_from_rfc3339(&query.resolution_date)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|_| ApiError::new("Invalid resolution_date format"))?;

    let curve = state
        .probability_calc
        .calculate_from_store(state.store.as_ref(), &surface_id, resolution_date, 7)
        .await
        .map_err(|e| ApiError::new(&e.to_string()))?;

    Ok(Json(ApiResponse::success(curve.into())))
}

/// Get delta-of-delay heatmap for a surface
pub async fn get_heatmap(
    State(state): State<Arc<AnalyticsState>>,
    Path(surface_id): Path<String>,
    Query(query): Query<HeatmapQuery>,
) -> Result<Json<ApiResponse<HeatmapResponse>>, ApiError> {
    let resolution_date = DateTime::parse_from_rfc3339(&query.resolution_date)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|_| ApiError::new("Invalid resolution_date format"))?;

    let surface_type = match query.surface_type.as_deref() {
        Some("fda") => SurfaceType::FDAApproval,
        Some("clinical") => SurfaceType::ClinicalTrial,
        Some("earnings") => SurfaceType::Earnings,
        Some("economic") => SurfaceType::EconomicData,
        Some("regulatory") => SurfaceType::Regulatory,
        _ => SurfaceType::Generic,
    };

    let heatmap = state
        .heatmap_gen
        .generate_from_store(
            state.store.as_ref(),
            &surface_id,
            resolution_date,
            surface_type,
            30,
        )
        .await
        .map_err(|e| ApiError::new(&e.to_string()))?;

    Ok(Json(ApiResponse::success(heatmap.into())))
}

/// Get correlation matrix between surfaces
pub async fn get_correlation(
    State(state): State<Arc<AnalyticsState>>,
    Query(query): Query<CorrelationQuery>,
) -> Result<Json<ApiResponse<CorrelationMatrix>>, ApiError> {
    let (from, to) = query.time_range.resolve();

    let surface_ids: Vec<String> = query
        .surfaces
        .split(',')
        .map(|s| s.trim().to_string())
        .collect();

    if surface_ids.len() < 2 {
        return Err(ApiError::new(
            "At least 2 surfaces required for correlation",
        ));
    }

    let matrix = state
        .store
        .get_correlation_matrix(&surface_ids, from, to)
        .await
        .map_err(|e| ApiError::new(&e.to_string()))?;

    Ok(Json(ApiResponse::success(matrix)))
}

/// Get analytics storage stats
pub async fn get_analytics_stats(
    State(state): State<Arc<AnalyticsState>>,
) -> Result<Json<ApiResponse<StorageStats>>, ApiError> {
    let stats = state
        .store
        .get_storage_stats()
        .await
        .map_err(|e| ApiError::new(&e.to_string()))?;

    Ok(Json(ApiResponse::success(stats)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_time_range_query_resolve() {
        let query = TimeRangeQuery {
            from: None,
            to: None,
            lookback_hours: Some(48),
        };

        let (from, to) = query.resolve();
        let diff = to - from;
        assert_eq!(diff.num_hours(), 48);
    }

    #[test]
    fn test_analytics_state_creation() {
        let state = AnalyticsState::new();
        assert!(Arc::strong_count(&state.store) >= 1);
    }
}
