//! Boots the combined router on an ephemeral port and exercises it over real HTTP.

use std::sync::Arc;

use api_gateway::{create_combined_router, AnalyticsState, AppState};
use serde_json::Value;

async fn spawn() -> String {
    let app = create_combined_router(
        Arc::new(AppState::new()),
        Arc::new(AnalyticsState::with_sample_data()),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

async fn get(base: &str, path: &str) -> (u16, Value) {
    let r = reqwest::get(format!("{base}{path}")).await.unwrap();
    let status = r.status().as_u16();
    (status, r.json().await.unwrap())
}

#[tokio::test]
async fn health_and_portfolio_endpoints() {
    let base = spawn().await;

    let (s, health) = get(&base, "/health").await;
    assert_eq!(s, 200);
    assert_eq!(health["status"], "healthy");

    let (s, hedgers) = get(&base, "/api/v1/hedgers").await;
    assert_eq!(s, 200);
    assert_eq!(hedgers["data"][0], "HEDGE-PHARMA-001");

    let (s, summary) = get(&base, "/api/v1/portfolio/HEDGE-PHARMA-001/summary").await;
    assert_eq!(s, 200);
    assert_eq!(summary["success"], true);
    assert_eq!(summary["data"]["total_positions"], 3);

    let (s, surfaces) = get(&base, "/api/v1/surfaces").await;
    assert_eq!(s, 200);
    assert_eq!(surfaces["data"].as_array().unwrap().len(), 5);

    let (s, missing) = get(&base, "/api/v1/portfolio/UNKNOWN").await;
    assert_eq!(s, 404);
    assert_eq!(missing["success"], false);
}

#[tokio::test]
async fn order_submission_is_acknowledged() {
    let base = spawn().await;
    let r = reqwest::Client::new()
        .post(format!("{base}/api/v1/portfolio/HEDGE-PHARMA-001/orders"))
        .json(&serde_json::json!({
            "surface_id": "FDA-APPROVAL-XYZ-2025",
            "side": "Buy",
            "quantity": 100,
            "order_type": "Market",
            "time_in_force": "GTC",
            "routing": "InternalOnly"
        }))
        .send()
        .await
        .unwrap();
    let status = r.status().as_u16();
    let body: Value = r.json().await.unwrap();
    assert_eq!(status, 202, "{body}");
    assert_eq!(body["data"]["status"], "Accepted");
}
