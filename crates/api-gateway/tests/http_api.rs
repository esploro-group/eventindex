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

    // Uptime counts whole seconds since the state was created (#5).
    let first = health["uptime_seconds"].as_u64().unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    let (_, health) = get(&base, "/health").await;
    let second = health["uptime_seconds"].as_u64().unwrap();
    assert!(second >= first.max(1), "{first} -> {second}");

    let (s, hedgers) = get(&base, "/api/v1/hedgers").await;
    assert_eq!(s, 200);
    assert_eq!(hedgers["data"][0], "HEDGE-PHARMA-001");

    let (s, summary) = get(&base, "/api/v1/portfolio/HEDGE-PHARMA-001/summary").await;
    assert_eq!(s, 200);
    assert_eq!(summary["success"], true);
    assert_eq!(summary["data"]["total_positions"], 3);
    // Only FED-RATE-MAR (short 5,000) is linked to an exposure:
    // -5,000 x 0.6 / 3,500,000 x 100 (#31).
    let crr = summary["data"]["crr"].as_f64().unwrap();
    assert!(
        (crr - (-3_000.0 / 3_500_000.0 * 100.0)).abs() < 1e-9,
        "{crr}"
    );

    let (s, dash) = get(&base, "/api/v1/portfolio/HEDGE-PHARMA-001/crr").await;
    assert_eq!(s, 200);
    let dash = &dash["data"];
    assert_eq!(dash["hedged_vs_unhedged"]["unhedged_exposure"], 3_500_000.0);
    assert_eq!(dash["hedged_vs_unhedged"]["hedged_exposure"], 3_503_000.0);
    assert_eq!(dash["hedged_vs_unhedged"]["reduction_amount"], -3_000.0);
    assert_eq!(dash["crr_trend"], serde_json::json!([]));
    for m in dash["surface_performance"].as_array().unwrap() {
        assert!(m["win_rate"].is_null());
        assert!(m["avg_hold_time_hours"].is_null());
    }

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
            "surface_id": "FDA-APPROVAL-XYZ",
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
