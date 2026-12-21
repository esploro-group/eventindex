//! EventIndex MCP server.
//!
//! Exposes EventIndex's treasury/CRO capabilities to Model Context Protocol
//! clients (Claude Code, Claude Desktop, Cursor, VS Code, agent frameworks):
//!
//! - event-risk surfaces and their market snapshots,
//! - hedger portfolios, CRR (calendar-risk reduction) metrics and unhedged exposures,
//! - the compliance router's pre-trade checks (taxonomy, jurisdiction, retail,
//!   tier, EQC approval, position limits, MNPI attestation),
//! - the FP&A Monte Carlo engine for hedged vs unhedged budget scenarios.
//!
//! Every tool is read-only or a pure computation. Nothing here routes an
//! order to a venue. Portfolio and market data come from the in-process
//! demo dataset that also backs the REST API (`eventindex-api`).

use std::collections::HashMap;
use std::sync::Arc;

use api_gateway::{
    handlers::{PortfolioSummary, SurfaceListItem},
    PortfolioService,
};
use chrono::{DateTime, Utc};
use compliance_router::{
    Attestation, ComplianceChecker, ComplianceContext, HedgerInfo, OrderInfo, PolicyGraph,
    SurfaceInfo,
};
use eventindex_shared::{ComplianceStatus, HedgerTier, OrderSide};
use fpa::{
    BudgetAssumptions, Distribution, ForecastingScenario, HedgePosition, HedgingStrategy,
    MonteCarloEngine, RebalanceFrequency, RiskCategory, RiskFactor, TimelineExpectations,
};
use rmcp::{
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig},
    schemars, tool, tool_handler, tool_router, ErrorData, ServerHandler,
};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

/// Upper bound on Monte Carlo paths per call, to keep tool latency bounded.
pub const MAX_SIMULATIONS: u32 = 50_000;

/// The EventIndex MCP server.
#[derive(Clone)]
pub struct EventIndexMcp {
    portfolio: Arc<PortfolioService>,
    policy: Arc<PolicyGraph>,
    checker: Arc<ComplianceChecker>,
    tool_router: ToolRouter<Self>,
}

impl Default for EventIndexMcp {
    fn default() -> Self {
        Self::new(PolicyGraph::new())
    }
}

// ---------------------------------------------------------------------------
// Tool parameter types
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SurfaceIdParams {
    /// Surface identifier, e.g. "FDA-APPROVAL-XYZ-2025". Use `list_surfaces` to discover ids.
    pub surface_id: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct HedgerIdParams {
    /// Hedger identifier, e.g. "HEDGE-PHARMA-001". Use `list_hedgers` to discover ids.
    pub hedger_id: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ComplianceCheckParams {
    /// Hedger identifier (used for attestation matching and audit context).
    pub hedger_id: String,
    /// ISO 3166-1 alpha-2 jurisdiction of the hedger, e.g. "US", "GB", "DE", "SG".
    pub jurisdiction: String,
    /// Hedger tier: "tier1" (bona fide hedger), "tier2" (liquidity provider) or "tier3" (read-only).
    #[serde(default = "default_tier")]
    pub tier: String,
    /// True if the account is a retail (non-institutional) account.
    #[serde(default)]
    pub is_retail: bool,
    /// Roles held by the requesting user, e.g. ["treasury"] or ["executive"]. Covered roles trigger MNPI attestation.
    #[serde(default)]
    pub roles: Vec<String>,
    /// Surface identifier the order targets.
    pub surface_id: String,
    /// Surface taxonomy, e.g. "regulatory", "macro", "infrastructure", "weather". Blocked taxonomies are rejected.
    pub taxonomy: String,
    /// Whether the Event Qualification Committee has approved the surface.
    #[serde(default = "default_true")]
    pub eqc_approved: bool,
    /// "buy" or "sell".
    #[serde(default = "default_side")]
    pub side: String,
    /// Order quantity in contracts.
    pub quantity: u64,
    /// Order notional in USD.
    pub notional_usd: f64,
    /// Existing absolute position on this surface, in contracts.
    #[serde(default)]
    pub existing_position: i64,
    /// Set true if the hedger holds a current (unexpired) MNPI attestation.
    #[serde(default)]
    pub has_mnpi_attestation: bool,
}

fn default_tier() -> String {
    "tier1".into()
}
fn default_true() -> bool {
    true
}
fn default_side() -> String {
    "buy".into()
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RiskEventInput {
    /// Short name of the risk, e.g. "FDA approval slips one quarter".
    pub name: String,
    /// Probability the risk occurs within the planning horizon (0..1).
    pub probability: f64,
    /// Minimum budget impact in currency units if the risk occurs.
    pub impact_min: f64,
    /// Most likely budget impact if the risk occurs.
    pub impact_mode: f64,
    /// Maximum budget impact if the risk occurs.
    pub impact_max: f64,
    /// Fraction of the impact offset by the hedge (0..1). Omit or null if the risk is not hedged.
    #[serde(default)]
    pub hedge_effectiveness: Option<f64>,
    /// Up-front cost of the hedge for this risk, in currency units.
    #[serde(default)]
    pub hedge_cost: f64,
    /// Optional EventIndex surface that would carry the hedge.
    #[serde(default)]
    pub surface_id: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct HedgeScenarioParams {
    /// Scenario name.
    #[serde(default = "default_scenario_name")]
    pub name: String,
    /// Budgeted revenue for the period.
    pub base_revenue: f64,
    /// Budgeted costs for the period.
    pub base_costs: f64,
    /// ISO 4217 currency code for all amounts.
    #[serde(default = "default_currency")]
    pub currency: String,
    /// Event risks to model. Each is drawn as Bernoulli(probability) x Triangular(min, mode, max).
    pub risk_events: Vec<RiskEventInput>,
    /// Number of Monte Carlo paths (default 10000, max 50000).
    #[serde(default)]
    pub num_simulations: Option<u32>,
    /// RNG seed for reproducible results (default 42).
    #[serde(default)]
    pub seed: Option<u64>,
    /// Optional UTC timestamp (RFC 3339) used for scenario timestamps; defaults to now when absent.
    #[serde(default)]
    pub as_of: Option<DateTime<Utc>>,
}

fn default_scenario_name() -> String {
    "Ad-hoc hedge scenario".into()
}
fn default_currency() -> String {
    "USD".into()
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn to_value<T: serde::Serialize>(v: &T) -> Result<Value, ErrorData> {
    serde_json::to_value(v).map_err(|e| ErrorData::internal_error(e.to_string(), None))
}

fn not_found(kind: &str, id: &str, hint: &str) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(format!(
        "{kind} '{id}' not found. {hint}"
    ))])
}

fn parse_tier(s: &str) -> Option<HedgerTier> {
    match s
        .trim()
        .to_ascii_lowercase()
        .replace([' ', '_', '-'], "")
        .as_str()
    {
        "tier1" | "1" => Some(HedgerTier::Tier1),
        "tier2" | "2" => Some(HedgerTier::Tier2),
        "tier3" | "3" => Some(HedgerTier::Tier3),
        _ => None,
    }
}

fn parse_side(s: &str) -> Option<OrderSide> {
    match s.trim().to_ascii_lowercase().as_str() {
        "buy" | "b" => Some(OrderSide::Buy),
        "sell" | "s" => Some(OrderSide::Sell),
        _ => None,
    }
}

/// Build a policy graph from the defaults plus any extra blocked taxonomies
/// (e.g. from `[modules.compliance_router].blocked_taxonomies` in eventindex.toml).
pub fn policy_with_extra_blocks<I, S>(extra_blocked: I) -> PolicyGraph
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut policy = PolicyGraph::new();
    policy.block_taxonomies(extra_blocked);
    policy
}

/// Read `[modules.compliance_router].blocked_taxonomies` from an eventindex.toml file.
pub fn blocked_taxonomies_from_config(path: &std::path::Path) -> anyhow::Result<Vec<String>> {
    let raw = std::fs::read_to_string(path)?;
    let doc: toml::Value = toml::from_str(&raw)?;
    let list = doc
        .get("modules")
        .and_then(|m| m.get("compliance_router"))
        .and_then(|c| c.get("blocked_taxonomies"))
        .and_then(|b| b.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    Ok(list)
}

// ---------------------------------------------------------------------------
// Tools
// ---------------------------------------------------------------------------

#[tool_router]
impl EventIndexMcp {
    /// Create a server backed by the demo portfolio dataset and the given compliance policy.
    pub fn new(policy: PolicyGraph) -> Self {
        let checker = ComplianceChecker::new(policy.clone());
        Self {
            portfolio: Arc::new(PortfolioService::with_sample_data()),
            policy: Arc::new(policy),
            checker: Arc::new(checker),
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        description = "List event-risk surfaces (regulatory, macro, infrastructure timing events) with category, status and expected resolution date.",
        annotations(
            title = "List surfaces",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_surfaces(&self) -> Result<CallToolResult, ErrorData> {
        let mut items: Vec<SurfaceListItem> = self
            .portfolio
            .list_surfaces()
            .into_iter()
            .map(|s| SurfaceListItem {
                surface_id: s.surface_id,
                name: s.name,
                category: s.category,
                status: s.status,
                expected_resolution: s.expected_resolution,
            })
            .collect();
        items.sort_by_key(|a| a.expected_resolution);
        Ok(CallToolResult::structured(
            json!({ "surfaces": to_value(&items)? }),
        ))
    }

    #[tool(
        description = "Get the current market snapshot for a surface: best bid/ask, last price, 24h volume and implied probability of the event.",
        annotations(
            title = "Surface market snapshot",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_market_snapshot(
        &self,
        Parameters(p): Parameters<SurfaceIdParams>,
    ) -> Result<CallToolResult, ErrorData> {
        match self.portfolio.get_market_data(&p.surface_id) {
            Some(snap) => Ok(CallToolResult::structured(to_value(&snap)?)),
            None => Ok(not_found(
                "Market data for surface",
                &p.surface_id,
                "Call list_surfaces; not every surface has a live quote.",
            )),
        }
    }

    #[tool(
        description = "List hedger (enterprise treasury/risk) portfolio identifiers.",
        annotations(title = "List hedgers", read_only_hint = true, open_world_hint = false)
    )]
    async fn list_hedgers(&self) -> Result<CallToolResult, ErrorData> {
        let mut hedgers = self.portfolio.list_hedgers();
        hedgers.sort();
        Ok(CallToolResult::structured(json!({ "hedgers": hedgers })))
    }

    #[tool(
        description = "Get a hedger's full portfolio view: surface positions with P&L and hedge effectiveness, CRR (calendar-risk reduction) dashboard, unhedged exposures and routing controls.",
        annotations(
            title = "Portfolio view",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_portfolio(
        &self,
        Parameters(p): Parameters<HedgerIdParams>,
    ) -> Result<CallToolResult, ErrorData> {
        match self.portfolio.get_portfolio_view(&p.hedger_id) {
            Some(view) => Ok(CallToolResult::structured(to_value(&view)?)),
            None => Ok(not_found("Hedger", &p.hedger_id, "Call list_hedgers.")),
        }
    }

    #[tool(
        description = "Get a compact portfolio summary for a hedger: position count, total notional, total P&L, CRR and probability-weighted unhedged exposure.",
        annotations(
            title = "Portfolio summary",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_portfolio_summary(
        &self,
        Parameters(p): Parameters<HedgerIdParams>,
    ) -> Result<CallToolResult, ErrorData> {
        let Some(view) = self.portfolio.get_portfolio_view(&p.hedger_id) else {
            return Ok(not_found("Hedger", &p.hedger_id, "Call list_hedgers."));
        };
        let summary = PortfolioSummary {
            hedger_id: view.hedger_id.clone(),
            total_positions: view.surfaces.len(),
            total_notional: view.surfaces.iter().map(|s| s.notional_value).sum(),
            total_pnl: view
                .surfaces
                .iter()
                .map(|s| s.unrealized_pnl + s.realized_pnl)
                .sum(),
            crr: view.crr_metrics.calendar_risk_reduction,
            unhedged_count: view.unhedged_exposures.len(),
            unhedged_value: view
                .unhedged_exposures
                .iter()
                .map(|e| e.estimated_impact * e.probability)
                .sum(),
        };
        Ok(CallToolResult::structured(to_value(&summary)?))
    }

    #[tool(
        description = "List a hedger's unhedged event exposures with estimated impact, probability, risk date, priority and any recommended surface to hedge with.",
        annotations(
            title = "Unhedged exposures",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_unhedged_exposures(
        &self,
        Parameters(p): Parameters<HedgerIdParams>,
    ) -> Result<CallToolResult, ErrorData> {
        match self.portfolio.get_portfolio_view(&p.hedger_id) {
            Some(view) => Ok(CallToolResult::structured(json!({
                "hedger_id": view.hedger_id,
                "exposures": to_value(&view.unhedged_exposures)?,
            }))),
            None => Ok(not_found("Hedger", &p.hedger_id, "Call list_hedgers.")),
        }
    }

    #[tool(
        description = "Describe the active compliance policy: blocked surface taxonomies, per-jurisdiction retail/institutional rules and required disclosures, position limits and MNPI attestation settings.",
        annotations(
            title = "Compliance policy",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_compliance_policy(&self) -> Result<CallToolResult, ErrorData> {
        let mut blocked: Vec<&String> = self.policy.blocked_taxonomies.iter().collect();
        blocked.sort();
        let mut jurisdictions: Vec<Value> = self
            .policy
            .jurisdiction_rules
            .values()
            .map(|j| {
                json!({
                    "code": j.code,
                    "name": j.name,
                    "retail_allowed": j.retail_allowed,
                    "institutional_allowed": j.institutional_allowed,
                    "required_disclosures": j.required_disclosures,
                    "max_position_multiplier": j.max_position_multiplier,
                })
            })
            .collect();
        jurisdictions.sort_by(|a, b| a["code"].as_str().cmp(&b["code"].as_str()));
        Ok(CallToolResult::structured(json!({
            "policy_version": self.policy.version,
            "blocked_taxonomies": blocked,
            "jurisdictions": jurisdictions,
            "position_limits": to_value(&self.policy.position_limits)?,
            "mnpi": to_value(&self.policy.mnpi_config)?,
        })))
    }

    #[tool(
        description = "Run the compliance router's pre-trade check on a proposed order without placing it. Evaluates taxonomy blocks, jurisdiction and retail rules, hedger tier, EQC approval, position/notional limits and MNPI attestation, and returns the decision, violations, warnings and required attestations.",
        annotations(
            title = "Pre-trade compliance check",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn check_order_compliance(
        &self,
        Parameters(p): Parameters<ComplianceCheckParams>,
    ) -> Result<CallToolResult, ErrorData> {
        let Some(tier) = parse_tier(&p.tier) else {
            return Err(ErrorData::invalid_params(
                "tier must be one of tier1, tier2, tier3",
                None,
            ));
        };
        let Some(side) = parse_side(&p.side) else {
            return Err(ErrorData::invalid_params("side must be buy or sell", None));
        };
        if !p.notional_usd.is_finite() || p.notional_usd < 0.0 {
            return Err(ErrorData::invalid_params(
                "notional_usd must be a non-negative number",
                None,
            ));
        }
        let jurisdiction = p.jurisdiction.trim().to_ascii_uppercase();
        let mut existing_positions = HashMap::new();
        existing_positions.insert(p.surface_id.clone(), p.existing_position);
        let now = Utc::now();
        let attestations = if p.has_mnpi_attestation {
            vec![Attestation {
                attestation_type: "MNPI_ATTESTATION".into(),
                attested_at: now,
                expires_at: now + chrono::Duration::hours(24),
                hedger_id: p.hedger_id.clone(),
            }]
        } else {
            Vec::new()
        };
        let ctx = ComplianceContext {
            hedger: HedgerInfo {
                id: p.hedger_id.clone(),
                tier,
                jurisdiction: jurisdiction.clone(),
                roles: p.roles.iter().map(|r| r.to_lowercase()).collect(),
                is_retail: p.is_retail,
                compliance_status: ComplianceStatus::Approved,
            },
            surface: SurfaceInfo {
                id: p.surface_id.clone(),
                taxonomy: p.taxonomy.clone(),
                surface_type: "interval".into(),
                is_eqc_approved: p.eqc_approved,
            },
            order: OrderInfo {
                id: format!("precheck-{}", Uuid::new_v4()),
                side,
                quantity: p.quantity,
                price: None,
                notional_value: p.notional_usd,
            },
            existing_positions,
            attestations,
        };
        let result = self.checker.check(&ctx);
        let mut out = to_value(&result)?;
        let rule_found = self.policy.get_jurisdiction(&jurisdiction).is_some();
        out["jurisdiction_rule_found"] = json!(rule_found);
        if !rule_found {
            out["note"] = json!(format!(
                "No jurisdiction rule configured for '{jurisdiction}', so the order is blocked (UnknownJurisdiction). Use ISO 3166-1 alpha-2 codes (e.g. GB, not UK)."
            ));
        }
        Ok(CallToolResult::structured(out))
    }

    #[tool(
        description = "Monte Carlo budget-at-risk for a set of event risks, hedged vs unhedged. Returns expected value, percentiles, VaR/CVaR(95), probability of missing budget, variance reduction and hedge cost-benefit. var_95 and cvar_95 are measured from each case's own expected value; prob_miss_budget is the share of paths below the budget (base_revenue - base_costs), the same threshold for both cases.",
        annotations(
            title = "Hedge scenario simulation",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn simulate_hedge_scenario(
        &self,
        Parameters(p): Parameters<HedgeScenarioParams>,
    ) -> Result<CallToolResult, ErrorData> {
        let scenario = build_scenario(&p)?;
        let as_of = scenario.created_at;
        let n = p
            .num_simulations
            .unwrap_or(10_000)
            .clamp(100, MAX_SIMULATIONS);
        let engine = MonteCarloEngine::new(n).with_seed(p.seed.unwrap_or(42));
        let mut analysis = tokio::task::spawn_blocking(move || engine.simulate(&scenario))
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        analysis.calculated_at = as_of;
        if p.as_of.is_some() {
            analysis.monte_carlo_stats.execution_time_ms = 0;
        }
        let mut value = to_value(&analysis)?;
        if let Some(obj) = value.as_object_mut() {
            obj.insert("as_of".into(), json!(as_of));
        }
        Ok(CallToolResult::structured(value))
    }
}

impl EventIndexMcp {
    /// The tool catalogue this server advertises (names, descriptions, JSON schemas).
    pub fn list_tool_definitions(&self) -> Vec<rmcp::model::Tool> {
        let mut tools = self.tool_router.list_all();
        tools.sort_by(|a, b| a.name.cmp(&b.name));
        tools
    }

    /// Run the checks behind `eventindex-mcp --self-check` through the same code
    /// the tools use, without an MCP client: the server advertises every tool its
    /// router defines and all are read-only, `list_hedgers` returns at least one
    /// hedger, and an order on a `sports` surface for `HEDGE-PHARMA-001` is
    /// rejected.
    pub async fn self_check(&self) -> Vec<SelfCheck> {
        // The expected catalogue comes from the `#[tool]` methods themselves (a
        // fresh router), so adding a tool doesn't need a change here.
        let expected = Self::tool_router().list_all().len();
        let tools = self.list_tool_definitions();
        let read_only = tools
            .iter()
            .all(|t| t.annotations.as_ref().and_then(|a| a.read_only_hint) == Some(true));
        let mut checks = vec![SelfCheck {
            name: "tool catalogue",
            ok: expected > 0 && tools.len() == expected && read_only,
            detail: if read_only {
                format!("{} of {expected} tools, all read-only", tools.len())
            } else {
                format!("{} of {expected} tools, not all read-only", tools.len())
            },
        }];

        let hedgers = match self.list_hedgers().await {
            Ok(result) => result
                .structured_content
                .as_ref()
                .and_then(|v| v["hedgers"].as_array())
                .map(|a| a.len())
                .unwrap_or(0),
            Err(_) => 0,
        };
        checks.push(SelfCheck {
            name: "list_hedgers",
            ok: hedgers > 0,
            detail: format!("{hedgers} hedger(s)"),
        });

        let order = ComplianceCheckParams {
            hedger_id: "HEDGE-PHARMA-001".into(),
            jurisdiction: "US".into(),
            tier: default_tier(),
            is_retail: false,
            roles: Vec::new(),
            surface_id: "FDA-APPROVAL-XYZ-2025".into(),
            taxonomy: "sports".into(),
            eqc_approved: true,
            side: default_side(),
            quantity: 1000,
            notional_usd: 630_000.0,
            existing_position: 0,
            has_mnpi_attestation: false,
        };
        let (rejected, detail) = match self.check_order_compliance(Parameters(order)).await {
            Ok(result) => {
                let out = result.structured_content.unwrap_or(Value::Null);
                let blocked = out["approved"] == json!(false)
                    && out["violations"]
                        .as_array()
                        .is_some_and(|v| v.iter().any(|v| v["violation_type"] == "TaxonomyBlock"));
                let detail = if blocked {
                    "sports order for HEDGE-PHARMA-001 rejected (TaxonomyBlock)".to_string()
                } else {
                    format!(
                        "sports order for HEDGE-PHARMA-001 was not rejected by the taxonomy block (approved: {})",
                        out["approved"]
                    )
                };
                (blocked, detail)
            }
            Err(e) => (
                false,
                format!("check_order_compliance failed: {}", e.message),
            ),
        };
        checks.push(SelfCheck {
            name: "compliance",
            ok: rejected,
            detail,
        });
        checks
    }
}

/// One result line of `eventindex-mcp --self-check`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelfCheck {
    /// Short name of the check.
    pub name: &'static str,
    /// Whether the check passed.
    pub ok: bool,
    /// What was observed.
    pub detail: String,
}

impl std::fmt::Display for SelfCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let status = if self.ok { "ok" } else { "FAIL" };
        write!(f, "{status} {}: {}", self.name, self.detail)
    }
}

fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut padded = data.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());

    for offset in (0..padded.len()).step_by(64) {
        let chunk = &padded[offset..offset + 64];
        let mut w = [0u32; 64];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            let j = i * 4;
            *word = u32::from_be_bytes([chunk[j], chunk[j + 1], chunk[j + 2], chunk[j + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (acc, val) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *acc = acc.wrapping_add(val);
        }
    }
    let mut out = [0u8; 32];
    for (i, val) in h.into_iter().enumerate() {
        out[i * 4..(i + 1) * 4].copy_from_slice(&val.to_be_bytes());
    }
    out
}

fn push_str(buf: &mut Vec<u8>, s: &str) {
    buf.extend_from_slice(&(s.len() as u64).to_le_bytes());
    buf.extend_from_slice(s.as_bytes());
}

fn canonical_scenario_bytes(p: &HedgeScenarioParams, seed: u64, as_of: DateTime<Utc>) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&seed.to_le_bytes());
    buf.extend_from_slice(&as_of.timestamp().to_le_bytes());
    buf.extend_from_slice(&as_of.timestamp_subsec_nanos().to_le_bytes());
    push_str(&mut buf, &p.name);
    buf.extend_from_slice(&p.base_revenue.to_bits().to_le_bytes());
    buf.extend_from_slice(&p.base_costs.to_bits().to_le_bytes());
    push_str(&mut buf, &p.currency);
    buf.extend_from_slice(&p.num_simulations.unwrap_or(10_000).to_le_bytes());
    buf.extend_from_slice(&(p.risk_events.len() as u64).to_le_bytes());
    for ev in &p.risk_events {
        push_str(&mut buf, &ev.name);
        buf.extend_from_slice(&ev.probability.to_bits().to_le_bytes());
        buf.extend_from_slice(&ev.impact_min.to_bits().to_le_bytes());
        buf.extend_from_slice(&ev.impact_mode.to_bits().to_le_bytes());
        buf.extend_from_slice(&ev.impact_max.to_bits().to_le_bytes());
        match ev.hedge_effectiveness {
            Some(h) => {
                buf.push(1);
                buf.extend_from_slice(&h.to_bits().to_le_bytes());
            }
            None => buf.push(0),
        }
        buf.extend_from_slice(&ev.hedge_cost.to_bits().to_le_bytes());
        match &ev.surface_id {
            Some(s) => {
                buf.push(1);
                push_str(&mut buf, s);
            }
            None => buf.push(0),
        }
    }
    buf
}

fn deterministic_uuid(scope: &[u8], payload: &[u8]) -> Uuid {
    let mut input = Vec::with_capacity(scope.len() + 1 + payload.len());
    input.extend_from_slice(scope);
    input.push(0);
    input.extend_from_slice(payload);
    let digest = sha256(&input);
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}

/// Translate the flat tool input into the FP&A crate's scenario model.
pub fn build_scenario(p: &HedgeScenarioParams) -> Result<ForecastingScenario, ErrorData> {
    if p.risk_events.is_empty() {
        return Err(ErrorData::invalid_params(
            "risk_events must contain at least one event",
            None,
        ));
    }
    let seed = p.seed.unwrap_or(42);
    let now = p.as_of.unwrap_or_else(Utc::now);
    let canonical = canonical_scenario_bytes(p, seed, now);
    let mut risk_factors = Vec::new();
    let mut positions = Vec::new();
    for (i, ev) in p.risk_events.iter().enumerate() {
        if !(0.0..=1.0).contains(&ev.probability) {
            return Err(ErrorData::invalid_params(
                format!("risk_events[{i}].probability must be within 0..1"),
                None,
            ));
        }
        if !(ev.impact_min <= ev.impact_mode && ev.impact_mode <= ev.impact_max) {
            return Err(ErrorData::invalid_params(
                format!("risk_events[{i}] requires impact_min <= impact_mode <= impact_max"),
                None,
            ));
        }
        if let Some(h) = ev.hedge_effectiveness {
            if !(0.0..=1.0).contains(&h) {
                return Err(ErrorData::invalid_params(
                    format!("risk_events[{i}].hedge_effectiveness must be within 0..1"),
                    None,
                ));
            }
        }
        let id = deterministic_uuid(format!("risk:{i}").as_bytes(), &canonical);
        let hedged = ev.hedge_effectiveness.is_some();
        risk_factors.push(RiskFactor {
            id,
            name: ev.name.clone(),
            category: RiskCategory::Regulatory,
            surface_id: ev.surface_id.clone(),
            probability: ev.probability,
            impact: ev.impact_mode,
            impact_distribution: Distribution::Triangular {
                min: ev.impact_min,
                mode: ev.impact_mode,
                max: ev.impact_max,
            },
            correlations: vec![],
            hedgeable: hedged,
            hedge_effectiveness: ev.hedge_effectiveness,
        });
        if hedged {
            positions.push(HedgePosition {
                surface_id: ev.surface_id.clone().unwrap_or_default(),
                target_size: 0,
                hedged_risk_factor_id: id,
                effectiveness: ev.hedge_effectiveness.unwrap_or(0.0),
                estimated_cost: ev.hedge_cost,
            });
        }
    }
    let margin = if p.base_revenue != 0.0 {
        (p.base_revenue - p.base_costs) / p.base_revenue
    } else {
        0.0
    };
    Ok(ForecastingScenario {
        scenario_id: deterministic_uuid(b"scenario", &canonical),
        name: p.name.clone(),
        description: "Created via eventindex-mcp simulate_hedge_scenario".into(),
        budget_assumptions: BudgetAssumptions {
            fiscal_year: now.format("%Y").to_string().parse().unwrap_or(2026),
            base_revenue: p.base_revenue,
            base_costs: p.base_costs,
            expected_margin: margin,
            currency: p.currency.clone(),
            assumptions: vec![],
        },
        risk_factors,
        timeline_expectations: TimelineExpectations {
            milestones: vec![],
            expected_events: vec![],
            planning_horizon_months: 12,
        },
        hedging_strategy: HedgingStrategy {
            name: "Per-event hedges".into(),
            target_hedge_ratio: 1.0,
            max_hedge_cost_pct: 1.0,
            positions,
            rebalance_frequency: RebalanceFrequency::EventDriven,
        },
        created_at: now,
        updated_at: now,
    })
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for EventIndexMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                "eventindex-mcp",
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(
                "EventIndex: enterprise event-risk hedging for treasury and risk teams. \
                 Use list_surfaces / list_hedgers to discover ids, get_portfolio and \
                 get_unhedged_exposures to understand a hedger's calendar risk, \
                 check_order_compliance before proposing any hedge, and \
                 simulate_hedge_scenario to quantify budget-at-risk with and without hedges. \
                 All tools are read-only; no orders are routed. Portfolio and market data \
                 come from the bundled demo dataset.",
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn sample_params(seed: Option<u64>, as_of: Option<DateTime<Utc>>) -> HedgeScenarioParams {
        HedgeScenarioParams {
            name: "Unit test".into(),
            base_revenue: 100.0,
            base_costs: 80.0,
            currency: "USD".into(),
            risk_events: vec![RiskEventInput {
                name: "Risk A".into(),
                probability: 0.25,
                impact_min: 1.0,
                impact_mode: 2.0,
                impact_max: 5.0,
                hedge_effectiveness: Some(0.5),
                hedge_cost: 0.5,
                surface_id: Some("SURF-1".into()),
            }],
            num_simulations: Some(500),
            seed,
            as_of,
        }
    }

    #[test]
    fn sha256_matches_nist_abc_vector() {
        let digest = sha256(b"abc");
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn build_scenario_ids_and_timestamps_are_deterministic() {
        let ts = Utc.with_ymd_and_hms(2026, 6, 1, 12, 0, 0).unwrap();
        let s1 = build_scenario(&sample_params(Some(42), Some(ts))).unwrap();
        let s2 = build_scenario(&sample_params(Some(42), Some(ts))).unwrap();
        assert_eq!(s1.scenario_id, s2.scenario_id);
        assert_eq!(s1.risk_factors[0].id, s2.risk_factors[0].id);
        assert_eq!(
            s1.hedging_strategy.positions[0].hedged_risk_factor_id,
            s1.risk_factors[0].id
        );
        assert_eq!(s1.created_at, ts);
        assert_eq!(s1.updated_at, ts);

        let s3 = build_scenario(&sample_params(Some(99), Some(ts))).unwrap();
        assert_ne!(s1.scenario_id, s3.scenario_id);
        assert_ne!(s1.risk_factors[0].id, s3.risk_factors[0].id);
    }
}
