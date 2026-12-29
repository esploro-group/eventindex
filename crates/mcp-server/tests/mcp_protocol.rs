//! End-to-end MCP protocol tests: a real rmcp client talks to the server over
//! an in-memory duplex pipe (the same framing as stdio).

use api_gateway::{EventCalendar, PortfolioService};
use compliance_router::{PolicyGraph, PolicyNode, PolicyNodeType, TimeRule, TimeRuleType};
use eventindex_mcp::{policy_with_extra_blocks, EventIndexMcp};
use rmcp::{
    model::{CallToolRequestParams, CallToolResult, ClientConfig},
    service::RunningService,
    ClientHandler, RoleClient, ServiceExt,
};
use serde_json::{json, Value};

#[derive(Debug, Clone, Default)]
struct TestClient;

impl ClientHandler for TestClient {
    fn get_info(&self) -> ClientConfig {
        ClientConfig::default()
    }
}

async fn connect(server: EventIndexMcp) -> RunningService<RoleClient, TestClient> {
    let (server_io, client_io) = tokio::io::duplex(1 << 20);
    tokio::spawn(async move {
        let running = server.serve(server_io).await.expect("server start");
        let _ = running.waiting().await;
    });
    TestClient.serve(client_io).await.expect("client connect")
}

async fn call(
    client: &RunningService<RoleClient, TestClient>,
    name: &'static str,
    args: Value,
) -> CallToolResult {
    let mut params = CallToolRequestParams::new(name);
    if let Value::Object(map) = args {
        params = params.with_arguments(map);
    }
    client.call_tool(params).await.expect("call_tool")
}

fn structured(r: &CallToolResult) -> &Value {
    r.structured_content
        .as_ref()
        .expect("structured content present")
}

#[tokio::test]
async fn advertises_all_tools_as_read_only() {
    let client = connect(EventIndexMcp::default()).await;
    let tools = client.list_all_tools().await.unwrap();
    let mut names: Vec<_> = tools.iter().map(|t| t.name.to_string()).collect();
    names.sort();
    assert_eq!(
        names,
        vec![
            "check_event_window",
            "check_order_compliance",
            "get_compliance_policy",
            "get_market_snapshot",
            "get_portfolio",
            "get_portfolio_summary",
            "get_unhedged_exposures",
            "list_hedgers",
            "list_surfaces",
            "simulate_hedge_scenario",
        ]
    );
    for t in &tools {
        let ann = t.annotations.as_ref().expect("annotations");
        assert_eq!(
            ann.read_only_hint,
            Some(true),
            "{} must be read-only",
            t.name
        );
        assert!(t.description.as_ref().is_some_and(|d| !d.is_empty()));
    }
    let info = client.peer_info().expect("server info");
    assert_eq!(
        info.server_info.as_ref().map(|i| i.name.as_str()),
        Some("eventindex-mcp")
    );
    client.cancel().await.unwrap();
}

#[tokio::test]
async fn surfaces_hedgers_and_portfolio() {
    let client = connect(EventIndexMcp::default()).await;

    let surfaces = call(&client, "list_surfaces", json!({})).await;
    let list = structured(&surfaces)["surfaces"].as_array().unwrap();
    assert_eq!(list.len(), 5);
    assert!(list.iter().any(|s| s["surface_id"] == "FDA-APPROVAL-XYZ"));

    let snap = call(
        &client,
        "get_market_snapshot",
        json!({"surface_id": "FDA-APPROVAL-XYZ"}),
    )
    .await;
    assert_eq!(structured(&snap)["best_bid"], json!(0.62));
    assert_eq!(structured(&snap)["best_ask"], json!(0.65));

    let hedgers = call(&client, "list_hedgers", json!({})).await;
    assert_eq!(structured(&hedgers)["hedgers"], json!(["HEDGE-PHARMA-001"]));

    let summary = call(
        &client,
        "get_portfolio_summary",
        json!({"hedger_id": "HEDGE-PHARMA-001"}),
    )
    .await;
    let s = structured(&summary);
    assert_eq!(s["total_positions"], json!(3));
    assert_eq!(s["unhedged_count"], json!(2));
    // 5,000,000 * 0.4 + 2,500,000 * 0.6
    assert_eq!(s["unhedged_value"].as_f64().unwrap(), 3_500_000.0);
    // Short 5,000 FED-RATE-MAR against EXP-002: -5,000 x 0.6 / 3,500,000 x 100
    let crr = s["crr"].as_f64().unwrap();
    assert!(
        (crr - (-3_000.0 / 3_500_000.0 * 100.0)).abs() < 1e-9,
        "{crr}"
    );

    let exposures = call(
        &client,
        "get_unhedged_exposures",
        json!({"hedger_id": "HEDGE-PHARMA-001"}),
    )
    .await;
    assert_eq!(
        structured(&exposures)["exposures"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    let portfolio = call(
        &client,
        "get_portfolio",
        json!({"hedger_id": "HEDGE-PHARMA-001"}),
    )
    .await;
    let view = structured(&portfolio);
    assert!(view["crr_metrics"].is_object());
    assert_eq!(view["crr_metrics"]["crr_trend"], json!([]));
    for p in view["surfaces"].as_array().unwrap() {
        let linked = p["surface_id"] == "FED-RATE-MAR";
        assert_eq!(p["hedge_ratio"].is_null(), !linked, "{p}");
    }

    client.cancel().await.unwrap();
}

#[tokio::test]
async fn unknown_ids_are_tool_errors_not_protocol_errors() {
    let client = connect(EventIndexMcp::default()).await;
    let r = call(&client, "get_portfolio", json!({"hedger_id": "NOPE"})).await;
    assert_eq!(r.is_error, Some(true));
    let text = r.content[0].as_text().unwrap().text.clone();
    assert!(text.contains("NOPE"));
    client.cancel().await.unwrap();
}

fn order(overrides: Value) -> Value {
    let mut base = json!({
        "hedger_id": "HEDGE-PHARMA-001",
        "jurisdiction": "US",
        "tier": "tier1",
        "surface_id": "FDA-APPROVAL-XYZ",
        "taxonomy": "regulatory",
        "quantity": 1000,
        "notional_usd": 630000.0
    });
    for (k, v) in overrides.as_object().unwrap() {
        base[k] = v.clone();
    }
    base
}

#[tokio::test]
async fn compliance_decisions_follow_the_policy_graph() {
    let client = connect(EventIndexMcp::default()).await;

    let ok = call(&client, "check_order_compliance", order(json!({}))).await;
    let ok = structured(&ok);
    assert_eq!(ok["approved"], json!(true));
    assert_eq!(ok["decision"], json!("Approved"));
    assert_eq!(ok["jurisdiction_rule_found"], json!(true));

    let sports = call(
        &client,
        "check_order_compliance",
        order(json!({"taxonomy": "sports"})),
    )
    .await;
    let sports = structured(&sports);
    assert_eq!(sports["approved"], json!(false));
    assert_eq!(
        sports["violations"][0]["violation_type"],
        json!("TaxonomyBlock")
    );

    let retail = call(
        &client,
        "check_order_compliance",
        order(json!({"jurisdiction": "gb", "is_retail": true})),
    )
    .await;
    assert_eq!(
        structured(&retail)["violations"][0]["violation_type"],
        json!("RetailBlock")
    );

    let limit = call(
        &client,
        "check_order_compliance",
        order(json!({"quantity": 20000})),
    )
    .await;
    assert_eq!(
        structured(&limit)["violations"][0]["violation_type"],
        json!("PositionLimitExceeded")
    );

    let exec = call(
        &client,
        "check_order_compliance",
        order(json!({"roles": ["executive"]})),
    )
    .await;
    assert_eq!(structured(&exec)["decision"], json!("RequiresAttestation"));
    let attested = call(
        &client,
        "check_order_compliance",
        order(json!({"roles": ["executive"], "has_mnpi_attestation": true})),
    )
    .await;
    assert_eq!(structured(&attested)["approved"], json!(true));

    let unknown = call(
        &client,
        "check_order_compliance",
        order(json!({"jurisdiction": "UK"})),
    )
    .await;
    assert_eq!(
        structured(&unknown)["jurisdiction_rule_found"],
        json!(false)
    );
    assert_eq!(structured(&unknown)["approved"], json!(false));
    assert_eq!(
        structured(&unknown)["violations"][0]["violation_type"],
        json!("UnknownJurisdiction")
    );
    assert!(structured(&unknown)["note"]
        .as_str()
        .unwrap()
        .contains("GB"));

    client.cancel().await.unwrap();
}

#[tokio::test]
async fn restricted_parties_are_blocked_via_mcp_even_with_attestation() {
    let mut policy = PolicyGraph::new();
    policy.mnpi_config.restricted_parties.insert(
        "FDA-APPROVAL-XYZ".to_string(),
        vec![compliance_router::RestrictedParty {
            hedger_id: None,
            affiliation: Some("Acme Pharma".to_string()),
            reason: Some("Issuer employee".to_string()),
        }],
    );
    let client = connect(EventIndexMcp::new(policy)).await;

    let blocked = call(
        &client,
        "check_order_compliance",
        order(json!({
            "affiliations": ["acme pharma"],
            "roles": ["executive"],
            "has_mnpi_attestation": true,
        })),
    )
    .await;
    let blocked = structured(&blocked);
    assert_eq!(blocked["approved"], json!(false));
    assert_eq!(
        blocked["violations"][0]["violation_type"],
        json!("MNPIViolation")
    );

    let allowed = call(
        &client,
        "check_order_compliance",
        order(json!({"affiliations": ["Other Corp"]})),
    )
    .await;
    assert_eq!(structured(&allowed)["approved"], json!(true));

    let tools = client.list_all_tools().await.unwrap();
    let check_tool = tools
        .iter()
        .find(|t| t.name == "check_order_compliance")
        .unwrap();
    let desc = check_tool.description.as_deref().unwrap_or("");
    assert!(desc.contains("MNPIViolation"), "description was: {desc}");

    client.cancel().await.unwrap();
}

#[tokio::test]
async fn default_policy_blocks_terrorism_and_war() {
    // Regression for #29: with no config file these were approved.
    let client = connect(EventIndexMcp::default()).await;
    for taxonomy in ["terrorism", "war"] {
        let r = call(
            &client,
            "check_order_compliance",
            order(json!({"taxonomy": taxonomy})),
        )
        .await;
        let r = structured(&r);
        assert_eq!(r["approved"], json!(false), "{taxonomy}");
        assert_eq!(
            r["violations"][0]["violation_type"],
            json!("TaxonomyBlock"),
            "{taxonomy}"
        );
    }
    let policy = call(&client, "get_compliance_policy", json!({})).await;
    let blocked = structured(&policy)["blocked_taxonomies"]
        .as_array()
        .unwrap()
        .clone();
    for t in ["terrorism", "assassination", "war", "gaming", "sports"] {
        assert!(blocked.contains(&json!(t)), "{t}");
    }
    client.cancel().await.unwrap();
}

#[tokio::test]
async fn config_blocked_taxonomies_extend_the_policy() {
    let client = connect(EventIndexMcp::new(policy_with_extra_blocks([
        "crime", "Lottery",
    ])))
    .await;
    let r = call(
        &client,
        "check_order_compliance",
        order(json!({"taxonomy": "lottery"})),
    )
    .await;
    assert_eq!(structured(&r)["approved"], json!(false));
    let policy = call(&client, "get_compliance_policy", json!({})).await;
    let blocked = structured(&policy)["blocked_taxonomies"]
        .as_array()
        .unwrap()
        .clone();
    assert!(blocked.contains(&json!("crime")));
    assert!(blocked.contains(&json!("sports")));
    client.cancel().await.unwrap();
}

#[tokio::test]
async fn compliance_results_include_deterministic_policy_and_event_set_hashes() {
    let c1 = connect(EventIndexMcp::default()).await;
    let c2 = connect(EventIndexMcp::default()).await;

    let pol1_res = call(&c1, "get_compliance_policy", json!({})).await;
    let pol2_res = call(&c2, "get_compliance_policy", json!({})).await;
    let chk1_res = call(&c1, "check_order_compliance", order(json!({}))).await;
    let chk_blocked_res = call(
        &c1,
        "check_order_compliance",
        order(json!({"taxonomy": "sports"})),
    )
    .await;

    let pol1 = structured(&pol1_res);
    let pol2 = structured(&pol2_res);
    let chk1 = structured(&chk1_res);
    let chk_blocked = structured(&chk_blocked_res);

    let p_hash = pol1["policy_hash"].as_str().unwrap();
    let e_hash = pol1["event_set_hash"].as_str().unwrap();
    assert_eq!(p_hash.len(), 64);
    assert_eq!(e_hash.len(), 64);
    assert_eq!(pol2["policy_hash"], json!(p_hash));
    assert_eq!(pol2["event_set_hash"], json!(e_hash));
    assert_eq!(chk1["policy_hash"], json!(p_hash));
    assert_eq!(chk1["event_set_hash"], json!(e_hash));
    assert_eq!(chk_blocked["policy_hash"], json!(p_hash));
    assert_eq!(chk_blocked["event_set_hash"], json!(e_hash));

    // Changing the policy updates only policy_hash.
    let c_pol = connect(EventIndexMcp::new(policy_with_extra_blocks(["crime"]))).await;
    let chk_pol_res = call(&c_pol, "check_order_compliance", order(json!({}))).await;
    let chk_pol = structured(&chk_pol_res);
    assert_ne!(chk_pol["policy_hash"], json!(p_hash));
    assert_eq!(chk_pol["event_set_hash"], json!(e_hash));

    // Changing the event set updates only event_set_hash.
    let c_evt = connect(EventIndexMcp::with_portfolio(
        PolicyGraph::new(),
        PortfolioService::new(),
    ))
    .await;
    let chk_evt_res = call(&c_evt, "check_order_compliance", order(json!({}))).await;
    let chk_evt = structured(&chk_evt_res);
    assert_eq!(chk_evt["policy_hash"], json!(p_hash));
    assert_ne!(chk_evt["event_set_hash"], json!(e_hash));

    c1.cancel().await.unwrap();
    c2.cancel().await.unwrap();
    c_pol.cancel().await.unwrap();
    c_evt.cancel().await.unwrap();
}

#[tokio::test]
async fn invalid_compliance_params_are_rejected() {
    let client = connect(EventIndexMcp::default()).await;
    let mut params = CallToolRequestParams::new("check_order_compliance");
    params = params.with_arguments(
        order(json!({"tier": "platinum"}))
            .as_object()
            .unwrap()
            .clone(),
    );
    assert!(client.call_tool(params).await.is_err());
    client.cancel().await.unwrap();
}

#[tokio::test]
async fn hedge_simulation_is_reproducible_and_reduces_variance() {
    let client = connect(EventIndexMcp::default()).await;
    let args = json!({
        "base_revenue": 120000000.0,
        "base_costs": 95000000.0,
        "risk_events": [{
            "name": "FDA approval slips one quarter",
            "probability": 0.35,
            "impact_min": 2000000.0,
            "impact_mode": 5000000.0,
            "impact_max": 9000000.0,
            "hedge_effectiveness": 0.8,
            "hedge_cost": 400000.0,
            "surface_id": "FDA-APPROVAL-XYZ"
        }],
        "num_simulations": 5000,
        "seed": 7
    });
    let a = call(&client, "simulate_hedge_scenario", args.clone()).await;
    let b = call(&client, "simulate_hedge_scenario", args).await;
    let (a, b) = (structured(&a), structured(&b));
    assert_eq!(
        a["base_case"]["expected_value"],
        b["base_case"]["expected_value"]
    );
    assert!(
        a["hedged_case"]["std_deviation"].as_f64().unwrap()
            < a["base_case"]["std_deviation"].as_f64().unwrap()
    );
    assert!(a["variance_reduction"].as_f64().unwrap() > 0.0);
    assert_eq!(a["monte_carlo_stats"]["num_simulations"], json!(5000));

    // prob_miss_budget is measured against the budget (120M - 95M), the same
    // threshold for both cases, so an effective hedge never raises it (#6).
    let base_miss = a["base_case"]["prob_miss_budget"].as_f64().unwrap();
    let hedged_miss = a["hedged_case"]["prob_miss_budget"].as_f64().unwrap();
    assert!(
        hedged_miss <= base_miss,
        "hedged {hedged_miss} > unhedged {base_miss}"
    );
    // Every path where the event occurs falls below budget; no other path does.
    assert!((base_miss - 0.35).abs() < 0.03, "unhedged {base_miss}");

    // Empty risk list is an invalid-params protocol error.
    let mut p = CallToolRequestParams::new("simulate_hedge_scenario");
    p = p.with_arguments(
        json!({"base_revenue": 1.0, "base_costs": 1.0, "risk_events": []})
            .as_object()
            .unwrap()
            .clone(),
    );
    assert!(client.call_tool(p).await.is_err());
    client.cancel().await.unwrap();
}

#[tokio::test]
async fn hedge_simulation_with_as_of_gives_byte_identical_json_and_tracks_seed() {
    let client = connect(EventIndexMcp::default()).await;
    let as_of = "2026-06-01T12:00:00Z";
    let base_args = json!({
        "name": "Deterministic test",
        "base_revenue": 120000000.0,
        "base_costs": 95000000.0,
        "risk_events": [{
            "name": "Delay",
            "probability": 0.35,
            "impact_min": 2000000.0,
            "impact_mode": 5000000.0,
            "impact_max": 9000000.0,
            "hedge_effectiveness": 0.8,
            "hedge_cost": 400000.0,
            "surface_id": "FDA-APPROVAL-XYZ"
        }],
        "num_simulations": 1000,
        "seed": 7,
        "as_of": as_of
    });

    let a = call(&client, "simulate_hedge_scenario", base_args.clone()).await;
    let b = call(&client, "simulate_hedge_scenario", base_args.clone()).await;
    let (sa, sb) = (structured(&a), structured(&b));
    assert_eq!(
        serde_json::to_string(&sa).unwrap(),
        serde_json::to_string(&sb).unwrap(),
        "identical seed, inputs, and as_of must produce byte-identical JSON"
    );
    assert_eq!(sa["as_of"], json!(as_of));
    assert_eq!(sa["calculated_at"], json!(as_of));

    let mut other_seed_args = base_args;
    other_seed_args["seed"] = json!(8);
    let c = call(&client, "simulate_hedge_scenario", other_seed_args).await;
    let sc = structured(&c);
    assert_ne!(sa["scenario_id"], sc["scenario_id"]);
    assert_ne!(
        sa["base_case"]["expected_value"],
        sc["base_case"]["expected_value"]
    );
    client.cancel().await.unwrap();
}

fn calendar(rows: &[(&str, &str, &str, &[&str])]) -> EventCalendar {
    let rows: Vec<Value> = rows
        .iter()
        .map(|(id, category, scheduled_at, assets)| {
            json!({
                "event_id": id,
                "name": format!("{id} release"),
                "category": category,
                "scheduled_at": scheduled_at,
                "source": "fixture",
                "affected_assets": assets,
            })
        })
        .collect();
    EventCalendar::from_json(&serde_json::to_vec(&rows).unwrap()).unwrap()
}

fn window_calendar() -> EventCalendar {
    calendar(&[
        ("AT-END", "Macro", "2027-01-31T00:00:00Z", &["USD"]),
        ("AFTER", "Macro", "2027-01-31T00:00:01Z", &["USD"]),
        ("BEFORE", "Macro", "2026-12-31T23:59:59Z", &["USD"]),
        ("AT-START", "Macro", "2027-01-01T00:00:00Z", &["USD"]),
        (
            "INSIDE",
            "Regulatory",
            "2027-01-15T13:30:00Z",
            &["ABC", "USD"],
        ),
        ("OTHER", "Corporate", "2027-01-20T21:00:00Z", &["XYZ"]),
    ])
}

fn with_calendar(calendar: EventCalendar) -> EventIndexMcp {
    EventIndexMcp::with_portfolio(PolicyGraph::new(), PortfolioService::with_events(calendar))
}

fn window(overrides: Value) -> Value {
    let mut base = json!({
        "asset": "USD",
        "start": "2027-01-01T00:00:00Z",
        "end": "2027-01-31T00:00:00Z"
    });
    for (k, v) in overrides.as_object().unwrap() {
        base[k] = v.clone();
    }
    base
}

fn event_ids(r: &CallToolResult) -> Vec<&str> {
    structured(r)["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["event_id"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn check_event_window_returns_the_events_inside_the_window() {
    let sha256 = window_calendar().sha256().to_string();
    let client = connect(with_calendar(window_calendar())).await;

    let r = call(&client, "check_event_window", window(json!({}))).await;
    assert_eq!(event_ids(&r), ["AT-START", "INSIDE", "AT-END"]);
    assert_eq!(structured(&r)["event_set_hash"], json!(sha256));
    assert_eq!(structured(&r)["assets_not_in_calendar"], json!([]));
    assert_eq!(
        structured(&r)["events"][1],
        json!({
            "event_id": "INSIDE",
            "name": "INSIDE release",
            "category": "Regulatory",
            "scheduled_at": "2027-01-15T13:30:00Z",
            "source": "fixture",
            "affected_assets": ["ABC", "USD"]
        })
    );

    for (overrides, expected) in [
        (json!({"asset": ["xyz", " ABC "]}), vec!["INSIDE", "OTHER"]),
        (json!({"categories": ["regulatory"]}), vec!["INSIDE"]),
        (json!({"categories": ["Macro"]}), vec!["AT-START", "AT-END"]),
        (
            json!({"categories": []}),
            vec!["AT-START", "INSIDE", "AT-END"],
        ),
        (json!({"asset": "XYZ", "categories": ["Macro"]}), vec![]),
        (json!({"end": "2027-01-01T00:00:00Z"}), vec!["AT-START"]),
    ] {
        let r = call(&client, "check_event_window", window(overrides.clone())).await;
        assert_eq!(event_ids(&r), expected, "{overrides}");
    }

    let r = call(
        &client,
        "check_event_window",
        window(json!({"asset": ["USDD", "XYZ"]})),
    )
    .await;
    assert_eq!(event_ids(&r), ["OTHER"]);
    assert_eq!(structured(&r)["assets_not_in_calendar"], json!(["USDD"]));
    client.cancel().await.unwrap();
}

#[tokio::test]
async fn check_event_window_rejects_a_bad_window() {
    let client = connect(with_calendar(window_calendar())).await;
    for (overrides, expected) in [
        (json!({"end": "2026-12-01T00:00:00Z"}), "before start"),
        (json!({"start": "2027-01-01"}), "start"),
        (json!({"end": "2027-01-31T00:00:00+08:00"}), "UTC"),
        (json!({"asset": []}), "asset"),
        (json!({"asset": ["USD", " "]}), "asset"),
        (json!({"categories": ["Weather"]}), "Weather"),
    ] {
        let mut params = CallToolRequestParams::new("check_event_window");
        if let Value::Object(map) = window(overrides) {
            params = params.with_arguments(map);
        }
        let e = client.call_tool(params).await.unwrap_err().to_string();
        assert!(e.contains(expected), "{expected}: {e}");
    }
    client.cancel().await.unwrap();
}

#[tokio::test]
async fn check_event_window_without_a_calendar_is_an_error_not_an_empty_list() {
    let client = connect(EventIndexMcp::default()).await;
    let r = call(&client, "check_event_window", window(json!({}))).await;
    assert_eq!(r.is_error, Some(true));
    let text = r.content[0].as_text().unwrap().text.clone();
    assert!(text.contains("--events"), "{text}");
    client.cancel().await.unwrap();
}

#[tokio::test]
async fn event_set_hash_is_the_events_files_sha256() {
    let at = |time| calendar(&[("CPI", "Macro", time, &["USD"])]);
    let mut hashes = Vec::new();
    for time in ["2027-01-13T13:30:00Z", "2027-01-13T16:30:00Z"] {
        let sha256 = at(time).sha256().to_string();
        let client = connect(with_calendar(at(time))).await;
        let check = call(&client, "check_order_compliance", order(json!({}))).await;
        let policy = call(&client, "get_compliance_policy", json!({})).await;
        let events = call(&client, "check_event_window", window(json!({}))).await;
        for r in [&check, &policy, &events] {
            assert_eq!(structured(r)["event_set_hash"], json!(sha256));
        }
        hashes.push(sha256);
        client.cancel().await.unwrap();
    }
    assert_ne!(hashes[0], hashes[1]);
}

fn time_rule_policy() -> PolicyGraph {
    let created_at = chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let mut policy = PolicyGraph::new();
    for (id, rule_type) in [
        (
            "cpi-blackout",
            TimeRuleType::BlackoutPeriod {
                start: "2027-01-13T13:00:00Z".parse().unwrap(),
                end: "2027-01-13T14:00:00Z".parse().unwrap(),
                reason: "CPI release".into(),
            },
        ),
        (
            "freeze-24h",
            TimeRuleType::PreEventFreeze { hours_before: 24 },
        ),
        (
            "ny-hours",
            TimeRuleType::TradingHours {
                start_hour: 9,
                end_hour: 17,
                timezone: "America/New_York".into(),
            },
        ),
    ] {
        policy.add_node(PolicyNode {
            id: id.into(),
            name: id.into(),
            description: String::new(),
            node_type: PolicyNodeType::TimeRule(TimeRule { rule_type }),
            enabled: true,
            priority: 10,
            created_at,
        });
    }
    policy
}

#[tokio::test]
async fn check_order_compliance_evaluates_time_rules_at_order_time() {
    let server = EventIndexMcp::with_portfolio(
        time_rule_policy(),
        PortfolioService::with_events(window_calendar()),
    );
    let client = connect(server).await;
    let check = |overrides: Value| {
        let client = &client;
        async move {
            let r = call(
                client,
                "check_order_compliance",
                order(json!({"surface_id": "OTHER", "notional_usd": 1000.0}))
                    .as_object()
                    .unwrap()
                    .iter()
                    .chain(overrides.as_object().unwrap())
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect::<serde_json::Map<_, _>>()
                    .into(),
            )
            .await;
            structured(&r).clone()
        }
    };
    let violation = |v: &Value| {
        (
            v["violations"][0]["violation_type"]
                .as_str()
                .unwrap()
                .to_string(),
            v["violations"][0]["policy_node_id"]
                .as_str()
                .unwrap()
                .to_string(),
        )
    };

    // 15:00Z is 10:00 in New York and clear of every rule.
    let ok = check(json!({"order_time": "2027-01-13T15:00:00Z"})).await;
    assert_eq!(ok["approved"], json!(true), "{ok}");
    assert_eq!(ok["order_time"], json!("2027-01-13T15:00:00Z"));

    let blackout = check(json!({"order_time": "2027-01-13T13:30:00Z"})).await;
    assert_eq!(blackout["approved"], json!(false));
    assert_eq!(
        violation(&blackout),
        ("BlackoutPeriod".into(), "cpi-blackout".into())
    );

    // 03:00Z is 22:00 the day before in New York.
    let closed = check(json!({"order_time": "2027-01-13T03:00:00Z"})).await;
    assert_eq!(
        violation(&closed),
        ("TradingHoursViolation".into(), "ny-hours".into())
    );

    // OTHER is scheduled at 2027-01-20T21:00:00Z: the freeze starts 24h before.
    let frozen = check(json!({"order_time": "2027-01-19T21:00:00Z"})).await;
    assert_eq!(
        violation(&frozen),
        ("BlackoutPeriod".into(), "freeze-24h".into())
    );
    assert_eq!(
        frozen["violations"][0]["details"]["event_time"],
        json!("2027-01-20T21:00:00Z")
    );
    let before_freeze = check(json!({"order_time": "2027-01-19T20:59:59Z"})).await;
    assert_eq!(before_freeze["approved"], json!(true), "{before_freeze}");

    // An event on an asset the order names is also covered: INSIDE affects USD.
    let by_asset = check(json!({
        "order_time": "2027-01-14T15:00:00Z",
        "assets": ["usd"],
    }))
    .await;
    assert_eq!(
        violation(&by_asset),
        ("BlackoutPeriod".into(), "freeze-24h".into())
    );
    assert_eq!(
        by_asset["violations"][0]["details"]["event_time"],
        json!("2027-01-15T13:30:00Z")
    );
    let other_asset = check(json!({
        "order_time": "2027-01-14T15:00:00Z",
        "assets": ["JPY"],
    }))
    .await;
    assert_eq!(other_asset["approved"], json!(true), "{other_asset}");

    let mut params = CallToolRequestParams::new("check_order_compliance");
    params = params.with_arguments(
        order(json!({"order_time": "2027-01-13 15:00"}))
            .as_object()
            .unwrap()
            .clone(),
    );
    assert!(client.call_tool(params).await.is_err());
    client.cancel().await.unwrap();
}
