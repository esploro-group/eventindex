//! `--events`: loading a calendar of scheduled events from a JSON or CSV file.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use api_gateway::{create_combined_router, AnalyticsState, AppState};
use api_gateway::{EventCalendar, PortfolioService, SurfaceCategory};
use serde_json::{json, Value};

fn example(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name)
}

fn row() -> Value {
    json!({
        "event_id": "CPI",
        "name": "CPI print",
        "category": "Macro",
        "scheduled_at": "2027-01-13T13:30:00Z",
        "source": "BLS",
        "affected_assets": ["USD"]
    })
}

fn with(key: &str, value: Value) -> Value {
    let mut r = row();
    r[key] = value;
    r
}

fn json_error(rows: Value) -> String {
    EventCalendar::from_json(rows.to_string().as_bytes())
        .unwrap_err()
        .to_string()
}

#[test]
fn the_json_and_csv_examples_hold_the_same_events() {
    let from_json = EventCalendar::load(&example("events.json")).unwrap();
    let from_csv = EventCalendar::load(&example("events.csv")).unwrap();
    assert_eq!(from_json.events(), from_csv.events());
    assert_eq!(from_json.events().len(), 3);

    let cpi = &from_json.events()[0];
    assert_eq!(cpi.event_id, "US-CPI-DEC-2026");
    assert_eq!(cpi.name, "US CPI, December 2026");
    assert_eq!(cpi.category, SurfaceCategory::Macro);
    assert_eq!(cpi.scheduled_at.to_rfc3339(), "2027-01-13T13:30:00+00:00");
    assert_eq!(cpi.affected_assets, ["USD", "UST-10Y"]);
    assert!(cpi.source.contains("BLS"));
}

#[test]
fn the_sha256_is_that_of_the_file_bytes() {
    let calendar = EventCalendar::from_json(b"[]").unwrap();
    assert_eq!(
        calendar.sha256(),
        "4f53cda18c2baa0c0354bb5f9a3ecbe5ed12ab4d8e11ba873c2f11161202b945"
    );
    assert_ne!(
        EventCalendar::from_json(b"[] ").unwrap().sha256(),
        calendar.sha256()
    );
}

#[test]
fn a_bad_row_is_named_in_the_error() {
    let e = json_error(json!([row(), row()]));
    assert!(
        e.contains("row 2") && e.contains("duplicate") && e.contains("CPI"),
        "{e}"
    );

    let e = json_error(json!([with("category", json!("Weather"))]));
    assert!(e.contains("row 1") && e.contains("Weather"), "{e}");
    assert!(e.contains("Regulatory") && e.contains("Technology"), "{e}");

    for time in ["2027-01-13", "2027-01-13T13:30:00", "soon"] {
        let e = json_error(json!([with("scheduled_at", json!(time))]));
        assert!(e.contains("row 1") && e.contains(time), "{e}");
    }
    let e = json_error(json!([with(
        "scheduled_at",
        json!("2027-01-13T08:30:00-05:00")
    )]));
    assert!(e.contains("UTC"), "{e}");

    for key in ["event_id", "name", "source"] {
        let e = json_error(json!([with(key, json!("  "))]));
        assert!(e.contains("row 1") && e.contains(key), "{e}");
    }
    let mut missing = row();
    missing.as_object_mut().unwrap().remove("source");
    let e = json_error(json!([row(), missing]));
    assert!(e.contains("row 2") && e.contains("source"), "{e}");
}

#[test]
fn a_value_of_the_wrong_type_names_its_field() {
    for (key, value) in [
        ("affected_assets", json!("USD")),
        ("affected_assets", json!(["USD", 7])),
        ("scheduled_at", json!(1_799_000_000)),
        ("name", Value::Null),
    ] {
        let e = json_error(json!([row(), with(key, value)]));
        assert!(e.contains("row 2") && e.contains(key), "{e}");
    }
    let e = json_error(json!([7]));
    assert!(e.contains("row 1"), "{e}");
}

#[test]
fn csv_errors_name_the_row_too() {
    let header = "event_id,name,category,scheduled_at,source,affected_assets\n";
    let good = "A,a,Macro,2027-01-13T13:30:00Z,BLS,USD; UST-10Y;\n";
    let calendar = EventCalendar::from_csv(format!("{header}{good}").as_bytes()).unwrap();
    assert_eq!(calendar.events()[0].affected_assets, ["USD", "UST-10Y"]);

    for (bad, expected) in [
        ("B,b,Macro,tomorrow,BLS,\n", "tomorrow"),
        ("B,b,Macro,2027-01-13T13:30:00Z\n", "source"),
        ("B,b,Macro,2027-01-13T13:30:00Z,BLS\n", "affected_assets"),
        ("B,b, c,Macro,2027-01-13T13:30:00Z,BLS,\n", "quotes"),
        ("A,b,Macro,2027-01-13T13:30:00Z,BLS,\n", "duplicate"),
    ] {
        let e = EventCalendar::from_csv(format!("{header}{good}{bad}").as_bytes())
            .unwrap_err()
            .to_string();
        assert!(e.contains("row 2") && e.contains(expected), "{e}");
    }
    let e = EventCalendar::from_csv(b"event_id,name\nA,a\n")
        .unwrap_err()
        .to_string();
    assert!(e.contains("category"), "{e}");
}

#[test]
fn load_errors_name_the_file() {
    let e = EventCalendar::load(Path::new("no-such-events.json")).unwrap_err();
    assert!(e.to_string().contains("no-such-events.json"), "{e}");
    let e = EventCalendar::load(&example("README.md")).unwrap_err();
    assert!(
        e.to_string().contains(".json") && e.to_string().contains(".csv"),
        "{e}"
    );
}

#[test]
fn listed_events_replace_the_demo_surfaces_and_the_demo_portfolio_is_unchanged() {
    let demo = PortfolioService::with_sample_data();
    let service =
        PortfolioService::with_events(EventCalendar::load(&example("events.json")).unwrap());

    let ids: Vec<_> = service
        .list_surfaces()
        .into_iter()
        .map(|s| s.surface_id)
        .collect();
    assert_eq!(ids, ["US-CPI-DEC-2026", "FOMC-JAN-2027", "PDUFA-DRUG-ABC"]);
    assert_eq!(service.event_calendar().unwrap().events().len(), 3);
    assert!(demo.event_calendar().is_none());

    let categories = |s: &PortfolioService| {
        let mut v: Vec<_> = s
            .get_portfolio_view("HEDGE-PHARMA-001")
            .unwrap()
            .surfaces
            .into_iter()
            .map(|p| (p.surface_id, p.surface_name, p.category.as_str()))
            .collect();
        v.sort();
        v
    };
    assert_eq!(categories(&service), categories(&demo));
}

#[test]
fn an_empty_calendar_lists_nothing() {
    let service = PortfolioService::with_events(EventCalendar::from_json(b"[]").unwrap());
    assert!(service.list_surfaces().is_empty());
}

#[tokio::test]
async fn the_api_lists_the_events_with_their_dates() {
    let mut runs = Vec::new();
    for _ in 0..2 {
        let calendar = EventCalendar::load(&example("events.csv")).unwrap();
        let app = create_combined_router(
            Arc::new(AppState::with_portfolio(PortfolioService::with_events(
                calendar,
            ))),
            Arc::new(AnalyticsState::with_sample_data()),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let body: Value = reqwest::get(format!("http://{addr}/api/v1/surfaces"))
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        runs.push(body["data"].clone());
    }
    assert_eq!(runs[0], runs[1]);
    assert_eq!(runs[0].as_array().unwrap().len(), 3);
    assert_eq!(runs[0][1]["surface_id"], "FOMC-JAN-2027");
    assert_eq!(runs[0][1]["expected_resolution"], "2027-01-27T19:00:00Z");
}

#[test]
fn an_invalid_file_stops_eventindex_api() {
    let out = Command::new(env!("CARGO_BIN_EXE_eventindex-api"))
        .args(["--port", "0", "--events"])
        .arg(example("README.md"))
        .output()
        .unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("README.md"), "{stderr}");
}
