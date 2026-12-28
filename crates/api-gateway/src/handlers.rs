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
use compliance_router::{
    ComplianceChecker, ComplianceContext, ComplianceDecision, ComplianceResult, HedgerInfo,
    OrderInfo, PolicyGraph, SurfaceInfo as CheckedSurface,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use uuid::Uuid;

use crate::portfolio::{PortfolioService, SurfaceInfo, PAYOUT_PER_CONTRACT};
use crate::types::*;

/// Application state shared across handlers
pub struct AppState {
    pub portfolio_service: PortfolioService,
    /// Pre-trade checks for submitted orders: the same router the MCP tool
    /// `check_order_compliance` runs.
    pub compliance: ComplianceChecker,
    /// Orders accepted by `submit_order`, by id. Kept in memory only.
    orders: RwLock<HashMap<Uuid, StoredOrder>>,
}

/// An order accepted by `submit_order`.
#[derive(Debug, Clone)]
struct StoredOrder {
    order_id: Uuid,
    hedger_id: String,
    request: OrderRequest,
    status: OrderResponseStatus,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl AppState {
    /// The demo dataset and the default compliance policy.
    pub fn new() -> Self {
        Self::with_portfolio(PortfolioService::with_sample_data())
    }

    /// A portfolio service with the default compliance policy.
    pub fn with_portfolio(portfolio_service: PortfolioService) -> Self {
        Self::with_policy(portfolio_service, PolicyGraph::new())
    }

    /// A portfolio service with a given compliance policy.
    pub fn with_policy(portfolio_service: PortfolioService, policy: PolicyGraph) -> Self {
        Self {
            portfolio_service,
            compliance: ComplianceChecker::new(policy),
            orders: RwLock::new(HashMap::new()),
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
pub async fn health_check() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "healthy".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        uptime_seconds: 0, // Would track actual uptime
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

/// Body of a `422` from `submit_order`: the order failed the pre-trade check.
#[derive(Debug, Serialize)]
pub struct OrderRejection {
    pub success: bool,
    pub error: String,
    /// The full pre-trade result: decision, violations, warnings and required
    /// attestations.
    pub compliance: ComplianceResult,
    pub timestamp: DateTime<Utc>,
}

/// Build the compliance router's context for an order ticket.
///
/// `OrderRequest` carries no hedger tier, jurisdiction, roles or retail flag,
/// so they come from the hedger's [`crate::HedgerProfile`]. The surface's
/// taxonomy is its category in lower case, and listed surfaces are treated as
/// EQC approved. Notional is the quantity at the limit price, else at the
/// surface's last price, else at the full payout per contract. The order
/// carries no attestations.
fn order_compliance_context(
    state: &AppState,
    hedger_id: &str,
    surface: &SurfaceInfo,
    request: &OrderRequest,
    order_id: Uuid,
    order_time: DateTime<Utc>,
) -> Option<ComplianceContext> {
    let profile = state.portfolio_service.hedger_profile(hedger_id)?;
    let position = state
        .portfolio_service
        .net_position(hedger_id, &surface.surface_id)?;
    let unit_price = request
        .price
        .or_else(|| {
            state
                .portfolio_service
                .get_market_data(&surface.surface_id)
                .and_then(|m| m.last_price)
        })
        .unwrap_or(PAYOUT_PER_CONTRACT);
    Some(ComplianceContext {
        hedger: HedgerInfo {
            id: hedger_id.to_string(),
            tier: profile.tier,
            jurisdiction: profile.jurisdiction.trim().to_ascii_uppercase(),
            roles: profile.roles.iter().map(|r| r.to_lowercase()).collect(),
            is_retail: profile.is_retail,
            compliance_status: profile.compliance_status,
        },
        surface: CheckedSurface {
            id: surface.surface_id.clone(),
            taxonomy: surface.category.as_str().to_lowercase(),
            surface_type: "interval".into(),
            is_eqc_approved: true,
            event_times: surface.expected_resolution.into_iter().collect(),
        },
        order: OrderInfo {
            id: order_id.to_string(),
            side: match request.side {
                OrderSide::Buy => eventindex_shared::OrderSide::Buy,
                OrderSide::Sell => eventindex_shared::OrderSide::Sell,
            },
            quantity: request.quantity,
            price: None,
            notional_value: request.quantity as f64 * unit_price,
            order_time,
        },
        existing_positions: HashMap::from([(surface.surface_id.clone(), position)]),
        attestations: Vec::new(),
    })
}

/// Why the compliance router did not clear an order, for the error string.
fn rejection_reason(result: &ComplianceResult) -> String {
    match &result.decision {
        ComplianceDecision::Rejected { reason } => reason.clone(),
        ComplianceDecision::RequiresAttestation => {
            let kinds: Vec<&str> = result
                .required_attestations
                .iter()
                .map(|a| a.attestation_type.as_str())
                .collect();
            format!(
                "attestation required ({}); the REST order endpoint does not take attestations",
                kinds.join(", ")
            )
        }
        ComplianceDecision::PendingReview => "pending compliance review".to_string(),
        ComplianceDecision::Approved => "not approved".to_string(),
    }
}

/// Submit an order
///
/// Checks that the hedger and surface exist (`404` otherwise) and runs the
/// compliance router's pre-trade check. An order it does not clear gets a
/// `422` with the result and is not stored. A cleared order is stored and
/// acknowledged with `202`; nothing is routed to a venue.
pub async fn submit_order(
    State(state): State<Arc<AppState>>,
    Path(hedger_id): Path<String>,
    Json(request): Json<OrderRequest>,
) -> Response {
    if state.portfolio_service.hedger_profile(&hedger_id).is_none() {
        return ApiError::not_found("Portfolio").into_response();
    }
    let Some(surface) = state.portfolio_service.get_surface(&request.surface_id) else {
        return ApiError::not_found("Surface").into_response();
    };

    let order_id = Uuid::new_v4();
    let now = Utc::now();
    let Some(ctx) = order_compliance_context(&state, &hedger_id, &surface, &request, order_id, now)
    else {
        return ApiError::not_found("Portfolio").into_response();
    };
    let result = state.compliance.check(&ctx);
    if !result.approved {
        let rejection = OrderRejection {
            success: false,
            error: format!(
                "Order rejected by compliance: {}",
                rejection_reason(&result)
            ),
            compliance: result,
            timestamp: now,
        };
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(rejection)).into_response();
    }

    state.orders.write().unwrap().insert(
        order_id,
        StoredOrder {
            order_id,
            hedger_id: hedger_id.clone(),
            request: request.clone(),
            status: OrderResponseStatus::Accepted,
            created_at: now,
            updated_at: now,
        },
    );

    let response = OrderResponse {
        order_id,
        status: OrderResponseStatus::Accepted,
        filled_quantity: 0,
        average_price: None,
        message: Some(format!(
            "Order accepted for {} on {}",
            hedger_id, request.surface_id
        )),
        timestamp: now,
        compliance: Some(result),
    };

    (StatusCode::ACCEPTED, Json(ApiResponse::success(response))).into_response()
}

/// Cancel an order
///
/// Only an order this server accepted for the same hedger can be cancelled;
/// any other id is a `404`. Cancelling twice returns the cancelled order again.
pub async fn cancel_order(
    State(state): State<Arc<AppState>>,
    Path((hedger_id, order_id)): Path<(String, Uuid)>,
) -> Result<Json<ApiResponse<OrderResponse>>, ApiError> {
    let mut orders = state.orders.write().unwrap();
    let order = orders
        .get_mut(&order_id)
        .filter(|o| o.hedger_id == hedger_id)
        .ok_or_else(|| ApiError::not_found("Order"))?;

    let now = Utc::now();
    let message = if order.status == OrderResponseStatus::Cancelled {
        format!("Order {} was already cancelled for {}", order_id, hedger_id)
    } else {
        order.status = OrderResponseStatus::Cancelled;
        order.updated_at = now;
        format!("Order {} cancelled for {}", order_id, hedger_id)
    };

    Ok(Json(ApiResponse::success(OrderResponse {
        order_id,
        status: order.status,
        filled_quantity: 0,
        average_price: None,
        message: Some(message),
        timestamp: now,
        compliance: None,
    })))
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
///
/// The orders this server accepted for the hedger, newest first. Orders the
/// compliance router rejected are not stored, so they never appear here.
pub async fn get_order_history(
    State(state): State<Arc<AppState>>,
    Path(hedger_id): Path<String>,
    Query(query): Query<OrderHistoryQuery>,
) -> Result<Json<ApiResponse<Vec<OrderHistoryItem>>>, ApiError> {
    if state.portfolio_service.hedger_profile(&hedger_id).is_none() {
        return Err(ApiError::not_found("Portfolio"));
    }
    let orders = state.orders.read().unwrap();
    let mut items: Vec<&StoredOrder> = orders
        .values()
        .filter(|o| o.hedger_id == hedger_id)
        .filter(|o| {
            query
                .surface_id
                .as_ref()
                .is_none_or(|id| &o.request.surface_id == id)
        })
        .filter(|o| {
            query
                .status
                .as_ref()
                .is_none_or(|s| format!("{:?}", o.status).eq_ignore_ascii_case(s))
        })
        .collect();
    items.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then(a.order_id.cmp(&b.order_id))
    });
    let history = items
        .into_iter()
        .take(query.limit.unwrap_or(20))
        .map(|o| OrderHistoryItem {
            order_id: o.order_id,
            surface_id: o.request.surface_id.clone(),
            side: o.request.side,
            quantity: o.request.quantity,
            price: o.request.price,
            status: o.status,
            filled_quantity: 0,
            average_price: None,
            created_at: o.created_at,
            updated_at: o.updated_at,
        })
        .collect();

    Ok(Json(ApiResponse::success(history)))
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
