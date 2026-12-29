use crate::policy::*;
use chrono::{DateTime, Duration, SecondsFormat, Timelike, Utc};
use eventindex_shared::types::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tracing::{debug, info, warn};

/// Result of a compliance check
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComplianceResult {
    /// Whether the order is approved
    pub approved: bool,
    /// Overall decision
    pub decision: ComplianceDecision,
    /// Individual violations found
    pub violations: Vec<ComplianceViolation>,
    /// Warnings (non-blocking issues)
    pub warnings: Vec<ComplianceWarning>,
    /// Required attestations before order can proceed
    pub required_attestations: Vec<AttestationRequirement>,
    /// Timestamp of the check
    pub checked_at: DateTime<Utc>,
    /// Policy version used
    pub policy_version: u32,
}

impl ComplianceResult {
    pub fn approved() -> Self {
        Self {
            approved: true,
            decision: ComplianceDecision::Approved,
            violations: Vec::new(),
            warnings: Vec::new(),
            required_attestations: Vec::new(),
            checked_at: Utc::now(),
            policy_version: 0,
        }
    }

    pub fn rejected(reason: String) -> Self {
        Self {
            approved: false,
            decision: ComplianceDecision::Rejected { reason },
            violations: Vec::new(),
            warnings: Vec::new(),
            required_attestations: Vec::new(),
            checked_at: Utc::now(),
            policy_version: 0,
        }
    }
}

/// Overall compliance decision
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ComplianceDecision {
    Approved,
    Rejected { reason: String },
    RequiresAttestation,
    PendingReview,
}

/// A compliance violation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComplianceViolation {
    pub violation_type: ViolationType,
    pub severity: ViolationSeverity,
    pub description: String,
    pub policy_node_id: Option<String>,
    pub details: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ViolationType {
    TaxonomyBlock,
    JurisdictionBlock,
    RetailBlock,
    MNPIViolation,
    PositionLimitExceeded,
    RateLimitExceeded,
    TradingHoursViolation,
    BlackoutPeriod,
    InsufficientTier,
    SurfaceNotApproved,
    /// The hedger's jurisdiction has no rule in the policy
    UnknownJurisdiction,
    /// The hedger's compliance status is not `Approved`
    HedgerNotApproved,
    AttestationRequired,
    CustomViolation,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ViolationSeverity {
    Info,
    Warning,
    Error,
    Critical,
}

/// A compliance warning (non-blocking)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComplianceWarning {
    pub warning_type: String,
    pub message: String,
    pub details: HashMap<String, String>,
}

/// Required attestation before order can proceed
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttestationRequirement {
    pub attestation_type: String,
    pub description: String,
    pub expires_at: Option<DateTime<Utc>>,
}

/// Context for compliance checks
#[derive(Debug, Clone)]
pub struct ComplianceContext {
    pub hedger: HedgerInfo,
    pub surface: SurfaceInfo,
    pub order: OrderInfo,
    pub existing_positions: HashMap<String, i64>,
    pub attestations: Vec<Attestation>,
}

impl ComplianceContext {
    fn current_position(&self) -> i64 {
        self.existing_positions
            .get(&self.surface.id)
            .copied()
            .unwrap_or(0)
    }

    fn resulting_position(&self) -> i128 {
        // Widen before combining a signed position with an unsigned order quantity.
        let current = i128::from(self.current_position());
        let quantity = i128::from(self.order.quantity);
        match self.order.side {
            OrderSide::Buy => current + quantity,
            OrderSide::Sell => current - quantity,
        }
    }
}

/// Hedger information for compliance checks
#[derive(Debug, Clone)]
pub struct HedgerInfo {
    pub id: String,
    pub tier: HedgerTier,
    pub jurisdiction: String,
    pub roles: Vec<String>,
    pub affiliations: Vec<String>,
    pub is_retail: bool,
    pub compliance_status: ComplianceStatus,
}

/// Surface information for compliance checks
#[derive(Debug, Clone)]
pub struct SurfaceInfo {
    pub id: String,
    pub taxonomy: String,
    pub surface_type: String,
    pub is_eqc_approved: bool,
    /// Scheduled times of the event this surface resolves on and of any other
    /// event that affects the same asset. `PreEventFreeze` rules are checked
    /// against these; leave it empty if no time is known.
    pub event_times: Vec<DateTime<Utc>>,
}

/// Order information for compliance checks
#[derive(Debug, Clone)]
pub struct OrderInfo {
    pub id: String,
    pub side: OrderSide,
    pub quantity: u64,
    pub price: Option<u64>,
    pub notional_value: f64,
    /// When the order is placed. Time rules (trading hours, blackout periods,
    /// pre-event freezes) are evaluated at this instant; the checker does not
    /// read the system clock for them, so a check can be reproduced.
    pub order_time: DateTime<Utc>,
}

/// Attestation record
#[derive(Debug, Clone)]
pub struct Attestation {
    pub attestation_type: String,
    pub attested_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub hedger_id: String,
}

/// Compliance checker that evaluates orders against policy
pub struct ComplianceChecker {
    policy: PolicyGraph,
}

impl ComplianceChecker {
    pub fn new(policy: PolicyGraph) -> Self {
        Self { policy }
    }

    pub fn with_default_policy() -> Self {
        Self::new(PolicyGraph::new())
    }

    /// Update the policy graph
    pub fn update_policy(&mut self, policy: PolicyGraph) {
        info!(version = policy.version, "Updating compliance policy");
        self.policy = policy;
    }

    /// Get current policy version
    pub fn policy_version(&self) -> u32 {
        self.policy.version
    }

    /// Check if an order complies with all policies
    pub fn check(&self, context: &ComplianceContext) -> ComplianceResult {
        let mut result = ComplianceResult::approved();
        result.policy_version = self.policy.version;

        debug!(
            hedger_id = %context.hedger.id,
            surface_id = %context.surface.id,
            "Starting compliance check"
        );

        // 1. Only approved hedgers may place orders
        if let Some(violation) = self.check_hedger_status(&context.hedger) {
            result.violations.push(violation);
            result.approved = false;
            result.decision = ComplianceDecision::Rejected {
                reason: format!(
                    "Hedger compliance status is {:?}, not Approved",
                    context.hedger.compliance_status
                ),
            };
            return result;
        }

        // 2. Check taxonomy blocks
        if let Some(violation) = self.check_taxonomy(&context.surface) {
            result.violations.push(violation);
            result.approved = false;
            result.decision = ComplianceDecision::Rejected {
                reason: "Surface taxonomy is blocked".to_string(),
            };
            return result;
        }

        // 3. Check jurisdiction rules (an unknown jurisdiction is blocked)
        if let Some(violation) = self.check_jurisdiction(&context.hedger) {
            let reason = if violation.violation_type == ViolationType::UnknownJurisdiction {
                format!(
                    "No jurisdiction rule for '{}'; unknown jurisdictions are blocked",
                    context.hedger.jurisdiction
                )
            } else {
                "Order blocked by jurisdiction rules".to_string()
            };
            result.violations.push(violation);
            result.approved = false;
            result.decision = ComplianceDecision::Rejected { reason };
            return result;
        }

        // 4. Check retail restrictions
        if let Some(violation) = self.check_retail_restrictions(&context.hedger) {
            result.violations.push(violation);
            result.approved = false;
            result.decision = ComplianceDecision::Rejected {
                reason: "Retail trading not permitted".to_string(),
            };
            return result;
        }

        // 5. Check hedger tier
        if let Some(violation) = self.check_hedger_tier(&context.hedger) {
            result.violations.push(violation);
            result.approved = false;
            result.decision = ComplianceDecision::Rejected {
                reason: "Insufficient hedger tier".to_string(),
            };
            return result;
        }

        // 6. Check surface approval (EQC)
        if let Some(violation) = self.check_surface_approval(&context.surface) {
            result.violations.push(violation);
            result.approved = false;
            result.decision = ComplianceDecision::Rejected {
                reason: "Surface not EQC approved".to_string(),
            };
            return result;
        }

        // 7. Check time rules (trading hours, blackout periods, pre-event freezes)
        if let Some(violation) = self.check_time_rules(context) {
            let reason = violation.description.clone();
            result.violations.push(violation);
            result.approved = false;
            result.decision = ComplianceDecision::Rejected { reason };
            return result;
        }

        // 8. Check position limits
        if let Some(violation) = self.check_position_limits(context) {
            result.violations.push(violation);
            result.approved = false;
            result.decision = ComplianceDecision::Rejected {
                reason: "Position limit exceeded".to_string(),
            };
            return result;
        }

        // 9. Block restricted parties for this surface or taxonomy (cannot be overridden by attestation)
        if let Some(violation) = self.check_mnpi_restricted_party(context) {
            let reason = violation.description.clone();
            result.violations.push(violation);
            result.approved = false;
            result.decision = ComplianceDecision::Rejected { reason };
            return result;
        }

        // 10. Check MNPI attestation
        if let Some(requirement) = self.check_mnpi_attestation(context) {
            // Check if valid attestation exists
            let has_valid_attestation = context.attestations.iter().any(|a| {
                a.attestation_type == requirement.attestation_type
                    && a.hedger_id == context.hedger.id
                    && a.expires_at > Utc::now()
            });

            if !has_valid_attestation {
                result.required_attestations.push(requirement);
                result.approved = false;
                result.decision = ComplianceDecision::RequiresAttestation;
                return result;
            }
        }

        // 11. Add any warnings
        self.add_warnings(&mut result, context);

        info!(
            hedger_id = %context.hedger.id,
            surface_id = %context.surface.id,
            approved = result.approved,
            "Compliance check completed"
        );

        result
    }

    /// Check that the hedger's compliance status is `Approved`
    fn check_hedger_status(&self, hedger: &HedgerInfo) -> Option<ComplianceViolation> {
        if matches!(hedger.compliance_status, ComplianceStatus::Approved) {
            return None;
        }

        let status = format!("{:?}", hedger.compliance_status);
        warn!(hedger_id = %hedger.id, status = %status, "Hedger not approved");

        Some(ComplianceViolation {
            violation_type: ViolationType::HedgerNotApproved,
            severity: ViolationSeverity::Critical,
            description: format!(
                "Hedger compliance status is {status}; only Approved hedgers may place orders"
            ),
            policy_node_id: None,
            details: {
                let mut d = HashMap::new();
                d.insert("hedger_id".to_string(), hedger.id.clone());
                d.insert("compliance_status".to_string(), status);
                d
            },
        })
    }

    /// Check taxonomy restrictions
    fn check_taxonomy(&self, surface: &SurfaceInfo) -> Option<ComplianceViolation> {
        if self.policy.is_taxonomy_blocked(&surface.taxonomy) {
            warn!(
                taxonomy = %surface.taxonomy,
                surface_id = %surface.id,
                "Taxonomy blocked"
            );

            return Some(ComplianceViolation {
                violation_type: ViolationType::TaxonomyBlock,
                severity: ViolationSeverity::Critical,
                description: format!(
                    "Surface taxonomy '{}' is not permitted for trading",
                    surface.taxonomy
                ),
                policy_node_id: None,
                details: {
                    let mut d = HashMap::new();
                    d.insert("taxonomy".to_string(), surface.taxonomy.clone());
                    d.insert("surface_id".to_string(), surface.id.clone());
                    d
                },
            });
        }

        None
    }

    /// Check jurisdiction rules
    fn check_jurisdiction(&self, hedger: &HedgerInfo) -> Option<ComplianceViolation> {
        let Some(jurisdiction) = self.policy.get_jurisdiction(&hedger.jurisdiction) else {
            // Fail closed: a code with no rule (a typo, `XX`, a country nobody
            // added yet) is blocked rather than treated as allowed.
            warn!(jurisdiction = %hedger.jurisdiction, "Unknown jurisdiction");
            return Some(ComplianceViolation {
                violation_type: ViolationType::UnknownJurisdiction,
                severity: ViolationSeverity::Critical,
                description: format!(
                    "No jurisdiction rule for '{}'; orders from unknown jurisdictions are blocked",
                    hedger.jurisdiction
                ),
                policy_node_id: None,
                details: {
                    let mut d = HashMap::new();
                    d.insert("jurisdiction".to_string(), hedger.jurisdiction.clone());
                    d
                },
            });
        };

        // Check if jurisdiction has specific blocks
        if !jurisdiction.institutional_allowed && !hedger.is_retail {
            return Some(ComplianceViolation {
                violation_type: ViolationType::JurisdictionBlock,
                severity: ViolationSeverity::Critical,
                description: format!(
                    "Institutional trading not permitted in {}",
                    jurisdiction.name
                ),
                policy_node_id: None,
                details: {
                    let mut d = HashMap::new();
                    d.insert("jurisdiction".to_string(), hedger.jurisdiction.clone());
                    d
                },
            });
        }

        None
    }

    /// Check retail restrictions
    fn check_retail_restrictions(&self, hedger: &HedgerInfo) -> Option<ComplianceViolation> {
        if !hedger.is_retail {
            return None;
        }

        // Check jurisdiction retail policy
        if let Some(jurisdiction) = self.policy.get_jurisdiction(&hedger.jurisdiction) {
            if !jurisdiction.retail_allowed {
                return Some(ComplianceViolation {
                    violation_type: ViolationType::RetailBlock,
                    severity: ViolationSeverity::Critical,
                    description: format!(
                        "Retail trading not permitted in {}. Only institutional hedgers allowed.",
                        jurisdiction.name
                    ),
                    policy_node_id: None,
                    details: {
                        let mut d = HashMap::new();
                        d.insert("jurisdiction".to_string(), hedger.jurisdiction.clone());
                        d.insert("hedger_type".to_string(), "retail".to_string());
                        d
                    },
                });
            }
        }

        None
    }

    /// Check hedger tier requirements
    fn check_hedger_tier(&self, hedger: &HedgerInfo) -> Option<ComplianceViolation> {
        match hedger.tier {
            HedgerTier::Tier1 | HedgerTier::Tier2 => None, // Allowed to trade
            HedgerTier::Tier3 => {
                // Tier 3 is read-only
                Some(ComplianceViolation {
                    violation_type: ViolationType::InsufficientTier,
                    severity: ViolationSeverity::Error,
                    description: "Tier 3 accounts are read-only and cannot place orders"
                        .to_string(),
                    policy_node_id: None,
                    details: {
                        let mut d = HashMap::new();
                        d.insert("hedger_tier".to_string(), "Tier3".to_string());
                        d
                    },
                })
            }
        }
    }

    /// Check if surface is EQC approved
    fn check_surface_approval(&self, surface: &SurfaceInfo) -> Option<ComplianceViolation> {
        if !surface.is_eqc_approved {
            return Some(ComplianceViolation {
                violation_type: ViolationType::SurfaceNotApproved,
                severity: ViolationSeverity::Error,
                description: format!(
                    "Surface '{}' has not been approved by the Event Qualification Committee",
                    surface.id
                ),
                policy_node_id: None,
                details: {
                    let mut d = HashMap::new();
                    d.insert("surface_id".to_string(), surface.id.clone());
                    d
                },
            });
        }

        None
    }

    /// Evaluate the policy's enabled time rules at `context.order.order_time`
    /// and return the first violation, in [`PolicyGraph::time_rules`] order.
    fn check_time_rules(&self, context: &ComplianceContext) -> Option<ComplianceViolation> {
        self.policy
            .time_rules()
            .into_iter()
            .find_map(|(node, rule)| evaluate_time_rule(node, rule, context))
    }

    fn adjusted_limits(&self, context: &ComplianceContext) -> (u64, f64) {
        let limits = &self.policy.position_limits;
        let multiplier = self
            .policy
            .get_jurisdiction(&context.hedger.jurisdiction)
            .map(|j| j.max_position_multiplier)
            .unwrap_or(1.0);

        (
            (limits.max_position_per_surface as f64 * multiplier) as u64,
            limits.max_notional_exposure * multiplier,
        )
    }

    /// Check position limits
    fn check_position_limits(&self, context: &ComplianceContext) -> Option<ComplianceViolation> {
        let (adjusted_max, max_notional) = self.adjusted_limits(context);
        let resulting_position = context.resulting_position();
        let resulting_abs = resulting_position.unsigned_abs();
        if resulting_abs > u128::from(adjusted_max)
            && resulting_abs >= i128::from(context.current_position()).unsigned_abs()
        {
            return Some(ComplianceViolation {
                violation_type: ViolationType::PositionLimitExceeded,
                severity: ViolationSeverity::Error,
                description: format!(
                    "Resulting position {resulting_position} exceeds the absolute position limit of {adjusted_max}"
                ),
                policy_node_id: None,
                details: {
                    let mut d = HashMap::new();
                    d.insert("current_position".to_string(), context.current_position().to_string());
                    d.insert("order_quantity".to_string(), context.order.quantity.to_string());
                    d.insert("max_position".to_string(), adjusted_max.to_string());
                    d
                },
            });
        }

        // Check notional limits
        if context.order.notional_value > max_notional {
            return Some(ComplianceViolation {
                violation_type: ViolationType::PositionLimitExceeded,
                severity: ViolationSeverity::Error,
                description: format!(
                    "Order notional value (${:.2}) exceeds limit (${:.2})",
                    context.order.notional_value, max_notional
                ),
                policy_node_id: None,
                details: {
                    let mut d = HashMap::new();
                    d.insert(
                        "notional_value".to_string(),
                        context.order.notional_value.to_string(),
                    );
                    d.insert("max_notional".to_string(), max_notional.to_string());
                    d
                },
            });
        }

        None
    }

    /// Block hedgers explicitly restricted from trading a surface or taxonomy due to MNPI risk.
    fn check_mnpi_restricted_party(
        &self,
        context: &ComplianceContext,
    ) -> Option<ComplianceViolation> {
        let mut entries: Vec<(&String, &Vec<RestrictedParty>)> = self
            .policy
            .mnpi_config
            .restricted_parties
            .iter()
            .filter(|(key, _)| {
                let k = key.trim();
                k.eq_ignore_ascii_case(context.surface.id.trim())
                    || k.eq_ignore_ascii_case(context.surface.taxonomy.trim())
            })
            .collect();
        // Deterministic match order across HashMap iterations.
        entries.sort_by_key(|(k, _)| *k);

        for (scope_key, parties) in entries {
            for party in parties {
                if party.matches(&context.hedger.id, &context.hedger.affiliations) {
                    warn!(
                        hedger_id = %context.hedger.id,
                        surface_id = %context.surface.id,
                        restricted_scope = %scope_key,
                        "Hedger restricted from trading surface due to MNPI policy"
                    );
                    let mut details = HashMap::new();
                    details.insert("hedger_id".to_string(), context.hedger.id.clone());
                    details.insert("surface_id".to_string(), context.surface.id.clone());
                    details.insert("matched_rule".to_string(), scope_key.clone());
                    let suffix = match party.reason.as_deref().map(str::trim) {
                        Some(reason) if !reason.is_empty() => {
                            details.insert("reason".to_string(), reason.to_string());
                            format!(": {reason}")
                        }
                        _ => String::new(),
                    };
                    return Some(ComplianceViolation {
                        violation_type: ViolationType::MNPIViolation,
                        severity: ViolationSeverity::Critical,
                        description: format!(
                            "Hedger '{}' is restricted from trading surface '{}' (matched '{scope_key}'){suffix}; attestation does not override this block",
                            context.hedger.id, context.surface.id
                        ),
                        policy_node_id: None,
                        details,
                    });
                }
            }
        }

        None
    }

    /// Check MNPI attestation requirements
    fn check_mnpi_attestation(
        &self,
        context: &ComplianceContext,
    ) -> Option<AttestationRequirement> {
        let config = &self.policy.mnpi_config;

        // Check if MNPI attestation is required
        let needs_attestation = config.require_pre_order_attestation
            && (config
                .covered_roles
                .iter()
                .any(|r| context.hedger.roles.contains(r))
                || config.enhanced_surfaces.contains(&context.surface.id));

        if needs_attestation {
            return Some(AttestationRequirement {
                attestation_type: "MNPI_ATTESTATION".to_string(),
                description: "You must attest that you are not in possession of material non-public information relating to this surface".to_string(),
                expires_at: Some(Utc::now() + chrono::Duration::hours(config.attestation_validity_hours as i64)),
            });
        }

        None
    }

    /// Add non-blocking warnings
    fn add_warnings(&self, result: &mut ComplianceResult, context: &ComplianceContext) {
        // Warn about approaching position limits
        let (adjusted_max, _) = self.adjusted_limits(context);
        let limit = u128::from(adjusted_max);
        let position = context.resulting_position().unsigned_abs();
        if limit > 0 && position * 100 > limit * 80 {
            result.warnings.push(ComplianceWarning {
                warning_type: "POSITION_LIMIT_WARNING".to_string(),
                message: format!(
                    "Position approaching limit ({}% utilized)",
                    position * 100 / limit
                ),
                details: HashMap::new(),
            });
        }

        // A pre-event freeze cannot be checked without an event time
        if context.surface.event_times.is_empty() {
            for (node, rule) in self.policy.time_rules() {
                if let TimeRuleType::PreEventFreeze { hours_before } = rule.rule_type {
                    result.warnings.push(ComplianceWarning {
                        warning_type: "PRE_EVENT_FREEZE_UNCHECKED".to_string(),
                        message: format!(
                            "Pre-event freeze rule '{}' ({hours_before}h) was not checked: no scheduled event time is known for surface '{}'",
                            node.id, context.surface.id
                        ),
                        details: {
                            let mut d = HashMap::new();
                            d.insert("policy_node_id".to_string(), node.id.clone());
                            d.insert("surface_id".to_string(), context.surface.id.clone());
                            d
                        },
                    });
                }
            }
        }

        // Add jurisdiction-specific disclosures
        if let Some(jurisdiction) = self.policy.get_jurisdiction(&context.hedger.jurisdiction) {
            for disclosure in &jurisdiction.required_disclosures {
                result.warnings.push(ComplianceWarning {
                    warning_type: "REQUIRED_DISCLOSURE".to_string(),
                    message: format!("Required disclosure: {}", disclosure),
                    details: {
                        let mut d = HashMap::new();
                        d.insert("disclosure_type".to_string(), disclosure.clone());
                        d
                    },
                });
            }
        }
    }

    /// Quick check for taxonomy only
    pub fn check_taxonomy_only(&self, taxonomy: &str) -> bool {
        !self.policy.is_taxonomy_blocked(taxonomy)
    }

    /// Quick check for jurisdiction only
    pub fn check_jurisdiction_only(&self, jurisdiction: &str, is_retail: bool) -> bool {
        match self.policy.get_jurisdiction(jurisdiction) {
            Some(policy) => {
                if is_retail {
                    policy.retail_allowed
                } else {
                    policy.institutional_allowed
                }
            }
            None => false, // Unknown jurisdictions are blocked
        }
    }
}

fn rfc3339(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// Evaluate one time rule at the order's `order_time`. A malformed rule
/// (see [`TimeRuleType::validate`]) blocks the order: the check fails closed.
fn evaluate_time_rule(
    node: &PolicyNode,
    rule: &TimeRule,
    context: &ComplianceContext,
) -> Option<ComplianceViolation> {
    let order_time = context.order.order_time;
    let violation = |violation_type, severity, description: String, extra: &[(&str, String)]| {
        let mut details = HashMap::new();
        details.insert("order_time".to_string(), rfc3339(order_time));
        for (key, value) in extra {
            details.insert(key.to_string(), value.clone());
        }
        Some(ComplianceViolation {
            violation_type,
            severity,
            description,
            policy_node_id: Some(node.id.clone()),
            details,
        })
    };

    if let Err(problem) = rule.rule_type.validate() {
        let violation_type = match rule.rule_type {
            TimeRuleType::TradingHours { .. } => ViolationType::TradingHoursViolation,
            TimeRuleType::BlackoutPeriod { .. } | TimeRuleType::PreEventFreeze { .. } => {
                ViolationType::BlackoutPeriod
            }
        };
        warn!(policy_node_id = %node.id, problem = %problem, "Malformed time rule");
        return violation(
            violation_type,
            ViolationSeverity::Critical,
            format!(
                "Time rule '{}' is malformed ({problem}); orders are blocked until it is fixed",
                node.id
            ),
            &[("malformed", problem)],
        );
    }

    match &rule.rule_type {
        TimeRuleType::TradingHours {
            start_hour,
            end_hour,
            timezone,
        } => {
            // `validate` has already parsed the time zone.
            let tz = parse_timezone(timezone).ok()?;
            let local = order_time.with_timezone(&tz);
            let hour = local.hour();
            let (start, end) = (u32::from(*start_hour), u32::from(*end_hour));
            let open = if start < end {
                start <= hour && hour < end
            } else {
                // Overnight window, e.g. 22..6
                hour >= start || hour < end
            };
            if open {
                return None;
            }
            violation(
                ViolationType::TradingHoursViolation,
                ViolationSeverity::Error,
                format!(
                    "Order time {} ({}) is outside trading hours {start:02}:00-{end:02}:00 {timezone}",
                    rfc3339(order_time),
                    local.format("%H:%M %Z"),
                ),
                &[
                    ("start_hour", start.to_string()),
                    ("end_hour", end.to_string()),
                    ("timezone", timezone.clone()),
                ],
            )
        }
        TimeRuleType::BlackoutPeriod { start, end, reason } => {
            if !(*start <= order_time && order_time < *end) {
                return None;
            }
            violation(
                ViolationType::BlackoutPeriod,
                ViolationSeverity::Error,
                format!(
                    "Order time {} is in the blackout period {} to {}: {reason}",
                    rfc3339(order_time),
                    rfc3339(*start),
                    rfc3339(*end),
                ),
                &[
                    ("blackout_start", rfc3339(*start)),
                    ("blackout_end", rfc3339(*end)),
                    ("reason", reason.clone()),
                ],
            )
        }
        TimeRuleType::PreEventFreeze { hours_before } => {
            let window = Duration::hours(i64::from(*hours_before));
            // The freeze covers [event - hours_before, event). A start before
            // the earliest representable time covers everything up to the event.
            let event = context
                .surface
                .event_times
                .iter()
                .copied()
                .filter(|event| {
                    order_time < *event
                        && event
                            .checked_sub_signed(window)
                            .is_none_or(|freeze_start| freeze_start <= order_time)
                })
                .min()?;
            violation(
                ViolationType::BlackoutPeriod,
                ViolationSeverity::Error,
                format!(
                    "Order time {} is within {hours_before}h before the event scheduled at {} on surface '{}'; new orders are frozen",
                    rfc3339(order_time),
                    rfc3339(event),
                    context.surface.id,
                ),
                &[
                    ("rule", "PreEventFreeze".to_string()),
                    ("hours_before", hours_before.to_string()),
                    ("event_time", rfc3339(event)),
                ],
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(time: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(time)
            .unwrap()
            .with_timezone(&Utc)
    }

    fn checker_with_rules(rules: Vec<(&str, u32, TimeRuleType)>) -> ComplianceChecker {
        let mut policy = PolicyGraph::new();
        for (id, priority, rule_type) in rules {
            policy.add_node(PolicyNode {
                id: id.to_string(),
                name: id.to_string(),
                description: String::new(),
                node_type: PolicyNodeType::TimeRule(TimeRule { rule_type }),
                enabled: true,
                priority,
                created_at: at("2026-01-01T00:00:00Z"),
            });
        }
        ComplianceChecker::new(policy)
    }

    fn check_at(checker: &ComplianceChecker, time: &str) -> ComplianceResult {
        let mut context = create_test_context();
        context.order.order_time = at(time);
        checker.check(&context)
    }

    fn assert_rejected(result: &ComplianceResult, expected: ViolationType, node: &str) {
        assert!(!result.approved, "expected rejection, got {result:?}");
        assert_eq!(result.violations.len(), 1);
        let violation = &result.violations[0];
        assert_eq!(violation.violation_type, expected);
        assert_eq!(violation.policy_node_id.as_deref(), Some(node));
        match &result.decision {
            ComplianceDecision::Rejected { reason } => assert_eq!(reason, &violation.description),
            other => panic!("expected Rejected, got {other:?}"),
        }
    }

    fn blackout() -> TimeRuleType {
        TimeRuleType::BlackoutPeriod {
            start: at("2027-01-13T13:00:00Z"),
            end: at("2027-01-13T14:00:00Z"),
            reason: "CPI release".to_string(),
        }
    }

    #[test]
    fn blackout_rejects_inside_half_open_window() {
        let checker = checker_with_rules(vec![("blackout", 10, blackout())]);
        for (time, blocked) in [
            ("2027-01-13T12:59:59Z", false),
            ("2027-01-13T13:00:00Z", true), // start is included
            ("2027-01-13T13:30:00Z", true),
            ("2027-01-13T13:59:59Z", true),
            ("2027-01-13T14:00:00Z", false), // end is excluded
            ("2027-01-14T13:30:00Z", false),
        ] {
            let result = check_at(&checker, time);
            if blocked {
                assert_rejected(&result, ViolationType::BlackoutPeriod, "blackout");
                let violation = &result.violations[0];
                assert!(violation.description.contains("CPI release"));
                assert_eq!(violation.details["reason"], "CPI release");
                assert_eq!(violation.details["order_time"], time);
            } else {
                assert!(result.approved, "{time} should be approved: {result:?}");
            }
        }
    }

    #[test]
    fn pre_event_freeze_rejects_within_hours_before_event() {
        let checker = checker_with_rules(vec![(
            "freeze",
            10,
            TimeRuleType::PreEventFreeze { hours_before: 24 },
        )]);
        for (time, blocked) in [
            ("2027-01-12T13:29:59Z", false),
            ("2027-01-12T13:30:00Z", true), // exactly hours_before before the event
            ("2027-01-13T09:00:00Z", true),
            ("2027-01-13T13:29:59Z", true),
            ("2027-01-13T13:30:00Z", false), // the event itself: the freeze has ended
            ("2027-01-14T09:00:00Z", false),
        ] {
            let mut context = create_test_context();
            context.order.order_time = at(time);
            context.surface.event_times = vec![at("2027-01-13T13:30:00Z")];
            let result = checker.check(&context);
            if blocked {
                assert_rejected(&result, ViolationType::BlackoutPeriod, "freeze");
                let details = &result.violations[0].details;
                assert_eq!(details["rule"], "PreEventFreeze");
                assert_eq!(details["event_time"], "2027-01-13T13:30:00Z");
                assert_eq!(details["hours_before"], "24");
            } else {
                assert!(result.approved, "{time} should be approved: {result:?}");
                assert!(!result
                    .warnings
                    .iter()
                    .any(|w| w.warning_type == "PRE_EVENT_FREEZE_UNCHECKED"));
            }
        }
    }

    #[test]
    fn pre_event_freeze_checks_every_event_affecting_the_asset() {
        let checker = checker_with_rules(vec![(
            "freeze",
            10,
            TimeRuleType::PreEventFreeze { hours_before: 2 },
        )]);
        let mut context = create_test_context();
        context.order.order_time = at("2027-01-27T18:00:00Z");
        // The surface's own event is weeks away, but another event on the
        // same asset is one hour off.
        context.surface.event_times = vec![at("2027-03-15T21:00:00Z"), at("2027-01-27T19:00:00Z")];
        let result = checker.check(&context);
        assert_rejected(&result, ViolationType::BlackoutPeriod, "freeze");
        assert_eq!(
            result.violations[0].details["event_time"],
            "2027-01-27T19:00:00Z"
        );
    }

    #[test]
    fn pre_event_freeze_without_event_time_warns() {
        let checker = checker_with_rules(vec![(
            "freeze",
            10,
            TimeRuleType::PreEventFreeze { hours_before: 24 },
        )]);
        let result = check_at(&checker, "2027-01-13T12:00:00Z");
        assert!(result.approved);
        let warning = result
            .warnings
            .iter()
            .find(|w| w.warning_type == "PRE_EVENT_FREEZE_UNCHECKED")
            .expect("unchecked freeze warning");
        assert_eq!(warning.details["policy_node_id"], "freeze");
    }

    #[test]
    fn pre_event_freeze_of_zero_hours_freezes_nothing() {
        let checker = checker_with_rules(vec![(
            "freeze",
            10,
            TimeRuleType::PreEventFreeze { hours_before: 0 },
        )]);
        let mut context = create_test_context();
        context.surface.event_times = vec![at("2027-01-13T13:30:00Z")];
        for time in ["2027-01-13T13:29:59Z", "2027-01-13T13:30:00Z"] {
            context.order.order_time = at(time);
            assert!(checker.check(&context).approved, "{time}");
        }
    }

    #[test]
    fn trading_hours_in_utc() {
        let checker = checker_with_rules(vec![(
            "hours",
            10,
            TimeRuleType::TradingHours {
                start_hour: 9,
                end_hour: 17,
                timezone: "UTC".to_string(),
            },
        )]);
        for (time, open) in [
            ("2027-01-13T08:59:59Z", false),
            ("2027-01-13T09:00:00Z", true), // opening hour included
            ("2027-01-13T12:00:00Z", true),
            ("2027-01-13T16:59:59Z", true),
            ("2027-01-13T17:00:00Z", false), // closing hour excluded
            ("2027-01-13T23:00:00Z", false),
        ] {
            let result = check_at(&checker, time);
            if open {
                assert!(result.approved, "{time} should be open: {result:?}");
            } else {
                assert_rejected(&result, ViolationType::TradingHoursViolation, "hours");
                assert_eq!(result.violations[0].details["timezone"], "UTC");
            }
        }
    }

    #[test]
    fn trading_hours_use_the_rule_time_zone_including_dst() {
        let checker = checker_with_rules(vec![(
            "nyse",
            10,
            TimeRuleType::TradingHours {
                start_hour: 9,
                end_hour: 16,
                timezone: "America/New_York".to_string(),
            },
        )]);
        for (time, open) in [
            // Winter, UTC-5: 09:00 local is 14:00Z
            ("2027-01-13T13:59:59Z", false),
            ("2027-01-13T14:00:00Z", true),
            ("2027-01-13T20:59:59Z", true),
            ("2027-01-13T21:00:00Z", false),
            // Summer, UTC-4: 09:00 local is 13:00Z
            ("2027-07-14T13:00:00Z", true),
            ("2027-07-14T20:00:00Z", false),
        ] {
            let result = check_at(&checker, time);
            assert_eq!(result.approved, open, "{time}: {result:?}");
            if !open {
                assert_eq!(
                    result.violations[0].violation_type,
                    ViolationType::TradingHoursViolation
                );
            }
        }
    }

    #[test]
    fn trading_hours_window_can_wrap_past_midnight() {
        let checker = checker_with_rules(vec![(
            "overnight",
            10,
            TimeRuleType::TradingHours {
                start_hour: 22,
                end_hour: 6,
                timezone: "UTC".to_string(),
            },
        )]);
        for (time, open) in [
            ("2027-01-13T21:59:59Z", false),
            ("2027-01-13T22:00:00Z", true),
            ("2027-01-14T00:30:00Z", true),
            ("2027-01-14T05:59:59Z", true),
            ("2027-01-14T06:00:00Z", false),
            ("2027-01-14T12:00:00Z", false),
        ] {
            assert_eq!(check_at(&checker, time).approved, open, "{time}");
        }

        let all_day = checker_with_rules(vec![(
            "all-day",
            10,
            TimeRuleType::TradingHours {
                start_hour: 0,
                end_hour: 24,
                timezone: "UTC".to_string(),
            },
        )]);
        for time in ["2027-01-13T00:00:00Z", "2027-01-13T23:59:59Z"] {
            assert!(check_at(&all_day, time).approved, "{time}");
        }
    }

    #[test]
    fn malformed_time_rules_fail_closed() {
        let utc = |start_hour, end_hour, timezone: &str| TimeRuleType::TradingHours {
            start_hour,
            end_hour,
            timezone: timezone.to_string(),
        };
        for (rule, expected) in [
            (
                utc(9, 17, "Mars/Olympus"),
                ViolationType::TradingHoursViolation,
            ),
            (utc(24, 6, "UTC"), ViolationType::TradingHoursViolation),
            (utc(9, 25, "UTC"), ViolationType::TradingHoursViolation),
            (utc(9, 9, "UTC"), ViolationType::TradingHoursViolation),
            (
                TimeRuleType::BlackoutPeriod {
                    start: at("2027-01-13T14:00:00Z"),
                    end: at("2027-01-13T13:00:00Z"),
                    reason: "reversed".to_string(),
                },
                ViolationType::BlackoutPeriod,
            ),
        ] {
            let checker = checker_with_rules(vec![("bad", 10, rule)]);
            let result = check_at(&checker, "2027-01-13T12:00:00Z");
            assert_rejected(&result, expected, "bad");
            let violation = &result.violations[0];
            assert_eq!(violation.severity, ViolationSeverity::Critical);
            assert!(violation.description.contains("malformed"));
            assert!(violation.details.contains_key("malformed"));
        }
    }

    #[test]
    fn disabled_time_rules_are_skipped() {
        let mut policy = PolicyGraph::new();
        policy.add_node(PolicyNode {
            id: "blackout".to_string(),
            name: "blackout".to_string(),
            description: String::new(),
            node_type: PolicyNodeType::TimeRule(TimeRule {
                rule_type: blackout(),
            }),
            enabled: false,
            priority: 10,
            created_at: at("2026-01-01T00:00:00Z"),
        });
        let checker = ComplianceChecker::new(policy);
        assert!(check_at(&checker, "2027-01-13T13:30:00Z").approved);
    }

    #[test]
    fn time_rules_are_evaluated_in_priority_order() {
        let hours = TimeRuleType::TradingHours {
            start_hour: 15,
            end_hour: 16,
            timezone: "UTC".to_string(),
        };
        let checker =
            checker_with_rules(vec![("a-hours", 20, hours), ("z-blackout", 5, blackout())]);
        let result = check_at(&checker, "2027-01-13T13:30:00Z");
        assert_rejected(&result, ViolationType::BlackoutPeriod, "z-blackout");
    }

    #[test]
    fn time_rules_do_not_read_the_system_clock() {
        // A blackout years in the past still applies to an order dated in it.
        let checker = checker_with_rules(vec![(
            "past",
            10,
            TimeRuleType::BlackoutPeriod {
                start: at("2001-01-01T00:00:00Z"),
                end: at("2001-01-02T00:00:00Z"),
                reason: "historic".to_string(),
            },
        )]);
        let result = check_at(&checker, "2001-01-01T12:00:00Z");
        assert_rejected(&result, ViolationType::BlackoutPeriod, "past");
    }

    fn create_test_context() -> ComplianceContext {
        ComplianceContext {
            hedger: HedgerInfo {
                id: "hedger-1".to_string(),
                tier: HedgerTier::Tier1,
                jurisdiction: "US".to_string(),
                roles: vec!["trader".to_string()],
                affiliations: vec![],
                is_retail: false,
                compliance_status: ComplianceStatus::Approved,
            },
            surface: SurfaceInfo {
                id: "FDA-APPROVAL-2024".to_string(),
                taxonomy: "regulatory".to_string(),
                surface_type: "MacroPrint".to_string(),
                is_eqc_approved: true,
                event_times: vec![],
            },
            order: OrderInfo {
                id: "order-1".to_string(),
                side: OrderSide::Buy,
                quantity: 100,
                price: Some(5000),
                notional_value: 50000.0,
                order_time: at("2027-01-13T12:00:00Z"),
            },
            existing_positions: HashMap::new(),
            attestations: vec![],
        }
    }

    #[test]
    fn restricted_party_is_blocked_even_with_valid_attestation() {
        let mut policy = PolicyGraph::new();
        policy.mnpi_config.restricted_parties.insert(
            "FDA-APPROVAL-2024".to_string(),
            vec![
                RestrictedParty {
                    hedger_id: Some("insider-hedger".to_string()),
                    affiliation: None,
                    reason: Some("Company insider".to_string()),
                },
                RestrictedParty {
                    hedger_id: None,
                    affiliation: Some("Acme Pharma".to_string()),
                    reason: Some("Issuer employee".to_string()),
                },
                RestrictedParty {
                    hedger_id: Some("   ".to_string()),
                    affiliation: Some("".to_string()),
                    reason: None,
                },
            ],
        );
        policy.mnpi_config.restricted_parties.insert(
            "regulatory".to_string(),
            vec![RestrictedParty {
                hedger_id: None,
                affiliation: Some("FDA".to_string()),
                reason: Some("Resolving agency staff".to_string()),
            }],
        );
        let checker = ComplianceChecker::new(policy);
        let valid_attestation = |hedger_id: &str| {
            vec![Attestation {
                attestation_type: "MNPI_ATTESTATION".to_string(),
                attested_at: Utc::now(),
                expires_at: Utc::now() + Duration::hours(12),
                hedger_id: hedger_id.to_string(),
            }]
        };

        // Match by hedger_id on surface id
        let mut by_id = create_test_context();
        by_id.hedger.id = "insider-hedger".to_string();
        by_id.hedger.roles = vec!["executive".to_string()];
        by_id.attestations = valid_attestation("insider-hedger");
        let res = checker.check(&by_id);
        assert!(!res.approved);
        assert_eq!(res.violations.len(), 1);
        assert_eq!(
            res.violations[0].violation_type,
            ViolationType::MNPIViolation
        );
        assert_eq!(res.violations[0].severity, ViolationSeverity::Critical);
        assert_eq!(
            res.violations[0].details["matched_rule"],
            "FDA-APPROVAL-2024"
        );
        assert_eq!(res.violations[0].details["reason"], "Company insider");
        assert!(matches!(res.decision, ComplianceDecision::Rejected { .. }));

        // Match by affiliation on surface id (case-insensitive)
        let mut by_aff = create_test_context();
        by_aff.hedger.affiliations = vec!["acme pharma".to_string()];
        by_aff.attestations = valid_attestation(&by_aff.hedger.id);
        let res = checker.check(&by_aff);
        assert!(!res.approved);
        assert_eq!(
            res.violations[0].violation_type,
            ViolationType::MNPIViolation
        );
        assert_eq!(res.violations[0].details["reason"], "Issuer employee");

        // Match by affiliation on taxonomy
        let mut by_tax = create_test_context();
        by_tax.surface.id = "OTHER-REG-SURFACE".to_string();
        by_tax.hedger.affiliations = vec!["fda".to_string()];
        by_tax.attestations = valid_attestation(&by_tax.hedger.id);
        let res = checker.check(&by_tax);
        assert!(!res.approved);
        assert_eq!(
            res.violations[0].violation_type,
            ViolationType::MNPIViolation
        );
        assert_eq!(res.violations[0].details["matched_rule"], "regulatory");

        // Unrestricted hedger in covered role still gets attestation requirement
        let mut unrestricted = create_test_context();
        unrestricted.hedger.roles = vec!["executive".to_string()];
        unrestricted.hedger.affiliations = vec!["Unrelated Corp".to_string()];
        let res = checker.check(&unrestricted);
        assert!(!res.approved);
        assert!(matches!(
            res.decision,
            ComplianceDecision::RequiresAttestation
        ));
        unrestricted.attestations = valid_attestation(&unrestricted.hedger.id);
        assert!(checker.check(&unrestricted).approved);
    }

    #[test]
    fn test_approved_order() {
        let checker = ComplianceChecker::with_default_policy();
        let context = create_test_context();

        let result = checker.check(&context);

        assert!(result.approved);
        assert!(result.violations.is_empty());
    }

    #[test]
    fn test_taxonomy_block() {
        let checker = ComplianceChecker::with_default_policy();
        let mut context = create_test_context();
        context.surface.taxonomy = "sports".to_string();

        let result = checker.check(&context);

        assert!(!result.approved);
        assert_eq!(result.violations.len(), 1);
        assert_eq!(
            result.violations[0].violation_type,
            ViolationType::TaxonomyBlock
        );
    }

    #[test]
    fn default_policy_blocks_17_cfr_40_11_categories() {
        // Regression for #29: terrorism and war were approved under the
        // default policy (no config file).
        let checker = ComplianceChecker::with_default_policy();
        for taxonomy in ["terrorism", "War", "assassination", "gaming"] {
            let mut context = create_test_context();
            context.surface.taxonomy = taxonomy.to_string();
            let result = checker.check(&context);
            assert!(!result.approved, "{taxonomy} should be blocked");
            assert_eq!(
                result.violations[0].violation_type,
                ViolationType::TaxonomyBlock,
                "{taxonomy}"
            );
        }
    }

    #[test]
    fn test_retail_block() {
        let checker = ComplianceChecker::with_default_policy();
        let mut context = create_test_context();
        context.hedger.is_retail = true;

        let result = checker.check(&context);

        assert!(!result.approved);
        assert_eq!(
            result.violations[0].violation_type,
            ViolationType::RetailBlock
        );
    }

    #[test]
    fn test_tier3_block() {
        let checker = ComplianceChecker::with_default_policy();
        let mut context = create_test_context();
        context.hedger.tier = HedgerTier::Tier3;

        let result = checker.check(&context);

        assert!(!result.approved);
        assert_eq!(
            result.violations[0].violation_type,
            ViolationType::InsufficientTier
        );
    }

    #[test]
    fn test_surface_not_approved() {
        let checker = ComplianceChecker::with_default_policy();
        let mut context = create_test_context();
        context.surface.is_eqc_approved = false;

        let result = checker.check(&context);

        assert!(!result.approved);
        assert_eq!(
            result.violations[0].violation_type,
            ViolationType::SurfaceNotApproved
        );
    }

    #[test]
    fn test_position_limit() {
        let checker = ComplianceChecker::with_default_policy();
        let mut context = create_test_context();
        context.order.quantity = 15000; // Exceeds 10000 limit

        let result = checker.check(&context);

        assert!(!result.approved);
        assert_eq!(
            result.violations[0].violation_type,
            ViolationType::PositionLimitExceeded
        );
    }

    #[test]
    fn test_position_limit_accounts_for_side() {
        let checker = ComplianceChecker::with_default_policy();
        for (existing, side, quantity, expected) in [
            (9_000, OrderSide::Sell, 2_000, 7_000),
            (9_000, OrderSide::Buy, 2_000, 11_000),
            (-9_000, OrderSide::Buy, 2_000, -7_000),
            (-9_000, OrderSide::Sell, 2_000, -11_000),
            (3_000, OrderSide::Sell, 15_000, -12_000),
        ] {
            let mut context = create_test_context();
            context
                .existing_positions
                .insert(context.surface.id.clone(), existing);
            context.order.side = side;
            context.order.quantity = quantity;

            let result = checker.check(&context);
            assert_eq!(result.approved, i64::abs(expected) <= 10_000);
            if result.approved {
                assert!(!result
                    .warnings
                    .iter()
                    .any(|w| w.warning_type == "POSITION_LIMIT_WARNING"));
            } else {
                let violation = &result.violations[0];
                assert_eq!(
                    violation.violation_type,
                    ViolationType::PositionLimitExceeded
                );
                assert!(violation.description.contains(&expected.to_string()));
            }
        }
    }

    #[test]
    fn test_position_limit_already_over_limit() {
        let checker = ComplianceChecker::with_default_policy();
        for (side, quantity, approved) in [
            (OrderSide::Sell, 1_000, true),
            (OrderSide::Buy, 1_000, false),
            (OrderSide::Buy, 0, false),
            (OrderSide::Sell, 24_000, false),
        ] {
            let mut context = create_test_context();
            context
                .existing_positions
                .insert(context.surface.id.clone(), 12_000);
            context.order.side = side;
            context.order.quantity = quantity;

            let result = checker.check(&context);
            assert_eq!(result.approved, approved);
            if approved {
                assert!(result.violations.is_empty());
                assert!(result.warnings.iter().any(|w| {
                    w.warning_type == "POSITION_LIMIT_WARNING" && w.message.contains("110%")
                }));
            } else {
                assert_eq!(
                    result.violations[0].violation_type,
                    ViolationType::PositionLimitExceeded
                );
            }
        }
    }

    #[test]
    fn test_position_limit_warning_by_jurisdiction() {
        let checker = ComplianceChecker::with_default_policy();
        for (jurisdiction, quantity, percentage) in [
            ("GB", 4_100, Some("82%")),
            ("GB", 3_900, None),
            ("US", 8_100, Some("81%")),
        ] {
            let mut context = create_test_context();
            context.hedger.jurisdiction = jurisdiction.to_string();
            context.order.quantity = quantity;

            let result = checker.check(&context);
            assert!(result.approved);
            let warning = result
                .warnings
                .iter()
                .find(|w| w.warning_type == "POSITION_LIMIT_WARNING");
            match percentage {
                Some(value) => assert!(warning.unwrap().message.contains(value)),
                None => assert!(warning.is_none()),
            }
        }
    }

    #[test]
    fn test_mnpi_attestation_required() {
        let checker = ComplianceChecker::with_default_policy();
        let mut context = create_test_context();
        context.hedger.roles = vec!["executive".to_string()];

        let result = checker.check(&context);

        // Should require attestation
        assert!(!result.approved);
        assert!(!result.required_attestations.is_empty());
        assert_eq!(
            result.required_attestations[0].attestation_type,
            "MNPI_ATTESTATION"
        );
    }

    #[test]
    fn test_mnpi_with_valid_attestation() {
        let checker = ComplianceChecker::with_default_policy();
        let mut context = create_test_context();
        context.hedger.roles = vec!["executive".to_string()];
        context.attestations.push(Attestation {
            attestation_type: "MNPI_ATTESTATION".to_string(),
            attested_at: Utc::now(),
            expires_at: Utc::now() + chrono::Duration::hours(24),
            hedger_id: "hedger-1".to_string(),
        });

        let result = checker.check(&context);

        assert!(result.approved);
    }

    #[test]
    fn test_uk_jurisdiction() {
        let checker = ComplianceChecker::with_default_policy();
        let mut context = create_test_context();
        context.hedger.jurisdiction = "GB".to_string();

        let result = checker.check(&context);

        // Should be approved (institutional) but with disclosures
        assert!(result.approved);
        assert!(result
            .warnings
            .iter()
            .any(|w| w.warning_type == "REQUIRED_DISCLOSURE"));
    }

    #[test]
    fn test_quick_taxonomy_check() {
        let checker = ComplianceChecker::with_default_policy();

        assert!(checker.check_taxonomy_only("regulatory"));
        assert!(checker.check_taxonomy_only("macro"));
        assert!(!checker.check_taxonomy_only("sports"));
        assert!(!checker.check_taxonomy_only("entertainment"));
    }

    #[test]
    fn test_quick_jurisdiction_check() {
        let checker = ComplianceChecker::with_default_policy();

        // US institutional - allowed
        assert!(checker.check_jurisdiction_only("US", false));

        // US retail - blocked
        assert!(!checker.check_jurisdiction_only("US", true));

        // Unknown jurisdiction - blocked for retail and institutional
        assert!(!checker.check_jurisdiction_only("XX", false));
        assert!(!checker.check_jurisdiction_only("XX", true));
    }

    #[test]
    fn test_unknown_jurisdiction_blocked() {
        let checker = ComplianceChecker::with_default_policy();
        for is_retail in [false, true] {
            let mut context = create_test_context();
            context.hedger.jurisdiction = "XX".to_string();
            context.hedger.is_retail = is_retail;

            let result = checker.check(&context);

            assert!(!result.approved);
            assert_eq!(result.violations.len(), 1);
            let violation = &result.violations[0];
            assert_eq!(violation.violation_type, ViolationType::UnknownJurisdiction);
            assert!(violation.description.contains("'XX'"));
            match &result.decision {
                ComplianceDecision::Rejected { reason } => assert!(reason.contains("'XX'")),
                other => panic!("expected Rejected, got {other:?}"),
            }
        }
    }

    #[test]
    fn test_non_approved_hedger_blocked() {
        let checker = ComplianceChecker::with_default_policy();
        for (status, name) in [
            (ComplianceStatus::Pending, "Pending"),
            (ComplianceStatus::Suspended, "Suspended"),
            (ComplianceStatus::Rejected, "Rejected"),
        ] {
            let mut context = create_test_context();
            context.hedger.compliance_status = status;

            let result = checker.check(&context);

            assert!(!result.approved);
            assert_eq!(result.violations.len(), 1);
            let violation = &result.violations[0];
            assert_eq!(violation.violation_type, ViolationType::HedgerNotApproved);
            assert!(violation.description.contains(name));
            assert_eq!(violation.details["compliance_status"], name);
            match &result.decision {
                ComplianceDecision::Rejected { reason } => assert!(reason.contains(name)),
                other => panic!("expected Rejected, got {other:?}"),
            }
        }
    }

    #[test]
    fn test_non_approved_hedger_blocked_before_other_checks() {
        // A suspended hedger is reported as suspended even when the order
        // would also fail a later check.
        let checker = ComplianceChecker::with_default_policy();
        let mut context = create_test_context();
        context.hedger.compliance_status = ComplianceStatus::Suspended;
        context.hedger.jurisdiction = "XX".to_string();
        context.surface.taxonomy = "sports".to_string();

        let result = checker.check(&context);

        assert!(!result.approved);
        assert_eq!(result.violations.len(), 1);
        assert_eq!(
            result.violations[0].violation_type,
            ViolationType::HedgerNotApproved
        );
    }

    #[test]
    fn test_approved_hedger_in_known_jurisdiction_unchanged() {
        let checker = ComplianceChecker::with_default_policy();
        for jurisdiction in ["US", "GB"] {
            let mut context = create_test_context();
            context.hedger.jurisdiction = jurisdiction.to_string();

            let result = checker.check(&context);

            assert!(result.approved, "{jurisdiction} should be approved");
            assert!(result.violations.is_empty());
        }
    }
}
