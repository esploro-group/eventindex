//! REST API handlers for CFO/CRO Terminal
//!
//! Provides HTTP endpoints for:
//! - Portfolio management
//! - Position queries
//! - Order submission
//! - Market data
//! - CRR metrics

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Instant;
use uuid::Uuid;

use crate::portfolio::PortfolioService;
use crate::types::*;

/// Application state shared across handlers
pub struct AppState {
    pub portfolio_service: PortfolioService,
    started_at: Instant,
}

impl AppState {
    pub fn new() -> Self {
        Self::with_portfolio(PortfolioService::with_sample_data())
    }

    pub fn with_portfolio(portfolio_service: PortfolioService) -> Self {
        Self {
            portfolio_service,
            started_at: Instant::now(),
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

/// API response wrapper
#[derive(Debug, Serialize)]
pub struct ApiResponse<T> {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub timestamp: DateTime<Utc>,
}

impl<T: Serialize> ApiResponse<T> {
    pub fn success(data: T) -> Self {
        Self {
            success: true,
            data: Some(data),
            error: None,
            timestamp: Utc::now(),
        }
    }
}

/// API error response
#[derive(Debug, Serialize)]
pub struct ApiError {
    pub success: bool,
    pub error: String,
    pub timestamp: DateTime<Utc>,
}

impl ApiError {
    pub fn new(message: &str) -> Self {
        Self {
            success: false,
            error: message.to_string(),
            timestamp: Utc::now(),
        }
    }

    pub fn not_found(resource: &str) -> Self {
        Self::new(&format!("{} not found", resource))
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (StatusCode::NOT_FOUND, Json(self)).into_response()
    }
}

// ============ Health Check ============

/// Health check response
#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: String,
    pub version: String,
    pub uptime_seconds: u64,
}

/// Health check endpoint
pub async fn health_check(State(state): State<Arc<AppState>>) -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "healthy".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        uptime_seconds: state.started_at.elapsed().as_secs(),
    })
}

// ============ Portfolio Endpoints ============

/// Get portfolio view for a hedger
pub async fn get_portfolio(
    State(state): State<Arc<AppState>>,
    Path(hedger_id): Path<String>,
) -> Result<Json<ApiResponse<PortfolioView>>, ApiError> {
    state
        .portfolio_service
        .get_portfolio_view(&hedger_id)
        .map(|portfolio| Json(ApiResponse::success(portfolio)))
        .ok_or_else(|| ApiError::not_found("Portfolio"))
}

/// List all hedgers (for admin)
pub async fn list_hedgers(State(state): State<Arc<AppState>>) -> Json<ApiResponse<Vec<String>>> {
    let hedgers = state.portfolio_service.list_hedgers();
    Json(ApiResponse::success(hedgers))
}

/// Get CRR metrics for a hedger
pub async fn get_crr_metrics(
    State(state): State<Arc<AppState>>,
    Path(hedger_id): Path<String>,
) -> Result<Json<ApiResponse<CRRDashboard>>, ApiError> {
    state
        .portfolio_service
        .get_portfolio_view(&hedger_id)
        .map(|portfolio| Json(ApiResponse::success(portfolio.crr_metrics)))
        .ok_or_else(|| ApiError::not_found("Portfolio"))
}

/// Get positions for a hedger
pub async fn get_positions(
    State(state): State<Arc<AppState>>,
    Path(hedger_id): Path<String>,
) -> Result<Json<ApiResponse<Vec<SurfacePosition>>>, ApiError> {
    state
        .portfolio_service
        .get_portfolio_view(&hedger_id)
        .map(|portfolio| Json(ApiResponse::success(portfolio.surfaces)))
        .ok_or_else(|| ApiError::not_found("Portfolio"))
}

/// Get unhedged exposures for a hedger
pub async fn get_exposures(
    State(state): State<Arc<AppState>>,
    Path(hedger_id): Path<String>,
) -> Result<Json<ApiResponse<Vec<UnhedgedExposure>>>, ApiError> {
    state
        .portfolio_service
        .get_portfolio_view(&hedger_id)
        .map(|portfolio| Json(ApiResponse::success(portfolio.unhedged_exposures)))
        .ok_or_else(|| ApiError::not_found("Portfolio"))
}

/// Get routing controls for a hedger
pub async fn get_routing_controls(
    State(state): State<Arc<AppState>>,
    Path(hedger_id): Path<String>,
) -> Result<Json<ApiResponse<RoutingControls>>, ApiError> {
    state
        .portfolio_service
        .get_portfolio_view(&hedger_id)
        .map(|portfolio| Json(ApiResponse::success(portfolio.routing_controls)))
        .ok_or_else(|| ApiError::not_found("Portfolio"))
}

// ============ Surface & Market Data Endpoints ============

/// List all available surfaces
pub async fn list_surfaces(
    State(state): State<Arc<AppState>>,
) -> Json<ApiResponse<Vec<SurfaceListItem>>> {
    let surfaces = state.portfolio_service.list_surfaces();
    let items: Vec<SurfaceListItem> = surfaces
        .into_iter()
        .map(|s| SurfaceListItem {
            surface_id: s.surface_id,
            name: s.name,
            category: s.category,
            status: s.status,
            expected_resolution: s.expected_resolution,
        })
        .collect();
    Json(ApiResponse::success(items))
}

/// Surface list item (lighter than full surface info)
#[derive(Debug, Serialize)]
pub struct SurfaceListItem {
    pub surface_id: String,
    pub name: String,
    pub category: SurfaceCategory,
    pub status: PositionStatus,
    pub expected_resolution: Option<DateTime<Utc>>,
}

/// Get market data for a surface
pub async fn get_market_data(
    State(state): State<Arc<AppState>>,
    Path(surface_id): Path<String>,
) -> Result<Json<ApiResponse<MarketDataSnapshot>>, ApiError> {
    state
        .portfolio_service
        .get_market_data(&surface_id)
        .map(|data| Json(ApiResponse::success(data)))
        .ok_or_else(|| ApiError::not_found("Surface"))
}

// ============ Order Endpoints ============

/// Submit an order
pub async fn submit_order(
    State(_state): State<Arc<AppState>>,
    Path(hedger_id): Path<String>,
    Json(request): Json<OrderRequest>,
) -> (StatusCode, Json<ApiResponse<OrderResponse>>) {
    // In production, this would validate and route the order
    // For now, return a simulated response
    let response = OrderResponse {
        order_id: Uuid::new_v4(),
        status: OrderResponseStatus::Accepted,
        filled_quantity: 0,
        average_price: None,
        message: Some(format!(
            "Order accepted for {} on {}",
            hedger_id, request.surface_id
        )),
        timestamp: Utc::now(),
    };

    (StatusCode::ACCEPTED, Json(ApiResponse::success(response)))
}

/// Cancel an order
pub async fn cancel_order(
    State(_state): State<Arc<AppState>>,
    Path((hedger_id, order_id)): Path<(String, Uuid)>,
) -> Json<ApiResponse<OrderResponse>> {
    let response = OrderResponse {
        order_id,
        status: OrderResponseStatus::Cancelled,
        filled_quantity: 0,
        average_price: None,
        message: Some(format!("Order {} cancelled for {}", order_id, hedger_id)),
        timestamp: Utc::now(),
    };

    Json(ApiResponse::success(response))
}

/// Query parameters for order history
#[derive(Debug, Deserialize)]
pub struct OrderHistoryQuery {
    pub surface_id: Option<String>,
    pub status: Option<String>,
    pub limit: Option<usize>,
}

/// Order history item
#[derive(Debug, Serialize)]
pub struct OrderHistoryItem {
    pub order_id: Uuid,
    pub surface_id: String,
    pub side: OrderSide,
    pub quantity: u64,
    pub price: Option<f64>,
    pub status: OrderResponseStatus,
    pub filled_quantity: u64,
    pub average_price: Option<f64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Get order history for a hedger
pub async fn get_order_history(
    State(_state): State<Arc<AppState>>,
    Path(_hedger_id): Path<String>,
    Query(query): Query<OrderHistoryQuery>,
) -> Json<ApiResponse<Vec<OrderHistoryItem>>> {
    // In production, would query from order store
    // Return sample data for now
    let limit = query.limit.unwrap_or(20);
    let sample_orders: Vec<OrderHistoryItem> = (0..limit.min(5))
        .map(|i| OrderHistoryItem {
            order_id: Uuid::new_v4(),
            surface_id: query
                .surface_id
                .clone()
                .unwrap_or_else(|| format!("SURFACE-{}", i)),
            side: if i % 2 == 0 {
                OrderSide::Buy
            } else {
                OrderSide::Sell
            },
            quantity: 1000 + (i * 500) as u64,
            price: Some(0.50 + (i as f64 * 0.05)),
            status: OrderResponseStatus::Filled,
            filled_quantity: 1000 + (i * 500) as u64,
            average_price: Some(0.50 + (i as f64 * 0.05)),
            created_at: Utc::now() - chrono::Duration::hours(i as i64 * 24),
            updated_at: Utc::now() - chrono::Duration::hours(i as i64 * 24),
        })
        .collect();

    Json(ApiResponse::success(sample_orders))
}

// ============ Timeline Endpoints ============

/// Get risk timeline events
pub async fn get_timeline(
    State(state): State<Arc<AppState>>,
    Path(hedger_id): Path<String>,
) -> Result<Json<ApiResponse<Vec<TimelineEvent>>>, ApiError> {
    state
        .portfolio_service
        .get_portfolio_view(&hedger_id)
        .map(|portfolio| Json(ApiResponse::success(portfolio.crr_metrics.risk_timeline)))
        .ok_or_else(|| ApiError::not_found("Portfolio"))
}

// ============ Analytics Endpoints ============

/// Portfolio summary for quick overview
#[derive(Debug, Serialize)]
pub struct PortfolioSummary {
    pub hedger_id: String,
    pub total_positions: usize,
    pub total_notional: f64,
    pub total_pnl: f64,
    /// Calendar-risk reduction (%); `None` when there is no exposure.
    pub crr: Option<f64>,
    pub unhedged_count: usize,
    pub unhedged_value: f64,
}

/// Get portfolio summary
pub async fn get_portfolio_summary(
    State(state): State<Arc<AppState>>,
    Path(hedger_id): Path<String>,
) -> Result<Json<ApiResponse<PortfolioSummary>>, ApiError> {
    let portfolio = state
        .portfolio_service
        .get_portfolio_view(&hedger_id)
        .ok_or_else(|| ApiError::not_found("Portfolio"))?;

    let total_notional: f64 = portfolio.surfaces.iter().map(|p| p.notional_value).sum();
    let total_pnl: f64 = portfolio
        .surfaces
        .iter()
        .map(|p| p.unrealized_pnl + p.realized_pnl)
        .sum();
    let unhedged_value: f64 = portfolio
        .unhedged_exposures
        .iter()
        .map(|e| e.estimated_impact * e.probability)
        .sum();

    let summary = PortfolioSummary {
        hedger_id: portfolio.hedger_id,
        total_positions: portfolio.surfaces.len(),
        total_notional,
        total_pnl,
        crr: portfolio.crr_metrics.calendar_risk_reduction,
        unhedged_count: portfolio.unhedged_exposures.len(),
        unhedged_value,
    };

    Ok(Json(ApiResponse::success(summary)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_api_response_success() {
        let response = ApiResponse::success("test data");
        assert!(response.success);
        assert_eq!(response.data, Some("test data"));
        assert!(response.error.is_none());
    }

    #[test]
    fn test_api_error() {
        let error = ApiError::not_found("Portfolio");
        assert!(!error.success);
        assert!(error.error.contains("not found"));
    }

    #[test]
    fn test_app_state_creation() {
        let state = AppState::new();
        let hedgers = state.portfolio_service.list_hedgers();
        assert!(!hedgers.is_empty());
    }
}
