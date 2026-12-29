use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Unique identifier for policy nodes
pub type PolicyNodeId = String;

/// Jurisdiction codes (ISO 3166-1 alpha-2)
pub type JurisdictionCode = String;

/// EU member states covered by the default policy. The group code `EU`
/// (an ISO 3166-1 exceptionally reserved code) expands to this list wherever
/// jurisdictions are configured.
pub const EU_MEMBER_STATES: &[&str] = &[
    "DE", "FR", "IT", "ES", "NL", "BE", "AT", "IE", "PT", "FI", "SE", "DK", "PL",
];

/// Default blocked taxonomies taken from the categories named in
/// 17 CFR 40.11(a)(1) (CFTC event contracts):
/// <https://www.ecfr.gov/current/title-17/chapter-I/part-40/section-40.11>
///
/// The rule also names activity that is unlawful under State or Federal law.
/// That is a legal judgement about a particular event, not a subject-matter
/// tag, so it is not a default taxonomy here: it belongs in Event
/// Qualification Committee review (`crates/eqc`). Deployments can still block
/// a surface tag such as `unlawful` with `blocked_taxonomies` in config.
pub const DEFAULT_BLOCKED_TAXONOMIES_CFTC_40_11: &[&str] =
    &["terrorism", "assassination", "war", "gaming"];

/// Additional default blocked taxonomies chosen as product policy. These are
/// not required by 17 CFR 40.11(a)(1).
pub const DEFAULT_BLOCKED_TAXONOMIES_PRODUCT: &[&str] =
    &["sports", "entertainment", "elections", "celebrity"];

/// Normalise and validate a configured jurisdiction code.
///
/// Codes must be ISO 3166-1 alpha-2 (two ASCII letters, case-insensitive).
/// `UK` is rejected because the ISO code for the United Kingdom is `GB`;
/// silently accepting it would leave the intended jurisdiction unrestricted.
/// `EU` is accepted and expands to [`EU_MEMBER_STATES`].
pub fn expand_jurisdiction_code(code: &str) -> Result<Vec<JurisdictionCode>, String> {
    let upper = code.trim().to_ascii_uppercase();
    if upper == "UK" {
        return Err("jurisdiction 'UK' is not ISO 3166-1 alpha-2; use 'GB'".to_string());
    }
    if upper.len() != 2 || !upper.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(format!(
            "jurisdiction '{code}' is not an ISO 3166-1 alpha-2 code"
        ));
    }
    if upper == "EU" {
        return Ok(EU_MEMBER_STATES.iter().map(|c| c.to_string()).collect());
    }
    Ok(vec![upper])
}

/// Policy graph containing all compliance rules
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyGraph {
    /// Version of the policy graph
    pub version: u32,
    /// When this policy was last updated
    pub updated_at: DateTime<Utc>,
    /// Policy nodes in the graph
    pub nodes: HashMap<PolicyNodeId, PolicyNode>,
    /// Edges connecting policy nodes (for chained evaluation)
    pub edges: Vec<PolicyEdge>,
    /// Hard-blocked taxonomies (sports, entertainment, etc.)
    pub blocked_taxonomies: HashSet<String>,
    /// Jurisdiction-specific rules
    pub jurisdiction_rules: HashMap<JurisdictionCode, JurisdictionPolicy>,
    /// Global position limits
    pub position_limits: PositionLimits,
    /// MNPI configuration
    pub mnpi_config: MNPIConfig,
}

impl Default for PolicyGraph {
    fn default() -> Self {
        Self::new()
    }
}

impl PolicyGraph {
    pub fn new() -> Self {
        let mut graph = Self {
            version: 1,
            updated_at: Utc::now(),
            nodes: HashMap::new(),
            edges: Vec::new(),
            blocked_taxonomies: HashSet::new(),
            jurisdiction_rules: HashMap::new(),
            position_limits: PositionLimits::default(),
            mnpi_config: MNPIConfig::default(),
        };

        graph.blocked_taxonomies.extend(
            DEFAULT_BLOCKED_TAXONOMIES_CFTC_40_11
                .iter()
                .map(|t| t.to_string()),
        );
        graph.blocked_taxonomies.extend(
            DEFAULT_BLOCKED_TAXONOMIES_PRODUCT
                .iter()
                .map(|t| t.to_string()),
        );

        // Initialize default jurisdiction rules
        graph.initialize_default_jurisdictions();

        graph
    }

    fn initialize_default_jurisdictions(&mut self) {
        // UK - Retail prohibited for event contracts
        self.jurisdiction_rules.insert(
            "GB".to_string(),
            JurisdictionPolicy {
                code: "GB".to_string(),
                name: "United Kingdom".to_string(),
                retail_allowed: false,
                institutional_allowed: true,
                required_disclosures: vec![
                    "FCA_RISK_WARNING".to_string(),
                    "CAPITAL_AT_RISK".to_string(),
                ],
                blocked_surfaces: HashSet::new(),
                max_position_multiplier: 0.5, // 50% of global limit
            },
        );

        // EU - Similar retail restrictions
        for &code in EU_MEMBER_STATES {
            self.jurisdiction_rules.insert(
                code.to_string(),
                JurisdictionPolicy {
                    code: code.to_string(),
                    name: format!("EU Member State ({})", code),
                    retail_allowed: false,
                    institutional_allowed: true,
                    required_disclosures: vec![
                        "MIFID_RISK_DISCLOSURE".to_string(),
                        "ESMA_WARNING".to_string(),
                    ],
                    blocked_surfaces: HashSet::new(),
                    max_position_multiplier: 0.5,
                },
            );
        }

        // Canada - Provincial variations, default conservative
        self.jurisdiction_rules.insert(
            "CA".to_string(),
            JurisdictionPolicy {
                code: "CA".to_string(),
                name: "Canada".to_string(),
                retail_allowed: false,
                institutional_allowed: true,
                required_disclosures: vec!["CSA_RISK_ACKNOWLEDGMENT".to_string()],
                blocked_surfaces: HashSet::new(),
                max_position_multiplier: 0.75,
            },
        );

        // Australia - ASIC regulated
        self.jurisdiction_rules.insert(
            "AU".to_string(),
            JurisdictionPolicy {
                code: "AU".to_string(),
                name: "Australia".to_string(),
                retail_allowed: false,
                institutional_allowed: true,
                required_disclosures: vec!["ASIC_PDS_REQUIRED".to_string()],
                blocked_surfaces: HashSet::new(),
                max_position_multiplier: 0.5,
            },
        );

        // Singapore - MAS regulated
        self.jurisdiction_rules.insert(
            "SG".to_string(),
            JurisdictionPolicy {
                code: "SG".to_string(),
                name: "Singapore".to_string(),
                retail_allowed: false,
                institutional_allowed: true,
                required_disclosures: vec!["MAS_RISK_DISCLOSURE".to_string()],
                blocked_surfaces: HashSet::new(),
                max_position_multiplier: 0.5,
            },
        );

        // US - CFTC DCM/SEF framework (institutional hedgers)
        self.jurisdiction_rules.insert(
            "US".to_string(),
            JurisdictionPolicy {
                code: "US".to_string(),
                name: "United States".to_string(),
                retail_allowed: false, // Only bona fide hedgers
                institutional_allowed: true,
                required_disclosures: vec![
                    "CFTC_RISK_DISCLOSURE".to_string(),
                    "HEDGER_CERTIFICATION".to_string(),
                ],
                blocked_surfaces: HashSet::new(),
                max_position_multiplier: 1.0,
            },
        );
    }

    /// Check if a taxonomy is blocked
    pub fn is_taxonomy_blocked(&self, taxonomy: &str) -> bool {
        self.blocked_taxonomies.contains(&taxonomy.to_lowercase())
    }

    /// Add taxonomies to the hard-blocked set (case-insensitive).
    pub fn block_taxonomies<I, S>(&mut self, taxonomies: I)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        for t in taxonomies {
            let t = t.as_ref().trim().to_lowercase();
            if !t.is_empty() {
                self.blocked_taxonomies.insert(t);
            }
        }
        self.updated_at = Utc::now();
    }

    /// Block retail participation in the given jurisdictions.
    ///
    /// Codes are validated with [`expand_jurisdiction_code`]. Jurisdictions
    /// without an existing rule get one that allows institutional hedgers
    /// only. Returns an error, leaving the policy unchanged, if any code is
    /// invalid.
    pub fn block_retail_jurisdictions<I, S>(&mut self, codes: I) -> Result<(), String>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut expanded = Vec::new();
        for code in codes {
            expanded.extend(expand_jurisdiction_code(code.as_ref())?);
        }
        for code in expanded {
            self.jurisdiction_rules
                .entry(code.clone())
                .and_modify(|j| j.retail_allowed = false)
                .or_insert_with(|| JurisdictionPolicy {
                    name: code.clone(),
                    code,
                    retail_allowed: false,
                    institutional_allowed: true,
                    required_disclosures: Vec::new(),
                    blocked_surfaces: HashSet::new(),
                    max_position_multiplier: 1.0,
                });
        }
        self.updated_at = Utc::now();
        Ok(())
    }

    /// Get jurisdiction policy
    pub fn get_jurisdiction(&self, code: &str) -> Option<&JurisdictionPolicy> {
        self.jurisdiction_rules.get(code)
    }

    /// Add a policy node
    pub fn add_node(&mut self, node: PolicyNode) {
        self.nodes.insert(node.id.clone(), node);
        self.updated_at = Utc::now();
        self.version += 1;
    }

    /// Add a policy edge
    pub fn add_edge(&mut self, edge: PolicyEdge) {
        self.edges.push(edge);
        self.updated_at = Utc::now();
    }

    /// Enabled time-rule nodes, in evaluation order: by `priority` (lower
    /// first), then by node id, so the first violation reported does not
    /// depend on hash-map order.
    pub fn time_rules(&self) -> Vec<(&PolicyNode, &TimeRule)> {
        let mut rules: Vec<(&PolicyNode, &TimeRule)> = self
            .nodes
            .values()
            .filter(|node| node.enabled)
            .filter_map(|node| match &node.node_type {
                PolicyNodeType::TimeRule(rule) => Some((node, rule)),
                _ => None,
            })
            .collect();
        rules.sort_by(|(a, _), (b, _)| a.priority.cmp(&b.priority).then_with(|| a.id.cmp(&b.id)));
        rules
    }

    /// SHA-256 hex digest over a canonical JSON form of the policy rules.
    ///
    /// Excludes volatile metadata (`updated_at`) and sorts all maps/sets so
    /// identical policy content hashes identically across restarts.
    pub fn canonical_hash(&self) -> String {
        let mut blocked_taxonomies: Vec<&str> =
            self.blocked_taxonomies.iter().map(String::as_str).collect();
        blocked_taxonomies.sort_unstable();

        let mut nodes: BTreeMap<&str, serde_json::Value> = BTreeMap::new();
        for (id, node) in &self.nodes {
            nodes.insert(
                id.as_str(),
                serde_json::json!({
                    "id": node.id,
                    "name": node.name,
                    "description": node.description,
                    "node_type": node.node_type,
                    "enabled": node.enabled,
                    "priority": node.priority,
                }),
            );
        }

        let mut edges: Vec<serde_json::Value> = self
            .edges
            .iter()
            .map(|e| serde_json::to_value(e).expect("canonical policy edge JSON serialization"))
            .collect();
        edges.sort_by_key(|v| v.to_string());

        let mut jurisdiction_rules: BTreeMap<&str, serde_json::Value> = BTreeMap::new();
        for (code, j) in &self.jurisdiction_rules {
            let mut blocked_surfaces: Vec<&str> =
                j.blocked_surfaces.iter().map(String::as_str).collect();
            blocked_surfaces.sort_unstable();
            jurisdiction_rules.insert(
                code.as_str(),
                serde_json::json!({
                    "code": j.code,
                    "name": j.name,
                    "retail_allowed": j.retail_allowed,
                    "institutional_allowed": j.institutional_allowed,
                    "required_disclosures": j.required_disclosures,
                    "blocked_surfaces": blocked_surfaces,
                    "max_position_multiplier": j.max_position_multiplier,
                }),
            );
        }

        let mut enhanced_surfaces: Vec<&str> = self
            .mnpi_config
            .enhanced_surfaces
            .iter()
            .map(String::as_str)
            .collect();
        enhanced_surfaces.sort_unstable();

        let mut restricted_parties: BTreeMap<&str, &Vec<RestrictedParty>> = BTreeMap::new();
        for (key, parties) in &self.mnpi_config.restricted_parties {
            restricted_parties.insert(key.as_str(), parties);
        }

        let payload = serde_json::json!({
            "version": self.version,
            "nodes": nodes,
            "edges": edges,
            "blocked_taxonomies": blocked_taxonomies,
            "jurisdiction_rules": jurisdiction_rules,
            "position_limits": self.position_limits,
            "mnpi_config": {
                "require_pre_order_attestation": self.mnpi_config.require_pre_order_attestation,
                "attestation_validity_hours": self.mnpi_config.attestation_validity_hours,
                "enhanced_surfaces": enhanced_surfaces,
                "covered_roles": self.mnpi_config.covered_roles,
                "restricted_parties": restricted_parties,
            },
        });
        let bytes = serde_json::to_vec(&payload).expect("canonical policy JSON serialization");
        sha256_hex(&bytes)
    }
}

/// Lowercase hex SHA-256 digest helper shared across policy and event-set hashing.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Individual policy node in the graph
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyNode {
    pub id: PolicyNodeId,
    pub name: String,
    pub description: String,
    pub node_type: PolicyNodeType,
    pub enabled: bool,
    pub priority: u32, // Lower = higher priority
    pub created_at: DateTime<Utc>,
}

/// Types of policy nodes
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PolicyNodeType {
    /// Static rule based on simple conditions
    StaticRule(StaticRule),
    /// WASM-based custom policy module
    WasmModule {
        module_bytes: Vec<u8>,
        entry_point: String,
    },
    /// Rate limiting rule
    RateLimit(RateLimitRule),
    /// Position limit rule
    PositionLimit(PositionLimitRule),
    /// Time-based rule (trading hours, blackout periods)
    TimeRule(TimeRule),
}

/// Edge connecting policy nodes
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyEdge {
    pub from: PolicyNodeId,
    pub to: PolicyNodeId,
    pub condition: EdgeCondition,
}

/// Condition for traversing a policy edge
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EdgeCondition {
    Always,
    OnPass,
    OnFail,
    OnWarning,
}

/// Static rule definition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StaticRule {
    pub conditions: Vec<RuleCondition>,
    pub action: RuleAction,
    pub combine_logic: CombineLogic,
}

/// Condition within a rule
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RuleCondition {
    /// Check hedger tier
    HedgerTier { allowed_tiers: Vec<String> },
    /// Check surface type
    SurfaceType { allowed_types: Vec<String> },
    /// Check jurisdiction
    Jurisdiction {
        allowed: Vec<String>,
        blocked: Vec<String>,
    },
    /// Check order size
    OrderSize { min: Option<u64>, max: Option<u64> },
    /// Check taxonomy category
    Taxonomy { blocked: Vec<String> },
    /// Custom field check
    Custom {
        field: String,
        operator: String,
        value: String,
    },
}

/// Action to take when rule matches
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RuleAction {
    Allow,
    Block { reason: String },
    Warn { message: String },
    RequireAttestation { attestation_type: String },
}

/// How to combine multiple conditions
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CombineLogic {
    All,  // AND
    Any,  // OR
    None, // NOR
}

/// Rate limiting rule
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RateLimitRule {
    pub max_requests: u32,
    pub window_seconds: u32,
    pub scope: RateLimitScope,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RateLimitScope {
    Global,
    PerHedger,
    PerSurface,
    PerHedgerSurface,
}

/// Position limit rule
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionLimitRule {
    pub max_position: u64,
    pub max_notional: f64,
    pub scope: PositionLimitScope,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PositionLimitScope {
    Global,
    PerSurface,
    PerHedger,
    PerHedgerSurface,
}

/// Time-based rule
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeRule {
    pub rule_type: TimeRuleType,
}

/// The kinds of time rule `ComplianceChecker::check` evaluates at the
/// order's `order_time`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TimeRuleType {
    /// Orders are allowed only when the local hour in `timezone` is in
    /// `[start_hour, end_hour)`. `start_hour` is 0..=23 and `end_hour` is
    /// 0..=24 (24 means midnight at the end of the day). A window with
    /// `start_hour > end_hour` wraps past midnight (e.g. 22..6). `timezone` is
    /// an IANA name such as `America/New_York` or `UTC`.
    TradingHours {
        start_hour: u8,
        end_hour: u8,
        timezone: String,
    },
    /// No orders in `[start, end)`.
    BlackoutPeriod {
        start: DateTime<Utc>,
        end: DateTime<Utc>,
        reason: String,
    },
    /// No orders in the `hours_before` hours up to a scheduled event that the
    /// order's surface resolves on or that affects the same asset:
    /// `[event - hours_before, event)`.
    PreEventFreeze { hours_before: u32 },
}

impl TimeRuleType {
    /// Check that the rule is well formed. The checker rejects every order
    /// while a malformed rule is enabled (it fails closed).
    pub fn validate(&self) -> Result<(), String> {
        match self {
            TimeRuleType::TradingHours {
                start_hour,
                end_hour,
                timezone,
            } => {
                if *start_hour > 23 {
                    return Err(format!("start_hour {start_hour} is not in 0..=23"));
                }
                if *end_hour > 24 {
                    return Err(format!("end_hour {end_hour} is not in 0..=24"));
                }
                if start_hour == end_hour {
                    return Err(format!(
                        "start_hour and end_hour are both {start_hour}, so the window is empty"
                    ));
                }
                parse_timezone(timezone).map(|_| ())
            }
            TimeRuleType::BlackoutPeriod { start, end, .. } => {
                if end <= start {
                    return Err(format!(
                        "blackout end {} is not after its start {}",
                        end.to_rfc3339(),
                        start.to_rfc3339()
                    ));
                }
                Ok(())
            }
            TimeRuleType::PreEventFreeze { .. } => Ok(()),
        }
    }
}

/// Parse an IANA time zone name such as `Europe/London` or `UTC`.
pub fn parse_timezone(name: &str) -> Result<chrono_tz::Tz, String> {
    name.trim()
        .parse::<chrono_tz::Tz>()
        .map_err(|_| format!("timezone '{name}' is not an IANA time zone name"))
}

/// Jurisdiction-specific policy
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JurisdictionPolicy {
    pub code: JurisdictionCode,
    pub name: String,
    pub retail_allowed: bool,
    pub institutional_allowed: bool,
    pub required_disclosures: Vec<String>,
    pub blocked_surfaces: HashSet<String>,
    pub max_position_multiplier: f64, // Multiplier on global limits
}

/// Global position limits configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionLimits {
    /// Maximum position per hedger per surface (contracts)
    pub max_position_per_surface: u64,
    /// Maximum total position per hedger (contracts)
    pub max_total_position: u64,
    /// Maximum notional exposure per hedger
    pub max_notional_exposure: f64,
    /// Concentration limit (% of open interest)
    pub max_concentration_pct: f64,
}

impl Default for PositionLimits {
    fn default() -> Self {
        Self {
            max_position_per_surface: 10_000,
            max_total_position: 100_000,
            max_notional_exposure: 10_000_000.0, // $10M
            max_concentration_pct: 25.0,         // 25% of OI
        }
    }
}

/// A party prohibited from trading a surface or taxonomy due to MNPI risk.
///
/// Matches when `hedger_id` equals the hedger's identifier or `affiliation`
/// matches any entry in the hedger's affiliations (trimmed, ASCII
/// case-insensitive). If both fields are set, either match blocks the order.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RestrictedParty {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hedger_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub affiliation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl RestrictedParty {
    /// Returns true if this restriction applies to the given hedger.
    pub fn matches(&self, hedger_id: &str, affiliations: &[String]) -> bool {
        let id_match = self.hedger_id.as_deref().is_some_and(|restricted| {
            let restricted = restricted.trim();
            !restricted.is_empty() && restricted.eq_ignore_ascii_case(hedger_id.trim())
        });
        let affiliation_match = self.affiliation.as_deref().is_some_and(|restricted| {
            let restricted = restricted.trim();
            !restricted.is_empty()
                && affiliations
                    .iter()
                    .any(|aff| restricted.eq_ignore_ascii_case(aff.trim()))
        });
        id_match || affiliation_match
    }
}

/// MNPI (Material Non-Public Information) configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MNPIConfig {
    /// Require attestation before each order
    pub require_pre_order_attestation: bool,
    /// Attestation validity period in hours
    pub attestation_validity_hours: u32,
    /// Surfaces requiring enhanced MNPI checks
    pub enhanced_surfaces: HashSet<String>,
    /// Roles that require MNPI attestation
    pub covered_roles: Vec<String>,
    /// Parties hard-blocked from trading a surface id or taxonomy (cannot be overridden by attestation)
    #[serde(default)]
    pub restricted_parties: HashMap<String, Vec<RestrictedParty>>,
}

impl Default for MNPIConfig {
    fn default() -> Self {
        Self {
            require_pre_order_attestation: true,
            attestation_validity_hours: 24,
            enhanced_surfaces: HashSet::new(),
            covered_roles: vec![
                "executive".to_string(),
                "insider".to_string(),
                "board_member".to_string(),
            ],
            restricted_parties: HashMap::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jurisdiction_codes_must_be_iso_alpha2() {
        assert_eq!(expand_jurisdiction_code("gb").unwrap(), vec!["GB"]);
        assert!(expand_jurisdiction_code("UK").unwrap_err().contains("GB"));
        assert!(expand_jurisdiction_code("GBR").is_err());
        assert!(expand_jurisdiction_code("G1").is_err());
        assert_eq!(
            expand_jurisdiction_code("EU").unwrap().len(),
            EU_MEMBER_STATES.len()
        );
    }

    #[test]
    fn block_retail_jurisdictions_applies_and_validates() {
        let mut graph = PolicyGraph::new();
        graph
            .jurisdiction_rules
            .get_mut("GB")
            .unwrap()
            .retail_allowed = true;
        graph
            .block_retail_jurisdictions(["gb", "EU", "NZ"])
            .unwrap();
        assert!(!graph.get_jurisdiction("GB").unwrap().retail_allowed);
        assert!(!graph.get_jurisdiction("FR").unwrap().retail_allowed);
        let nz = graph.get_jurisdiction("NZ").unwrap();
        assert!(!nz.retail_allowed && nz.institutional_allowed);

        let before = graph.jurisdiction_rules.len();
        assert!(graph.block_retail_jurisdictions(["JP", "UK"]).is_err());
        assert_eq!(graph.jurisdiction_rules.len(), before, "no partial apply");
    }

    #[test]
    fn block_taxonomies_is_case_insensitive() {
        let mut graph = PolicyGraph::new();
        graph.block_taxonomies(["Lottery", " crime "]);
        assert!(graph.is_taxonomy_blocked("lottery"));
        assert!(graph.is_taxonomy_blocked("CRIME"));
    }

    #[test]
    fn test_default_policy_graph() {
        let graph = PolicyGraph::new();

        // Check blocked taxonomies
        assert!(graph.is_taxonomy_blocked("sports"));
        assert!(graph.is_taxonomy_blocked("SPORTS")); // Case insensitive
        assert!(graph.is_taxonomy_blocked("entertainment"));
        assert!(!graph.is_taxonomy_blocked("macro"));

        // 17 CFR 40.11(a)(1) categories are blocked by default (#29).
        for t in DEFAULT_BLOCKED_TAXONOMIES_CFTC_40_11 {
            assert!(graph.is_taxonomy_blocked(t), "{t}");
        }
        assert!(graph.is_taxonomy_blocked("terrorism"));
        assert!(graph.is_taxonomy_blocked("WAR"));
        // Product-policy defaults are kept.
        for t in DEFAULT_BLOCKED_TAXONOMIES_PRODUCT {
            assert!(graph.is_taxonomy_blocked(t), "{t}");
        }
        assert_eq!(graph.blocked_taxonomies.len(), 8);

        // Check jurisdiction rules
        assert!(graph.get_jurisdiction("US").is_some());
        assert!(graph.get_jurisdiction("GB").is_some());
        assert!(graph.get_jurisdiction("XX").is_none());

        let us = graph.get_jurisdiction("US").unwrap();
        assert!(!us.retail_allowed);
        assert!(us.institutional_allowed);
    }

    #[test]
    fn test_jurisdiction_retail_blocks() {
        let graph = PolicyGraph::new();

        // All configured jurisdictions should block retail
        for code in ["US", "GB", "DE", "CA", "AU", "SG"] {
            let policy = graph.get_jurisdiction(code).unwrap();
            assert!(
                !policy.retail_allowed,
                "Jurisdiction {} should block retail",
                code
            );
        }
    }

    #[test]
    fn test_add_policy_node() {
        let mut graph = PolicyGraph::new();
        let initial_version = graph.version;

        let node = PolicyNode {
            id: "test-node".to_string(),
            name: "Test Node".to_string(),
            description: "A test policy node".to_string(),
            node_type: PolicyNodeType::StaticRule(StaticRule {
                conditions: vec![],
                action: RuleAction::Allow,
                combine_logic: CombineLogic::All,
            }),
            enabled: true,
            priority: 100,
            created_at: Utc::now(),
        };

        graph.add_node(node);

        assert_eq!(graph.version, initial_version + 1);
        assert!(graph.nodes.contains_key("test-node"));
    }

    #[test]
    fn canonical_hash_is_stable_across_instances_and_tracks_changes() {
        let g1 = PolicyGraph::new();
        let g2 = PolicyGraph::new();
        let h1 = g1.canonical_hash();
        let h2 = g2.canonical_hash();
        assert_eq!(h1.len(), 64);
        assert_eq!(h1, h2);

        let mut modified = PolicyGraph::new();
        modified.block_taxonomies(["crypto"]);
        assert_ne!(modified.canonical_hash(), h1);

        let mut g_early = PolicyGraph::new();
        let mut g_late = PolicyGraph::new();
        let node_early = PolicyNode {
            id: "node-1".to_string(),
            name: "Block small qty".to_string(),
            description: "Deterministic rule".to_string(),
            node_type: PolicyNodeType::StaticRule(StaticRule {
                conditions: vec![],
                action: RuleAction::Allow,
                combine_logic: CombineLogic::All,
            }),
            enabled: true,
            priority: 50,
            created_at: DateTime::from_timestamp(1_700_000_000, 0).expect("valid timestamp"),
        };
        let mut node_late = node_early.clone();
        node_late.created_at = DateTime::from_timestamp(1_800_000_000, 0).expect("valid timestamp");
        g_early.add_node(node_early);
        g_late.add_node(node_late);
        assert_eq!(g_early.canonical_hash(), g_late.canonical_hash());

        let mut restricted = PolicyGraph::new();
        assert!(restricted.mnpi_config.restricted_parties.is_empty());
        restricted.mnpi_config.restricted_parties.insert(
            "FDA-APPROVAL-XYZ".to_string(),
            vec![RestrictedParty {
                hedger_id: None,
                affiliation: Some("Acme Pharma".to_string()),
                reason: Some("Issuer employee".to_string()),
            }],
        );
        assert_ne!(restricted.canonical_hash(), h1);
    }
}
