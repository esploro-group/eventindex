pub mod checker;
pub mod policy;

use anyhow::Result;
use async_trait::async_trait;
use eventindex_shared::{HealthStatus, Module};
use std::sync::RwLock;
use tracing::info;

pub use checker::*;
pub use policy::*;

/// Compliance Router module for the EventIndex platform
///
/// Handles all compliance checks including:
/// - Taxonomy blocking (sports, entertainment, etc.)
/// - Jurisdiction-based geofencing (GB/EU/CA/AU/SG retail blocks)
/// - MNPI attestation workflow
/// - Position limit enforcement
/// - EQC surface approval validation
/// - Time rules: trading hours, blackout periods and pre-event freezes
pub struct ComplianceRouter {
    name: String,
    running: bool,
    checker: RwLock<ComplianceChecker>,
}

impl ComplianceRouter {
    pub fn new() -> Self {
        Self {
            name: "compliance-router".to_string(),
            running: false,
            checker: RwLock::new(ComplianceChecker::with_default_policy()),
        }
    }

    pub fn with_policy(policy: PolicyGraph) -> Self {
        Self {
            name: "compliance-router".to_string(),
            running: false,
            checker: RwLock::new(ComplianceChecker::new(policy)),
        }
    }

    /// Check if an order complies with all policies
    pub fn check_compliance(&self, context: &ComplianceContext) -> ComplianceResult {
        let checker = self.checker.read().expect("Lock poisoned");
        checker.check(context)
    }

    /// Quick taxonomy check
    pub fn is_taxonomy_allowed(&self, taxonomy: &str) -> bool {
        let checker = self.checker.read().expect("Lock poisoned");
        checker.check_taxonomy_only(taxonomy)
    }

    /// Quick jurisdiction check
    pub fn is_jurisdiction_allowed(&self, jurisdiction: &str, is_retail: bool) -> bool {
        let checker = self.checker.read().expect("Lock poisoned");
        checker.check_jurisdiction_only(jurisdiction, is_retail)
    }

    /// Update the policy graph (hot reload)
    pub fn update_policy(&self, policy: PolicyGraph) {
        let mut checker = self.checker.write().expect("Lock poisoned");
        checker.update_policy(policy);
    }

    /// Get current policy version
    pub fn policy_version(&self) -> u32 {
        let checker = self.checker.read().expect("Lock poisoned");
        checker.policy_version()
    }
}

impl Default for ComplianceRouter {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Module for ComplianceRouter {
    fn name(&self) -> &str {
        &self.name
    }

    async fn start(&mut self) -> Result<()> {
        info!("Starting Compliance Router module");
        self.running = true;

        let version = self.policy_version();
        info!(policy_version = version, "Compliance policy loaded");

        Ok(())
    }

    async fn stop(&mut self) -> Result<()> {
        info!("Stopping Compliance Router module");
        self.running = false;
        Ok(())
    }

    async fn health_check(&self) -> Result<HealthStatus> {
        if self.running {
            Ok(HealthStatus {
                is_healthy: true,
                message: format!(
                    "Compliance Router running (policy v{})",
                    self.policy_version()
                ),
            })
        } else {
            Ok(HealthStatus {
                is_healthy: false,
                message: "Compliance Router is stopped".to_string(),
            })
        }
    }

    fn is_running(&self) -> bool {
        self.running
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eventindex_shared::types::*;
    use std::collections::HashMap;

    #[test]
    fn test_compliance_router_lifecycle() {
        let router = ComplianceRouter::new();
        assert!(!router.is_running());
        assert!(router.policy_version() > 0);
    }

    #[test]
    fn test_taxonomy_check() {
        let router = ComplianceRouter::new();

        assert!(router.is_taxonomy_allowed("regulatory"));
        assert!(router.is_taxonomy_allowed("macro"));
        assert!(!router.is_taxonomy_allowed("sports"));
        assert!(!router.is_taxonomy_allowed("entertainment"));
    }

    #[test]
    fn test_jurisdiction_check() {
        let router = ComplianceRouter::new();

        // Institutional allowed
        assert!(router.is_jurisdiction_allowed("US", false));
        assert!(router.is_jurisdiction_allowed("GB", false));

        // Retail blocked
        assert!(!router.is_jurisdiction_allowed("US", true));
        assert!(!router.is_jurisdiction_allowed("GB", true));
    }

    #[test]
    fn test_full_compliance_check() {
        let router = ComplianceRouter::new();

        let context = ComplianceContext {
            hedger: HedgerInfo {
                id: "test-hedger".to_string(),
                tier: HedgerTier::Tier1,
                jurisdiction: "US".to_string(),
                roles: vec!["trader".to_string()],
                is_retail: false,
                compliance_status: ComplianceStatus::Approved,
            },
            surface: SurfaceInfo {
                id: "TEST-SURFACE".to_string(),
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
                order_time: chrono::Utc::now(),
            },
            existing_positions: HashMap::new(),
            attestations: vec![],
        };

        let result = router.check_compliance(&context);
        assert!(result.approved);
    }

    #[test]
    fn test_policy_update() {
        let router = ComplianceRouter::new();
        let initial_version = router.policy_version();

        let mut new_policy = PolicyGraph::new();
        new_policy.version = 100;

        router.update_policy(new_policy);

        assert_eq!(router.policy_version(), 100);
        assert!(router.policy_version() > initial_version);
    }

    #[tokio::test]
    async fn test_module_trait() {
        let mut router = ComplianceRouter::new();

        assert!(!router.is_running());

        router.start().await.unwrap();
        assert!(router.is_running());

        let health = router.health_check().await.unwrap();
        assert!(health.is_healthy);

        router.stop().await.unwrap();
        assert!(!router.is_running());
    }
}
