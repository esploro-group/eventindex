//! `eventindex-mcp --self-check`: the library checks and the binary's exit code.

use std::process::Command;

use compliance_router::PolicyGraph;
use eventindex_mcp::EventIndexMcp;

#[tokio::test]
async fn all_checks_pass_with_the_default_policy() {
    let checks = EventIndexMcp::default().self_check().await;
    let names: Vec<_> = checks.iter().map(|c| c.name).collect();
    assert_eq!(names, ["tool catalogue", "list_hedgers", "compliance"]);
    assert!(checks.iter().all(|c| c.ok), "{checks:?}");
    let n = EventIndexMcp::default().list_tool_definitions().len();
    assert_eq!(checks[0].detail, format!("{n} of {n} tools, all read-only"));
}

#[tokio::test]
async fn the_compliance_check_fails_when_sports_is_not_blocked() {
    let mut policy = PolicyGraph::new();
    policy.blocked_taxonomies.remove("sports");
    let checks = EventIndexMcp::new(policy).self_check().await;
    let failed: Vec<_> = checks.iter().filter(|c| !c.ok).map(|c| c.name).collect();
    assert_eq!(failed, ["compliance"]);
    assert!(checks[2].to_string().starts_with("FAIL compliance: "));
}

#[test]
fn the_binary_prints_one_line_per_check_and_exits_zero() {
    let out = Command::new(env!("CARGO_BIN_EXE_eventindex-mcp"))
        .arg("--self-check")
        .env_remove("EVENTINDEX_CONFIG")
        .output()
        .expect("run eventindex-mcp");
    assert!(out.status.success(), "{out:?}");
    let stdout = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<_> = stdout.lines().collect();
    assert_eq!(lines.len(), 3, "{stdout}");
    assert!(lines.iter().all(|l| l.starts_with("ok ")), "{stdout}");
}
