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

        // 1. Check taxonomy blocks (highest priority)
        if let Some(violation) = self.check_taxonomy(&context.surface) {
            result.violations.push(violation);
            result.approved = false;
            result.decision = ComplianceDecision::Rejected {
                reason: "Surface taxonomy is blocked".to_string(),
            };
            return result;
        }

        // 2. Check jurisdiction rules
        if let Some(violation) = self.check_jurisdiction(&context.hedger) {
            result.violations.push(violation);
            result.approved = false;
            result.decision = ComplianceDecision::Rejected {
                reason: "Order blocked by jurisdiction rules".to_string(),
            };
            return result;
        }

        // 3. Check retail restrictions
        if let Some(violation) = self.check_retail_restrictions(&context.hedger) {
            result.violations.push(violation);
            result.approved = false;
            result.decision = ComplianceDecision::Rejected {
                reason: "Retail trading not permitted".to_string(),
            };
            return result;
        }

        // 4. Check hedger tier
        if let Some(violation) = self.check_hedger_tier(&context.hedger) {
            result.violations.push(violation);
            result.approved = false;
            result.decision = ComplianceDecision::Rejected {
                reason: "Insufficient hedger tier".to_string(),
            };
            return result;
        }

        // 5. Check surface approval (EQC)
        if let Some(violation) = self.check_surface_approval(&context.surface) {
            result.violations.push(violation);
            result.approved = false;
            result.decision = ComplianceDecision::Rejected {
                reason: "Surface not EQC approved".to_string(),
            };
            return result;
        }

        // 6. Check position limits
        if let Some(violation) = self.check_position_limits(context) {
            result.violations.push(violation);
            result.approved = false;
            result.decision = ComplianceDecision::Rejected {
                reason: "Position limit exceeded".to_string(),
            };
            return result;
        }

        // 7. Check MNPI attestation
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

        // 8. Add any warnings
        self.add_warnings(&mut result, context);

        info!(
            hedger_id = %context.hedger.id,
            surface_id = %context.surface.id,
            approved = result.approved,
            "Compliance check completed"
        );

        result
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
        let jurisdiction = self.policy.get_jurisdiction(&hedger.jurisdiction)?;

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

    /// Check position limits
    fn check_position_limits(&self, context: &ComplianceContext) -> Option<ComplianceViolation> {
        let limits = &self.policy.position_limits;

        // Get jurisdiction multiplier
        let multiplier = self
            .policy
            .get_jurisdiction(&context.hedger.jurisdiction)
            .map(|j| j.max_position_multiplier)
            .unwrap_or(1.0);

        let adjusted_max = (limits.max_position_per_surface as f64 * multiplier) as u64;

        // Get current position
        let current_position = context
            .existing_positions
            .get(&context.surface.id)
            .copied()
            .unwrap_or(0)
            .unsigned_abs();

        // Calculate new position
        let new_quantity = context.order.quantity;
        let potential_position = current_position + new_quantity;

        if potential_position > adjusted_max {
            return Some(ComplianceViolation {
                violation_type: ViolationType::PositionLimitExceeded,
                severity: ViolationSeverity::Error,
                description: format!(
                    "Order would exceed position limit ({} + {} = {} > {})",
                    current_position, new_quantity, potential_position, adjusted_max
                ),
                policy_node_id: None,
                details: {
                    let mut d = HashMap::new();
                    d.insert("current_position".to_string(), current_position.to_string());
                    d.insert("order_quantity".to_string(), new_quantity.to_string());
                    d.insert("max_position".to_string(), adjusted_max.to_string());
                    d
                },
            });
        }

        // Check notional limits
        if context.order.notional_value > limits.max_notional_exposure * multiplier {
            return Some(ComplianceViolation {
                violation_type: ViolationType::PositionLimitExceeded,
                severity: ViolationSeverity::Error,
                description: format!(
                    "Order notional value (${:.2}) exceeds limit (${:.2})",
                    context.order.notional_value,
                    limits.max_notional_exposure * multiplier
                ),
                policy_node_id: None,
                details: {
                    let mut d = HashMap::new();
                    d.insert(
                        "notional_value".to_string(),
                        context.order.notional_value.to_string(),
                    );
                    d.insert(
                        "max_notional".to_string(),
                        (limits.max_notional_exposure * multiplier).to_string(),
                    );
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
        let limits = &self.policy.position_limits;
        let current_position = context
            .existing_positions
            .get(&context.surface.id)
            .copied()
            .unwrap_or(0)
            .unsigned_abs();

        let threshold = (limits.max_position_per_surface as f64 * 0.8) as u64;
        if current_position + context.order.quantity > threshold {
            result.warnings.push(ComplianceWarning {
                warning_type: "POSITION_LIMIT_WARNING".to_string(),
                message: format!(
                    "Position approaching limit ({}% utilized)",
                    (current_position + context.order.quantity) * 100
                        / limits.max_position_per_surface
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
            None => true, // Unknown jurisdictions default to allowed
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

        // Unknown jurisdiction - defaults to allowed
        assert!(checker.check_jurisdiction_only("XX", false));
    }
}
