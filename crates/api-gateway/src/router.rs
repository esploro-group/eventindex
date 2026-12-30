//! API Router configuration
//!
//! Sets up all routes for the CFO/CRO Terminal API, and the authentication
//! and CORS layers described by [`ApiSecurity`].

use axum::{
    http::{header, HeaderValue, Method},
    middleware::from_fn_with_state,
    routing::{delete, get, post},
    Router,
};
use std::fmt;
use std::net::SocketAddr;
use std::sync::Arc;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::trace::TraceLayer;

use crate::analytics_handlers::{self, AnalyticsState};
use crate::auth::{auth_middleware, require_permission, Authenticator, PermissionRequirement};
use crate::handlers::{self, AppState};

/// Who may call the API, and from which browser origins.
///
/// The default has no authenticator (every route is open, for local use and
/// tests) and no CORS origins (browsers refuse cross-origin calls).
#[derive(Clone, Default)]
pub struct ApiSecurity {
    /// When set, every route except `/health` needs a bearer token this
    /// authenticator accepts, and order routes need a trading role.
    pub authenticator: Option<Arc<dyn Authenticator>>,
    /// Origins allowed to call the API from a browser. Empty: none.
    pub cors_allowed_origins: Vec<HeaderValue>,
}

impl fmt::Debug for ApiSecurity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ApiSecurity")
            .field("authenticated", &self.authenticator.is_some())
            .field("cors_allowed_origins", &self.cors_allowed_origins)
            .finish()
    }
}

impl ApiSecurity {
    /// Require tokens accepted by `authenticator`.
    pub fn authenticated(authenticator: Arc<dyn Authenticator>) -> Self {
        Self {
            authenticator: Some(authenticator),
            cors_allowed_origins: Vec::new(),
        }
    }

    /// Allow browser calls from `origins` (see [`parse_cors_origin`]).
    pub fn with_cors_origins<I, S>(mut self, origins: I) -> Result<Self, String>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        for origin in origins {
            self.cors_allowed_origins
                .push(parse_cors_origin(origin.as_ref())?);
        }
        Ok(self)
    }

    fn cors_layer(&self) -> Option<CorsLayer> {
        if self.cors_allowed_origins.is_empty() {
            return None;
        }
        Some(
            CorsLayer::new()
                .allow_origin(AllowOrigin::list(self.cors_allowed_origins.clone()))
                .allow_methods([Method::GET, Method::POST, Method::DELETE])
                .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE]),
        )
    }

    /// Wrap `protected` in authentication (if configured), add the open
    /// routes, then tracing and CORS.
    fn finish<S: Clone + Send + Sync + 'static>(
        &self,
        protected: Router<S>,
        open: Router<S>,
    ) -> Router<S> {
        let protected = match &self.authenticator {
            Some(a) => protected.layer(from_fn_with_state(Arc::clone(a), auth_middleware)),
            None => protected,
        };
        let router = open.merge(protected).layer(TraceLayer::new_for_http());
        match self.cors_layer() {
            Some(cors) => router.layer(cors),
            None => router,
        }
    }

    /// Apply `requirement` to every route in `router` when authentication is on.
    fn guard<S: Clone + Send + Sync + 'static>(
        &self,
        router: Router<S>,
        requirement: PermissionRequirement,
    ) -> Router<S> {
        if self.authenticator.is_none() {
            return router;
        }
        router.route_layer(from_fn_with_state(requirement, require_permission))
    }
}

/// Parse an allowed CORS origin such as `https://terminal.example.com` or
/// `http://localhost:3000`. The wildcard `*`, paths and trailing slashes are
/// refused.
pub fn parse_cors_origin(origin: &str) -> Result<HeaderValue, String> {
    let origin = origin.trim();
    if origin == "*" {
        return Err("CORS origin `*` is not allowed: list each origin explicitly".to_string());
    }
    let rest = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))
        .ok_or_else(|| format!("CORS origin `{origin}` must start with http:// or https://"))?;
    if rest.is_empty() || rest.contains(['/', '*', '?', '#', ' ']) {
        return Err(format!(
            "CORS origin `{origin}` must be scheme://host[:port] with no path or wildcard"
        ));
    }
    HeaderValue::from_str(origin).map_err(|_| format!("CORS origin `{origin}` is not valid"))
}

/// Create the API router with no authentication and no CORS origins.
pub fn create_router(state: Arc<AppState>) -> Router {
    create_router_with(state, &ApiSecurity::default())
}

/// Create the analytics router with no authentication and no CORS origins.
pub fn create_analytics_router(state: Arc<AnalyticsState>) -> Router {
    create_analytics_router_with(state, &ApiSecurity::default())
}

/// Create a combined router with both portfolio and analytics endpoints, no
/// authentication and no CORS origins.
pub fn create_combined_router(
    app_state: Arc<AppState>,
    analytics_state: Arc<AnalyticsState>,
) -> Router {
    create_combined_router_with(app_state, analytics_state, &ApiSecurity::default())
}

/// [`create_combined_router`] with the given authentication and CORS policy.
pub fn create_combined_router_with(
    app_state: Arc<AppState>,
    analytics_state: Arc<AnalyticsState>,
    security: &ApiSecurity,
) -> Router {
    Router::new()
        .merge(create_router_with(app_state, security))
        .merge(create_analytics_router_with(analytics_state, security))
}

/// Portfolio, order and surface routes with the given security policy.
///
/// With an authenticator: `/health` stays open; portfolio routes need a token
/// for that hedger (or for all hedgers); order submission and cancellation
/// also need a trading role (CFO or Treasury); other routes need any token.
pub fn create_router_with(state: Arc<AppState>, security: &ApiSecurity) -> Router {
    let open = Router::new()
        // Health check
        .route("/health", get(handlers::health_check));

    let general = Router::new()
        .route("/api/v1/hedgers", get(handlers::list_hedgers))
        // Surface & market data endpoints
        .route("/api/v1/surfaces", get(handlers::list_surfaces))
        .route(
            "/api/v1/surfaces/:surface_id/market",
            get(handlers::get_market_data),
        );

    // Portfolio endpoints
    let portfolio = Router::new()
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
        .route(
            "/api/v1/portfolio/:hedger_id/orders",
            get(handlers::get_order_history),
        );

    // Order endpoints
    let trading = Router::new()
        .route(
            "/api/v1/portfolio/:hedger_id/orders",
            post(handlers::submit_order),
        )
        .route(
            "/api/v1/portfolio/:hedger_id/orders/:order_id",
            delete(handlers::cancel_order),
        );

    let protected = general
        .merge(security.guard(portfolio, PermissionRequirement::portfolio_view()))
        .merge(security.guard(trading, PermissionRequirement::trading()));

    security.finish(protected, open).with_state(state)
}

/// Analytics routes with the given security policy. With an authenticator,
/// every analytics route needs a token.
pub fn create_analytics_router_with(state: Arc<AnalyticsState>, security: &ApiSecurity) -> Router {
    let protected = Router::new()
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
        );

    security.finish(protected, Router::new()).with_state(state)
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
            host: "127.0.0.1".to_string(),
            port: 8080,
        }
    }
}

impl ServerConfig {
    pub fn bind_addr(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

/// Refuse to serve the API without authentication on any address other than
/// loopback, unless `allow_insecure` is set. `addrs` are the addresses the
/// host name resolves to.
pub fn check_bind(
    addrs: &[SocketAddr],
    authenticated: bool,
    allow_insecure: bool,
) -> Result<(), String> {
    if authenticated || allow_insecure {
        return Ok(());
    }
    match addrs.iter().find(|a| !a.ip().is_loopback()) {
        None if !addrs.is_empty() => Ok(()),
        None => Err("the host name resolved to no address".to_string()),
        Some(addr) => Err(format!(
            "refusing to serve the API without authentication on {addr}, which is not a \
             loopback address. Set an API key with EVENTINDEX_API_TOKEN or \
             --token-file, bind 127.0.0.1, or pass --insecure-allow-no-auth if another \
             layer authenticates every request"
        )),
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
        assert_eq!(config.host, "127.0.0.1");
        assert_eq!(config.port, 8080);
        assert_eq!(config.bind_addr(), "127.0.0.1:8080");
    }

    fn addrs(list: &[&str]) -> Vec<SocketAddr> {
        list.iter().map(|a| a.parse().unwrap()).collect()
    }

    #[test]
    fn unauthenticated_binds_are_loopback_only() {
        let loopback = addrs(&["127.0.0.1:8080", "[::1]:8080"]);
        assert!(check_bind(&loopback, false, false).is_ok());

        for any in [
            &["0.0.0.0:8080"][..],
            &["[::]:8080"],
            &["127.0.0.1:1", "10.0.0.5:1"],
        ] {
            let any = addrs(any);
            let err = check_bind(&any, false, false).unwrap_err();
            assert!(err.contains("--insecure-allow-no-auth"), "{err}");
            assert!(check_bind(&any, true, false).is_ok());
            assert!(check_bind(&any, false, true).is_ok());
        }
        assert!(check_bind(&[], false, false).is_err());
    }

    #[test]
    fn cors_origins_must_be_explicit() {
        assert!(parse_cors_origin("https://terminal.example.com").is_ok());
        assert!(parse_cors_origin("http://localhost:3000").is_ok());
        for bad in [
            "*",
            "terminal.example.com",
            "https://",
            "https://example.com/",
            "https://example.com/app",
            "https://*.example.com",
        ] {
            assert!(parse_cors_origin(bad).is_err(), "{bad}");
        }
        assert!(ApiSecurity::default().cors_layer().is_none());
    }
}
