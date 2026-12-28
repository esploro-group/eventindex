//! Boots the combined router on an ephemeral port and exercises it over real HTTP.

use std::sync::Arc;

use api_gateway::{
    create_combined_router, AnalyticsState, AppState, HedgerProfile, PortfolioService,
};
use compliance_router::PolicyGraph;
use serde_json::{json, Value};

const HEDGER: &str = "HEDGE-PHARMA-001";

async fn spawn() -> String {
    spawn_with(AppState::new()).await
}

async fn spawn_with(state: AppState) -> String {
    let app = create_combined_router(
        Arc::new(state),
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

fn order(surface_id: &str, side: &str, quantity: u64) -> Value {
    json!({
        "surface_id": surface_id,
        "side": side,
        "quantity": quantity,
        "order_type": "Market",
        "time_in_force": "GTC",
        "routing": "InternalOnly"
    })
}

async fn submit(base: &str, hedger_id: &str, body: &Value) -> (u16, Value) {
    let r = reqwest::Client::new()
        .post(format!("{base}/api/v1/portfolio/{hedger_id}/orders"))
        .json(body)
        .send()
        .await
        .unwrap();
    let status = r.status().as_u16();
    (status, r.json().await.unwrap())
}

async fn cancel(base: &str, hedger_id: &str, order_id: &str) -> (u16, Value) {
    let r = reqwest::Client::new()
        .delete(format!(
            "{base}/api/v1/portfolio/{hedger_id}/orders/{order_id}"
        ))
        .send()
        .await
        .unwrap();
    let status = r.status().as_u16();
    (status, r.json().await.unwrap())
}

async fn history(base: &str) -> Vec<Value> {
    let (s, body) = get(base, &format!("/api/v1/portfolio/{HEDGER}/orders")).await;
    assert_eq!(s, 200, "{body}");
    body["data"].as_array().unwrap().clone()
}

#[tokio::test]
async fn order_submission_is_acknowledged() {
    let base = spawn().await;
    // The demo hedger holds 3,000 CPI-PRINT-Q1; 3,100 is within the US limit.
    let (status, body) = submit(&base, HEDGER, &order("CPI-PRINT-Q1", "Buy", 100)).await;
    assert_eq!(status, 202, "{body}");
    assert_eq!(body["data"]["status"], "Accepted");
    let compliance = &body["data"]["compliance"];
    assert_eq!(compliance["approved"], true, "{body}");
    assert_eq!(compliance["decision"], "Approved");
    assert!(compliance["warnings"].is_array());
    assert_eq!(compliance["required_attestations"], json!([]));

    let order_id = body["data"]["order_id"].as_str().unwrap().to_string();
    let rows = history(&base).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["order_id"], order_id.as_str());
    assert_eq!(rows[0]["status"], "Accepted");
}

#[tokio::test]
async fn order_for_unknown_hedger_or_surface_is_404() {
    let base = spawn().await;
    let (s, body) = submit(&base, "NO-SUCH-HEDGER", &order("CPI-PRINT-Q1", "Buy", 1)).await;
    assert_eq!(s, 404, "{body}");
    assert_eq!(body["success"], false);
    assert_eq!(body["error"], "Portfolio not found");

    let (s, body) = submit(&base, HEDGER, &order("NO-SUCH-SURFACE", "Buy", 1)).await;
    assert_eq!(s, 404, "{body}");
    assert_eq!(body["error"], "Surface not found");

    // A listed surface without a market snapshot is still tradable.
    let (s, body) = submit(&base, HEDGER, &order("EPA-CARBON-RULE", "Buy", 1)).await;
    assert_eq!(s, 202, "{body}");
}

#[tokio::test]
async fn order_above_position_limit_is_rejected_and_not_stored() {
    let base = spawn().await;
    // The demo hedger already holds 10,000 FDA-APPROVAL-XYZ, the US limit.
    let (s, body) = submit(&base, HEDGER, &order("FDA-APPROVAL-XYZ", "Buy", 100)).await;
    assert_eq!(s, 422, "{body}");
    assert_eq!(body["success"], false);
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("Position limit exceeded"),
        "{body}"
    );
    assert_eq!(body["compliance"]["approved"], false);
    assert_eq!(
        body["compliance"]["violations"][0]["violation_type"],
        "PositionLimitExceeded"
    );
    assert!(history(&base).await.is_empty());

    // Reducing the same position clears.
    let (s, body) = submit(&base, HEDGER, &order("FDA-APPROVAL-XYZ", "Sell", 100)).await;
    assert_eq!(s, 202, "{body}");
}

#[tokio::test]
async fn order_on_blocked_taxonomy_is_rejected() {
    let mut policy = PolicyGraph::new();
    policy.blocked_taxonomies.insert("macro".to_string());
    let base = spawn_with(AppState::with_policy(
        PortfolioService::with_sample_data(),
        policy,
    ))
    .await;
    let (s, body) = submit(&base, HEDGER, &order("CPI-PRINT-Q1", "Buy", 1)).await;
    assert_eq!(s, 422, "{body}");
    assert_eq!(
        body["compliance"]["violations"][0]["violation_type"],
        "TaxonomyBlock"
    );
    assert!(history(&base).await.is_empty());

    // A regulatory surface is unaffected.
    let (s, body) = submit(&base, HEDGER, &order("EPA-CARBON-RULE", "Buy", 1)).await;
    assert_eq!(s, 202, "{body}");
}

#[tokio::test]
async fn order_is_checked_against_the_hedger_profile() {
    let portfolio = PortfolioService::with_sample_data();
    assert!(portfolio.set_hedger_profile(
        HEDGER,
        HedgerProfile {
            jurisdiction: "GB".to_string(),
            is_retail: true,
            ..HedgerProfile::default()
        },
    ));
    let base = spawn_with(AppState::with_portfolio(portfolio)).await;
    let (s, body) = submit(&base, HEDGER, &order("CPI-PRINT-Q1", "Buy", 1)).await;
    assert_eq!(s, 422, "{body}");
    assert_eq!(
        body["compliance"]["violations"][0]["violation_type"],
        "RetailBlock"
    );
}

#[tokio::test]
async fn order_needing_mnpi_attestation_is_rejected() {
    let portfolio = PortfolioService::with_sample_data();
    portfolio.set_hedger_profile(
        HEDGER,
        HedgerProfile {
            roles: vec!["executive".to_string()],
            ..HedgerProfile::default()
        },
    );
    let base = spawn_with(AppState::with_portfolio(portfolio)).await;
    let (s, body) = submit(&base, HEDGER, &order("CPI-PRINT-Q1", "Buy", 1)).await;
    assert_eq!(s, 422, "{body}");
    assert_eq!(body["compliance"]["decision"], "RequiresAttestation");
    assert_eq!(
        body["compliance"]["required_attestations"][0]["attestation_type"],
        "MNPI_ATTESTATION"
    );
    assert!(body["error"].as_str().unwrap().contains("MNPI_ATTESTATION"));
}

#[tokio::test]
async fn cancel_only_finds_submitted_orders() {
    let base = spawn().await;
    let (s, body) = cancel(&base, HEDGER, "00000000-0000-4000-8000-000000000000").await;
    assert_eq!(s, 404, "{body}");
    assert_eq!(body["error"], "Order not found");

    let (s, body) = submit(&base, HEDGER, &order("CPI-PRINT-Q1", "Buy", 10)).await;
    assert_eq!(s, 202, "{body}");
    let order_id = body["data"]["order_id"].as_str().unwrap().to_string();

    // Another hedger's id does not reach it.
    let (s, _) = cancel(&base, "NO-SUCH-HEDGER", &order_id).await;
    assert_eq!(s, 404);

    let (s, body) = cancel(&base, HEDGER, &order_id).await;
    assert_eq!(s, 200, "{body}");
    assert_eq!(body["data"]["status"], "Cancelled");
    assert!(body["data"].get("compliance").is_none());
    assert_eq!(history(&base).await[0]["status"], "Cancelled");

    let (s, body) = cancel(&base, HEDGER, &order_id).await;
    assert_eq!(s, 200, "{body}");
    assert_eq!(body["data"]["status"], "Cancelled");
}

#[tokio::test]
async fn order_history_for_unknown_hedger_is_404() {
    let base = spawn().await;
    let (s, _) = get(&base, "/api/v1/portfolio/NO-SUCH-HEDGER/orders").await;
    assert_eq!(s, 404);
}
