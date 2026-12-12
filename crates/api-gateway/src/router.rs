//! API Router configuration
//!
//! Sets up all routes for the CFO/CRO Terminal API

use axum::{
    routing::{delete, get, post},
    Router,
};
use std::sync::Arc;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;

use crate::analytics_handlers::{self, AnalyticsState};
use crate::handlers::{self, AppState};

/// Create the API router with all endpoints
pub fn create_router(state: Arc<AppState>) -> Router {
    Router::new()
        // Health check
        .route("/health", get(handlers::health_check))
        // Portfolio endpoints
        .route("/api/v1/hedgers", get(handlers::list_hedgers))
        .route("/api/v1/portfolio/:hedger_id", get(handlers::get_portfolio))
        .route(
            "/api/v1/portfolio/:hedger_id/summary",
            get(handlers::get_portfolio_summary),
        )
        .route(
            "/api/v1/portfolio/:hedger_id/crr",
            get(handlers::get_crr_metrics),
        )
        .route(
            "/api/v1/portfolio/:hedger_id/positions",
            get(handlers::get_positions),
        )
        .route(
            "/api/v1/portfolio/:hedger_id/exposures",
            get(handlers::get_exposures),
        )
        .route(
            "/api/v1/portfolio/:hedger_id/routing",
            get(handlers::get_routing_controls),
        )
        .route(
            "/api/v1/portfolio/:hedger_id/timeline",
            get(handlers::get_timeline),
        )
        // Order endpoints
        .route(
            "/api/v1/portfolio/:hedger_id/orders",
            post(handlers::submit_order),
        )
        .route(
            "/api/v1/portfolio/:hedger_id/orders",
            get(handlers::get_order_history),
        )
        .route(
            "/api/v1/portfolio/:hedger_id/orders/:order_id",
            delete(handlers::cancel_order),
        )
        // Surface & market data endpoints
        .route("/api/v1/surfaces", get(handlers::list_surfaces))
        .route(
            "/api/v1/surfaces/:surface_id/market",
            get(handlers::get_market_data),
        )
        // Apply middleware
        .layer(TraceLayer::new_for_http())
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        )
        .with_state(state)
}

/// Create the analytics router with data terminal endpoints
pub fn create_analytics_router(state: Arc<AnalyticsState>) -> Router {
    Router::new()
        // Price data endpoints
        .route(
            "/api/v1/analytics/prices/:surface_id",
            get(analytics_handlers::get_price_history),
        )
        .route(
            "/api/v1/analytics/prices/:surface_id/latest",
            get(analytics_handlers::get_latest_price),
        )
        .route(
            "/api/v1/analytics/prices/:surface_id/ohlcv",
            get(analytics_handlers::get_ohlcv),
        )
        .route(
            "/api/v1/analytics/prices/:surface_id/twap",
            get(analytics_handlers::get_twap),
        )
        .route(
            "/api/v1/analytics/prices/:surface_id/vwap",
            get(analytics_handlers::get_vwap),
        )
        .route(
            "/api/v1/analytics/prices/:surface_id/volume-profile",
            get(analytics_handlers::get_volume_profile),
        )
        // Probability & heatmap endpoints
        .route(
            "/api/v1/analytics/probability/:surface_id",
            get(analytics_handlers::get_probability_curve),
        )
        .route(
            "/api/v1/analytics/heatmap/:surface_id",
            get(analytics_handlers::get_heatmap),
        )
        // Cross-surface analytics
        .route(
            "/api/v1/analytics/correlation",
            get(analytics_handlers::get_correlation),
        )
        // Stats
        .route(
            "/api/v1/analytics/stats",
            get(analytics_handlers::get_analytics_stats),
        )
        // Apply middleware
        .layer(TraceLayer::new_for_http())
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        )
        .with_state(state)
}

/// Create a combined router with both portfolio and analytics endpoints
pub fn create_combined_router(
    app_state: Arc<AppState>,
    analytics_state: Arc<AnalyticsState>,
) -> Router {
    let portfolio_routes = create_router(app_state);
    let analytics_routes = create_analytics_router(analytics_state);

    Router::new()
        .merge(portfolio_routes)
        .merge(analytics_routes)
}

/// Server configuration
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// Host to bind to
    pub host: String,
    /// Port to bind to
    pub port: u16,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: "0.0.0.0".to_string(),
            port: 8080,
        }
    }
}

impl ServerConfig {
    pub fn bind_addr(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_router_creation() {
        let state = Arc::new(AppState::new());
        let _router = create_router(state);
    }

    #[test]
    fn test_server_config_default() {
        let config = ServerConfig::default();
        assert_eq!(config.host, "0.0.0.0");
        assert_eq!(config.port, 8080);
        assert_eq!(config.bind_addr(), "0.0.0.0:8080");
    }
}
