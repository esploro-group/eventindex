//! Authentication, authorisation and CORS on the combined router, over HTTP.

use std::sync::Arc;

use api_gateway::{
    create_combined_router_with, AnalyticsState, ApiSecurity, AppState, Session, SessionStore,
    StaticTokens, UserRole,
};
use reqwest::{Method, StatusCode};
use serde_json::{json, Value};

const HEDGER: &str = "HEDGE-PHARMA-001";
const TREASURY: &str = "treasury-key-treasury-key-treasury-key";
const OBSERVER: &str = "observer-key-observer-key-observer-key";
const OTHER_HEDGER: &str = "other-hedger-key-other-hedger-key-0000";
const ALL_HEDGERS: &str = "all-hedgers-key-all-hedgers-key-000000";

fn tokens() -> StaticTokens {
    let mut t = StaticTokens::new();
    let key = |user, role, hedger| Session::non_expiring(user, role, hedger);
    t.insert(TREASURY, key("treasury", UserRole::Treasury, Some(HEDGER)))
        .unwrap();
    t.insert(OBSERVER, key("observer", UserRole::Observer, Some(HEDGER)))
        .unwrap();
    t.insert(
        OTHER_HEDGER,
        key("other", UserRole::CFO, Some("HEDGE-OTHER")),
    )
    .unwrap();
    t.insert(ALL_HEDGERS, key("ops", UserRole::CFO, None))
        .unwrap();
    t
}

async fn spawn(security: ApiSecurity) -> String {
    let app = create_combined_router_with(
        Arc::new(AppState::new()),
        Arc::new(AnalyticsState::with_sample_data()),
        &security,
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

async fn spawn_authenticated() -> String {
    spawn(ApiSecurity::authenticated(Arc::new(tokens()))).await
}

async fn call(
    base: &str,
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, reqwest::header::HeaderMap, Value) {
    let mut req = reqwest::Client::new().request(method, format!("{base}{path}"));
    if let Some(t) = token {
        req = req.bearer_auth(t);
    }
    if let Some(b) = body {
        req = req.json(&b);
    }
    let r = req.send().await.unwrap();
    let status = r.status();
    let headers = r.headers().clone();
    let text = r.text().await.unwrap();
    (
        status,
        headers,
        serde_json::from_str(&text).unwrap_or(Value::Null),
    )
}

fn order() -> Value {
    json!({
        "surface_id": "CPI-PRINT-Q1",
        "side": "Buy",
        "quantity": 10,
        "order_type": "Market",
        "time_in_force": "GTC",
        "routing": "InternalOnly"
    })
}

fn orders_path(hedger: &str) -> String {
    format!("/api/v1/portfolio/{hedger}/orders")
}

#[tokio::test]
async fn health_stays_open() {
    let base = spawn_authenticated().await;
    let (s, _, body) = call(&base, Method::GET, "/health", None, None).await;
    assert_eq!(s, 200);
    assert_eq!(body["status"], "healthy");
}

#[tokio::test]
async fn requests_without_a_valid_token_get_401() {
    let base = spawn_authenticated().await;
    let paths = [
        "/api/v1/hedgers",
        "/api/v1/surfaces",
        "/api/v1/surfaces/CPI-PRINT-Q1/market",
        "/api/v1/portfolio/HEDGE-PHARMA-001/summary",
        // Unknown hedgers are not revealed as 404 before authentication.
        "/api/v1/portfolio/NO-SUCH-HEDGER",
        "/api/v1/portfolio/HEDGE-PHARMA-001/orders",
        "/api/v1/analytics/stats",
        "/api/v1/analytics/prices/CPI-PRINT-Q1/latest",
    ];
    for path in paths {
        for token in [None, Some("wrong"), Some(&TREASURY[1..])] {
            let (s, headers, body) = call(&base, Method::GET, path, token, None).await;
            assert_eq!(s, 401, "{path} {token:?}");
            assert_eq!(headers["www-authenticate"], "Bearer");
            assert_eq!(body["success"], false);
            assert_eq!(body["code"], "UNAUTHORIZED");
        }
    }

    // A different scheme is not a bearer token.
    let r = reqwest::Client::new()
        .get(format!("{base}/api/v1/hedgers"))
        .basic_auth("user", Some(TREASURY))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401);

    let (s, _, _) = call(
        &base,
        Method::POST,
        &orders_path(HEDGER),
        None,
        Some(order()),
    )
    .await;
    assert_eq!(s, 401);
    let cancel = format!(
        "{}/00000000-0000-4000-8000-000000000000",
        orders_path(HEDGER)
    );
    let (s, _, _) = call(&base, Method::DELETE, &cancel, None, None).await;
    assert_eq!(s, 401);
}

#[tokio::test]
async fn a_role_without_trading_permission_gets_403_on_orders() {
    let base = spawn_authenticated().await;
    let summary = format!("/api/v1/portfolio/{HEDGER}/summary");
    let (s, _, _) = call(&base, Method::GET, &summary, Some(OBSERVER), None).await;
    assert_eq!(s, 200);
    let (s, _, body) = call(
        &base,
        Method::GET,
        &orders_path(HEDGER),
        Some(OBSERVER),
        None,
    )
    .await;
    assert_eq!(s, 200, "{body}");

    let (s, _, body) = call(
        &base,
        Method::POST,
        &orders_path(HEDGER),
        Some(OBSERVER),
        Some(order()),
    )
    .await;
    assert_eq!(s, 403, "{body}");
    assert_eq!(body["code"], "FORBIDDEN");
    assert_eq!(body["success"], false);

    let cancel = format!(
        "{}/00000000-0000-4000-8000-000000000000",
        orders_path(HEDGER)
    );
    let (s, _, _) = call(&base, Method::DELETE, &cancel, Some(OBSERVER), None).await;
    assert_eq!(s, 403);

    // The rejected order was not stored.
    let (_, _, body) = call(
        &base,
        Method::GET,
        &orders_path(HEDGER),
        Some(OBSERVER),
        None,
    )
    .await;
    assert_eq!(body["data"], json!([]));
}

#[tokio::test]
async fn a_token_for_another_hedger_gets_403() {
    let base = spawn_authenticated().await;
    let summary = format!("/api/v1/portfolio/{HEDGER}/summary");
    let (s, _, _) = call(&base, Method::GET, &summary, Some(OTHER_HEDGER), None).await;
    assert_eq!(s, 403);
    let (s, _, _) = call(
        &base,
        Method::POST,
        &orders_path(HEDGER),
        Some(OTHER_HEDGER),
        Some(order()),
    )
    .await;
    assert_eq!(s, 403);
    // Routes that are not about one hedger stay readable.
    let (s, _, _) = call(
        &base,
        Method::GET,
        "/api/v1/surfaces",
        Some(OTHER_HEDGER),
        None,
    )
    .await;
    assert_eq!(s, 200);
}

#[tokio::test]
async fn a_trading_role_can_submit_and_cancel() {
    let base = spawn_authenticated().await;
    for token in [TREASURY, ALL_HEDGERS] {
        let (s, _, body) = call(
            &base,
            Method::POST,
            &orders_path(HEDGER),
            Some(token),
            Some(order()),
        )
        .await;
        assert_eq!(s, 202, "{body}");
        let id = body["data"]["order_id"].as_str().unwrap();

        let cancel = format!("{}/{id}", orders_path(HEDGER));
        let (s, _, body) = call(&base, Method::DELETE, &cancel, Some(token), None).await;
        assert_eq!(s, 200, "{body}");
        assert_eq!(body["data"]["status"], "Cancelled");
    }
    let (s, _, body) = call(
        &base,
        Method::GET,
        "/api/v1/analytics/stats",
        Some(TREASURY),
        None,
    )
    .await;
    assert_eq!(s, 200, "{body}");
}

#[tokio::test]
async fn demo_tokens_work_only_when_turned_on() {
    let summary = format!("/api/v1/portfolio/{HEDGER}/summary");

    let base = spawn_authenticated().await;
    let (s, _, _) = call(&base, Method::GET, &summary, Some("demo-cfo-token"), None).await;
    assert_eq!(s, 401);

    let base = spawn(ApiSecurity::authenticated(Arc::new(SessionStore::new()))).await;
    let (s, _, _) = call(&base, Method::GET, &summary, Some("demo-cfo-token"), None).await;
    assert_eq!(s, 401);

    let demo = SessionStore::with_demo_sessions();
    let base = spawn(ApiSecurity::authenticated(Arc::new(demo))).await;
    let (s, _, _) = call(&base, Method::GET, &summary, Some("demo-cfo-token"), None).await;
    assert_eq!(s, 200);
    let (s, _, _) = call(
        &base,
        Method::POST,
        &orders_path(HEDGER),
        Some("demo-observer-token"),
        Some(order()),
    )
    .await;
    assert_eq!(s, 403);
}

async fn with_origin(base: &str, method: Method, origin: &str) -> reqwest::Response {
    let mut req = reqwest::Client::new()
        .request(method.clone(), format!("{base}/health"))
        .header("Origin", origin);
    if method == Method::OPTIONS {
        req = req
            .header("Access-Control-Request-Method", "GET")
            .header("Access-Control-Request-Headers", "authorization");
    }
    req.send().await.unwrap()
}

#[tokio::test]
async fn cors_allows_no_origin_by_default() {
    let base = spawn(ApiSecurity::default()).await;
    for method in [Method::GET, Method::OPTIONS] {
        let r = with_origin(&base, method, "https://evil.example").await;
        assert!(r.headers().get("access-control-allow-origin").is_none());
    }

    let base = spawn_authenticated().await;
    let r = with_origin(&base, Method::GET, "https://evil.example").await;
    assert!(r.headers().get("access-control-allow-origin").is_none());
}

#[tokio::test]
async fn cors_allows_only_configured_origins() {
    let security = ApiSecurity::authenticated(Arc::new(tokens()))
        .with_cors_origins(["https://terminal.example.com"])
        .unwrap();
    let base = spawn(security).await;

    let r = with_origin(&base, Method::OPTIONS, "https://terminal.example.com").await;
    assert!(r.status().is_success(), "{}", r.status());
    assert_eq!(
        r.headers()["access-control-allow-origin"],
        "https://terminal.example.com"
    );
    let allowed = r.headers()["access-control-allow-headers"]
        .to_str()
        .unwrap()
        .to_ascii_lowercase();
    assert!(allowed.contains("authorization"), "{allowed}");

    let r = with_origin(&base, Method::GET, "https://terminal.example.com").await;
    assert_eq!(
        r.headers()["access-control-allow-origin"],
        "https://terminal.example.com"
    );

    for method in [Method::GET, Method::OPTIONS] {
        let r = with_origin(&base, method, "https://evil.example").await;
        assert!(r.headers().get("access-control-allow-origin").is_none());
    }

    assert!(ApiSecurity::default().with_cors_origins(["*"]).is_err());
}
