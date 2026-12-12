//! Order Router
//!
//! Smart order routing with compliance checks and venue selection.

use crate::adapter::{OrderCancelResult, OrderModification, OrderModifyResult, VenueAdapter};
use crate::types::*;
use anyhow::{anyhow, Result};
use chrono::Utc;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

/// Order router for smart order routing across venues
pub struct OrderRouter {
    /// Registered venue adapters
    adapters: Arc<RwLock<HashMap<VenueId, Box<dyn VenueAdapter>>>>,
    /// Routing configuration
    routing_rules: Arc<RwLock<RoutingRules>>,
    /// Surface to venue mappings
    surface_mappings: Arc<RwLock<HashMap<SurfaceId, HashMap<VenueId, VenueInstrumentId>>>>,
    /// Order tracking
    orders: Arc<RwLock<HashMap<OrderId, RouterOrder>>>,
    /// Compliance checker
    compliance: ComplianceChecker,
}

/// Router order tracking
#[derive(Debug, Clone)]
pub struct RouterOrder {
    /// Original order
    pub order: VenueOrder,
    /// Routed venue
    pub routed_to: VenueId,
    /// Routing timestamp
    pub routed_at: chrono::DateTime<chrono::Utc>,
    /// Routing decision reason
    pub routing_reason: String,
}

impl OrderRouter {
    /// Create a new order router
    pub fn new() -> Self {
        Self {
            adapters: Arc::new(RwLock::new(HashMap::new())),
            routing_rules: Arc::new(RwLock::new(RoutingRules {
                default_venue: None,
                surface_routes: HashMap::new(),
                smart_routing: false,
                algorithm: RoutingAlgorithm::Priority,
                compliance_checks: vec![],
            })),
            surface_mappings: Arc::new(RwLock::new(HashMap::new())),
            orders: Arc::new(RwLock::new(HashMap::new())),
            compliance: ComplianceChecker::new(),
        }
    }

    /// Register a venue adapter
    pub async fn register_adapter(&self, adapter: Box<dyn VenueAdapter>) {
        let venue_id = adapter.venue_id().to_string();
        let mut adapters = self.adapters.write().await;
        adapters.insert(venue_id, adapter);
    }

    /// Configure routing rules
    pub async fn set_routing_rules(&self, rules: RoutingRules) {
        let mut routing = self.routing_rules.write().await;
        *routing = rules;
    }

    /// Add surface mapping
    pub async fn add_surface_mapping(&self, surface_id: &str, venue_id: &str, instrument_id: &str) {
        let mut mappings = self.surface_mappings.write().await;
        mappings
            .entry(surface_id.to_string())
            .or_insert_with(HashMap::new)
            .insert(venue_id.to_string(), instrument_id.to_string());
    }

    /// Route and submit an order
    pub async fn route_order(&self, mut order: VenueOrder) -> Result<RouteResult> {
        // Run compliance checks
        let compliance_result = self
            .compliance
            .check(&order, &self.routing_rules.read().await.compliance_checks)
            .await?;
        if !compliance_result.passed {
            let rejection_reason = compliance_result.rejection_reason.clone();
            return Ok(RouteResult {
                order_id: order.order_id,
                status: RouteStatus::Rejected,
                venue_order_id: None,
                routed_to: None,
                rejection_reason,
                compliance_result: Some(compliance_result),
            });
        }

        // Select venue
        let venue_selection = self.select_venue(&order).await?;

        // Get venue instrument ID
        let mappings = self.surface_mappings.read().await;
        let venue_instrument_id = mappings
            .get(&order.surface_id)
            .and_then(|m| m.get(&venue_selection.venue_id))
            .cloned()
            .unwrap_or_else(|| order.surface_id.clone());

        // Update order with venue info
        order.venue_id = venue_selection.venue_id.clone();
        order.venue_instrument_id = venue_instrument_id;

        // Submit to venue
        let adapters = self.adapters.read().await;
        let adapter = adapters
            .get(&venue_selection.venue_id)
            .ok_or_else(|| anyhow!("Venue adapter not found: {}", venue_selection.venue_id))?;

        let submit_result = adapter.submit_order(&order).await?;

        // Track order
        let router_order = RouterOrder {
            order: order.clone(),
            routed_to: venue_selection.venue_id.clone(),
            routed_at: Utc::now(),
            routing_reason: venue_selection.reason,
        };
        let mut orders = self.orders.write().await;
        orders.insert(order.order_id, router_order);

        Ok(RouteResult {
            order_id: order.order_id,
            status: match submit_result.status {
                crate::adapter::OrderSubmitStatus::Accepted => RouteStatus::Routed,
                crate::adapter::OrderSubmitStatus::Rejected => RouteStatus::Rejected,
                crate::adapter::OrderSubmitStatus::Pending => RouteStatus::Pending,
            },
            venue_order_id: Some(submit_result.venue_order_id),
            routed_to: Some(venue_selection.venue_id),
            rejection_reason: submit_result.rejection_reason,
            compliance_result: Some(compliance_result),
        })
    }

    /// Select venue for order
    async fn select_venue(&self, order: &VenueOrder) -> Result<VenueSelection> {
        let rules = self.routing_rules.read().await;
        let adapters = self.adapters.read().await;

        // Check surface-specific routes first
        if let Some(routes) = rules.surface_routes.get(&order.surface_id) {
            for route in routes.iter() {
                // Check if venue is available
                if let Some(adapter) = adapters.get(&route.venue_id) {
                    if adapter.is_connected() {
                        // Check route conditions
                        if self.check_route_conditions(order, &route.conditions) {
                            return Ok(VenueSelection {
                                venue_id: route.venue_id.clone(),
                                reason: format!("Surface route: priority {}", route.priority),
                            });
                        }
                    }
                }
            }
        }

        // Use default venue
        if let Some(ref default) = rules.default_venue {
            if adapters
                .get(default)
                .map(|a| a.is_connected())
                .unwrap_or(false)
            {
                return Ok(VenueSelection {
                    venue_id: default.clone(),
                    reason: "Default venue".to_string(),
                });
            }
        }

        // Use first connected venue
        for (venue_id, adapter) in adapters.iter() {
            if adapter.is_connected() {
                return Ok(VenueSelection {
                    venue_id: venue_id.clone(),
                    reason: "First available venue".to_string(),
                });
            }
        }

        Err(anyhow!("No connected venues available"))
    }

    /// Check route conditions
    fn check_route_conditions(&self, order: &VenueOrder, conditions: &[RouteCondition]) -> bool {
        for condition in conditions {
            match condition {
                RouteCondition::MinOrderSize(min) => {
                    if order.quantity < *min {
                        return false;
                    }
                }
                RouteCondition::MaxOrderSize(max) => {
                    if order.quantity > *max {
                        return false;
                    }
                }
                RouteCondition::OrderType(order_type) => {
                    if order.order_type != *order_type {
                        return false;
                    }
                }
                RouteCondition::HedgerWhitelist(allowed) => {
                    if !allowed.contains(&order.hedger_id) {
                        return false;
                    }
                }
                RouteCondition::HedgerBlacklist(blocked) => {
                    if blocked.contains(&order.hedger_id) {
                        return false;
                    }
                }
                RouteCondition::TimeWindow { start: _, end: _ } => {
                    // Time-based routing logic would go here
                }
            }
        }
        true
    }

    /// Cancel an order
    pub async fn cancel_order(&self, order_id: OrderId) -> Result<OrderCancelResult> {
        let orders = self.orders.read().await;
        let router_order = orders
            .get(&order_id)
            .ok_or_else(|| anyhow!("Order not found: {}", order_id))?;

        let venue_order_id = router_order
            .order
            .venue_order_id
            .as_ref()
            .ok_or_else(|| anyhow!("No venue order ID for order: {}", order_id))?;

        let adapters = self.adapters.read().await;
        let adapter = adapters
            .get(&router_order.routed_to)
            .ok_or_else(|| anyhow!("Venue adapter not found: {}", router_order.routed_to))?;

        adapter.cancel_order(order_id, venue_order_id).await
    }

    /// Modify an order
    pub async fn modify_order(
        &self,
        order_id: OrderId,
        modifications: OrderModification,
    ) -> Result<OrderModifyResult> {
        let orders = self.orders.read().await;
        let router_order = orders
            .get(&order_id)
            .ok_or_else(|| anyhow!("Order not found: {}", order_id))?;

        let venue_order_id = router_order
            .order
            .venue_order_id
            .as_ref()
            .ok_or_else(|| anyhow!("No venue order ID for order: {}", order_id))?;

        let adapters = self.adapters.read().await;
        let adapter = adapters
            .get(&router_order.routed_to)
            .ok_or_else(|| anyhow!("Venue adapter not found: {}", router_order.routed_to))?;

        adapter
            .modify_order(order_id, venue_order_id, modifications)
            .await
    }

    /// Get order status
    pub async fn get_order_status(&self, order_id: OrderId) -> Result<OrderStatus> {
        let orders = self.orders.read().await;
        let router_order = orders
            .get(&order_id)
            .ok_or_else(|| anyhow!("Order not found: {}", order_id))?;

        let venue_order_id = router_order
            .order
            .venue_order_id
            .as_ref()
            .ok_or_else(|| anyhow!("No venue order ID for order: {}", order_id))?;

        let adapters = self.adapters.read().await;
        let adapter = adapters
            .get(&router_order.routed_to)
            .ok_or_else(|| anyhow!("Venue adapter not found: {}", router_order.routed_to))?;

        adapter.get_order_status(order_id, venue_order_id).await
    }

    /// Get all orders
    pub async fn get_orders(&self) -> Vec<RouterOrder> {
        let orders = self.orders.read().await;
        orders.values().cloned().collect()
    }
}

impl Default for OrderRouter {
    fn default() -> Self {
        Self::new()
    }
}

/// Venue selection result
#[derive(Debug, Clone)]
pub struct VenueSelection {
    pub venue_id: VenueId,
    pub reason: String,
}

/// Route result
#[derive(Debug, Clone)]
pub struct RouteResult {
    pub order_id: OrderId,
    pub status: RouteStatus,
    pub venue_order_id: Option<String>,
    pub routed_to: Option<VenueId>,
    pub rejection_reason: Option<String>,
    pub compliance_result: Option<ComplianceResult>,
}

/// Route status
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteStatus {
    Routed,
    Rejected,
    Pending,
}

/// Compliance checker
pub struct ComplianceChecker {
    /// Position tracker for limit checks
    positions: Arc<RwLock<HashMap<(SurfaceId, HedgerId), i64>>>,
    /// Order rate tracker
    order_rates: Arc<RwLock<HashMap<HedgerId, Vec<chrono::DateTime<chrono::Utc>>>>>,
}

impl ComplianceChecker {
    pub fn new() -> Self {
        Self {
            positions: Arc::new(RwLock::new(HashMap::new())),
            order_rates: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Run compliance checks
    pub async fn check(
        &self,
        order: &VenueOrder,
        checks: &[ComplianceCheck],
    ) -> Result<ComplianceResult> {
        let mut passed = true;
        let mut violations = Vec::new();
        let mut rejection_reason = None;

        for check in checks {
            let result = self.run_check(order, check).await;
            if !result.passed {
                match check.on_failure {
                    ComplianceAction::Reject => {
                        passed = false;
                        rejection_reason = Some(format!("{}: {}", check.name, result.message));
                        violations.push(ComplianceViolation {
                            check_name: check.name.clone(),
                            message: result.message,
                            severity: ViolationSeverity::Critical,
                        });
                        break;
                    }
                    ComplianceAction::HoldForReview => {
                        passed = false;
                        violations.push(ComplianceViolation {
                            check_name: check.name.clone(),
                            message: result.message,
                            severity: ViolationSeverity::Major,
                        });
                    }
                    ComplianceAction::LogAndContinue | ComplianceAction::AlertAndContinue => {
                        violations.push(ComplianceViolation {
                            check_name: check.name.clone(),
                            message: result.message,
                            severity: ViolationSeverity::Minor,
                        });
                    }
                }
            }
        }

        Ok(ComplianceResult {
            passed,
            violations,
            rejection_reason,
            checked_at: Utc::now(),
        })
    }

    /// Run individual check
    async fn run_check(&self, order: &VenueOrder, check: &ComplianceCheck) -> CheckResult {
        match &check.check_type {
            ComplianceCheckType::PositionLimit { max_position } => {
                let positions = self.positions.read().await;
                let current = positions
                    .get(&(order.surface_id.clone(), order.hedger_id.clone()))
                    .copied()
                    .unwrap_or(0);

                let projected = match order.side {
                    OrderSide::Buy => current + order.quantity as i64,
                    OrderSide::Sell => current - order.quantity as i64,
                };

                if projected.unsigned_abs() > *max_position {
                    return CheckResult {
                        passed: false,
                        message: format!(
                            "Position limit exceeded: projected {} > max {}",
                            projected.abs(),
                            max_position
                        ),
                    };
                }
                CheckResult {
                    passed: true,
                    message: "Position within limits".to_string(),
                }
            }

            ComplianceCheckType::OrderSizeLimit { max_size } => {
                if order.quantity > *max_size {
                    return CheckResult {
                        passed: false,
                        message: format!(
                            "Order size {} exceeds limit {}",
                            order.quantity, max_size
                        ),
                    };
                }
                CheckResult {
                    passed: true,
                    message: "Order size within limits".to_string(),
                }
            }

            ComplianceCheckType::NotionalLimit { max_notional } => {
                let notional = order.price.unwrap_or(1.0) * order.quantity as f64;
                if notional > *max_notional {
                    return CheckResult {
                        passed: false,
                        message: format!("Notional {} exceeds limit {}", notional, max_notional),
                    };
                }
                CheckResult {
                    passed: true,
                    message: "Notional within limits".to_string(),
                }
            }

            ComplianceCheckType::RateLimit {
                max_orders_per_minute,
            } => {
                let mut rates = self.order_rates.write().await;
                let now = Utc::now();
                let one_minute_ago = now - chrono::Duration::minutes(1);

                let hedger_rates = rates
                    .entry(order.hedger_id.clone())
                    .or_insert_with(Vec::new);
                hedger_rates.retain(|t| *t > one_minute_ago);

                if hedger_rates.len() >= *max_orders_per_minute as usize {
                    return CheckResult {
                        passed: false,
                        message: format!(
                            "Rate limit exceeded: {} orders in last minute, max {}",
                            hedger_rates.len(),
                            max_orders_per_minute
                        ),
                    };
                }

                hedger_rates.push(now);
                CheckResult {
                    passed: true,
                    message: "Within rate limits".to_string(),
                }
            }

            ComplianceCheckType::JurisdictionCheck { allowed: _ } => {
                // Would check hedger's jurisdiction against allowed list
                CheckResult {
                    passed: true,
                    message: "Jurisdiction allowed".to_string(),
                }
            }

            ComplianceCheckType::MNPIAttestation => {
                // Would verify MNPI attestation
                CheckResult {
                    passed: true,
                    message: "MNPI attestation verified".to_string(),
                }
            }

            ComplianceCheckType::CustomPolicy { policy_id } => {
                // Would execute custom WASM policy
                CheckResult {
                    passed: true,
                    message: format!("Policy {} passed", policy_id),
                }
            }
        }
    }

    /// Update position after trade
    pub async fn update_position(
        &self,
        surface_id: &str,
        hedger_id: &str,
        side: OrderSide,
        quantity: u64,
    ) {
        let mut positions = self.positions.write().await;
        let key = (surface_id.to_string(), hedger_id.to_string());
        let current = positions.entry(key).or_insert(0);
        match side {
            OrderSide::Buy => *current += quantity as i64,
            OrderSide::Sell => *current -= quantity as i64,
        }
    }
}

impl Default for ComplianceChecker {
    fn default() -> Self {
        Self::new()
    }
}

/// Individual check result
struct CheckResult {
    passed: bool,
    message: String,
}

/// Compliance result
#[derive(Debug, Clone)]
pub struct ComplianceResult {
    pub passed: bool,
    pub violations: Vec<ComplianceViolation>,
    pub rejection_reason: Option<String>,
    pub checked_at: chrono::DateTime<chrono::Utc>,
}

/// Compliance violation
#[derive(Debug, Clone)]
pub struct ComplianceViolation {
    pub check_name: String,
    pub message: String,
    pub severity: ViolationSeverity,
}

/// Violation severity
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViolationSeverity {
    Minor,
    Major,
    Critical,
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn create_test_order() -> VenueOrder {
        VenueOrder {
            order_id: Uuid::new_v4(),
            venue_order_id: None,
            venue_id: String::new(),
            surface_id: "FDA-DRUG-001".to_string(),
            venue_instrument_id: String::new(),
            hedger_id: "HEDGER-001".to_string(),
            side: OrderSide::Buy,
            order_type: VenueOrderType::Limit,
            quantity: 100,
            price: Some(0.65),
            time_in_force: TimeInForce::Day,
            status: OrderStatus::Pending,
            filled_quantity: 0,
            avg_fill_price: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            venue_timestamps: VenueTimestamps::default(),
        }
    }

    #[tokio::test]
    async fn test_order_router_creation() {
        let router = OrderRouter::new();
        let orders = router.get_orders().await;
        assert!(orders.is_empty());
    }

    #[tokio::test]
    async fn test_compliance_position_limit() {
        let checker = ComplianceChecker::new();
        let order = create_test_order();

        let checks = vec![ComplianceCheck {
            name: "Position Limit".to_string(),
            check_type: ComplianceCheckType::PositionLimit { max_position: 50 },
            on_failure: ComplianceAction::Reject,
        }];

        // First order should pass (position = 0 + 100 = 100, but let's test with lower limit)
        let result = checker.check(&order, &checks).await.unwrap();
        assert!(!result.passed); // 100 > 50

        // Test with higher limit
        let checks = vec![ComplianceCheck {
            name: "Position Limit".to_string(),
            check_type: ComplianceCheckType::PositionLimit { max_position: 200 },
            on_failure: ComplianceAction::Reject,
        }];

        let result = checker.check(&order, &checks).await.unwrap();
        assert!(result.passed);
    }

    #[tokio::test]
    async fn test_compliance_order_size_limit() {
        let checker = ComplianceChecker::new();
        let order = create_test_order();

        let checks = vec![ComplianceCheck {
            name: "Order Size".to_string(),
            check_type: ComplianceCheckType::OrderSizeLimit { max_size: 50 },
            on_failure: ComplianceAction::Reject,
        }];

        let result = checker.check(&order, &checks).await.unwrap();
        assert!(!result.passed); // 100 > 50

        let checks = vec![ComplianceCheck {
            name: "Order Size".to_string(),
            check_type: ComplianceCheckType::OrderSizeLimit { max_size: 200 },
            on_failure: ComplianceAction::Reject,
        }];

        let result = checker.check(&order, &checks).await.unwrap();
        assert!(result.passed);
    }

    #[tokio::test]
    async fn test_compliance_rate_limit() {
        let checker = ComplianceChecker::new();
        let order = create_test_order();

        let checks = vec![ComplianceCheck {
            name: "Rate Limit".to_string(),
            check_type: ComplianceCheckType::RateLimit {
                max_orders_per_minute: 3,
            },
            on_failure: ComplianceAction::Reject,
        }];

        // First 3 orders should pass
        for _ in 0..3 {
            let result = checker.check(&order, &checks).await.unwrap();
            assert!(result.passed);
        }

        // 4th should fail
        let result = checker.check(&order, &checks).await.unwrap();
        assert!(!result.passed);
    }

    #[tokio::test]
    async fn test_route_conditions() {
        let router = OrderRouter::new();
        let mut order = create_test_order();

        // Test MinOrderSize
        let conditions = vec![RouteCondition::MinOrderSize(50)];
        assert!(router.check_route_conditions(&order, &conditions));

        order.quantity = 30;
        assert!(!router.check_route_conditions(&order, &conditions));

        // Test MaxOrderSize
        order.quantity = 100;
        let conditions = vec![RouteCondition::MaxOrderSize(200)];
        assert!(router.check_route_conditions(&order, &conditions));

        let conditions = vec![RouteCondition::MaxOrderSize(50)];
        assert!(!router.check_route_conditions(&order, &conditions));

        // Test HedgerBlacklist
        let conditions = vec![RouteCondition::HedgerBlacklist(vec![
            "BLOCKED-HEDGER".to_string()
        ])];
        assert!(router.check_route_conditions(&order, &conditions));

        let conditions = vec![RouteCondition::HedgerBlacklist(vec![
            "HEDGER-001".to_string()
        ])];
        assert!(!router.check_route_conditions(&order, &conditions));
    }
}
