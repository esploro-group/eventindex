use crate::policy::*;
use chrono::{DateTime, Utc};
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
}

/// Order information for compliance checks
#[derive(Debug, Clone)]
pub struct OrderInfo {
    pub id: String,
    pub side: OrderSide,
    pub quantity: u64,
    pub price: Option<u64>,
    pub notional_value: f64,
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

        // 7. Check position limits
        if let Some(violation) = self.check_position_limits(context) {
            result.violations.push(violation);
            result.approved = false;
            result.decision = ComplianceDecision::Rejected {
                reason: "Position limit exceeded".to_string(),
            };
            return result;
        }

        // 8. Check MNPI attestation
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

        // 9. Add any warnings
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

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_context() -> ComplianceContext {
        ComplianceContext {
            hedger: HedgerInfo {
                id: "hedger-1".to_string(),
                tier: HedgerTier::Tier1,
                jurisdiction: "US".to_string(),
                roles: vec!["trader".to_string()],
                is_retail: false,
                compliance_status: ComplianceStatus::Approved,
            },
            surface: SurfaceInfo {
                id: "FDA-APPROVAL-2024".to_string(),
                taxonomy: "regulatory".to_string(),
                surface_type: "MacroPrint".to_string(),
                is_eqc_approved: true,
            },
            order: OrderInfo {
                id: "order-1".to_string(),
                side: OrderSide::Buy,
                quantity: 100,
                price: Some(5000),
                notional_value: 50000.0,
            },
            existing_positions: HashMap::new(),
            attestations: vec![],
        }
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
