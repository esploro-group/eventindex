//! Inventory Management
//!
//! Real-time position monitoring and inventory limits enforcement
//! for market makers.

use crate::types::*;
use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{debug, info, warn};

/// Inventory manager for MM position tracking
pub struct InventoryManager {
    /// Inventory limits by MM
    limits: Arc<RwLock<HashMap<MMId, InventoryLimits>>>,
    /// Current positions by (MM, Surface)
    positions: Arc<RwLock<HashMap<(MMId, SurfaceId), MMPosition>>>,
    /// Daily P&L tracking
    daily_pnl: Arc<RwLock<HashMap<MMId, DailyPnL>>>,
    /// Active alerts
    alerts: Arc<RwLock<Vec<InventoryAlert>>>,
    /// Alert handlers
    alert_handlers: Arc<RwLock<Vec<Box<dyn AlertHandler>>>>,
}

/// Daily P&L tracking
#[derive(Debug, Clone, Default)]
pub struct DailyPnL {
    /// Start of day position value
    pub sod_value: f64,
    /// Current position value
    pub current_value: f64,
    /// Realized P&L today
    pub realized_pnl: f64,
    /// Unrealized P&L today
    pub unrealized_pnl: f64,
    /// High water mark
    pub high_water: f64,
    /// Low water mark (max loss)
    pub low_water: f64,
    /// Trading date
    pub date: chrono::NaiveDate,
}

impl DailyPnL {
    /// Get total P&L
    pub fn total_pnl(&self) -> f64 {
        self.realized_pnl + self.unrealized_pnl
    }

    /// Get drawdown from high water mark
    pub fn drawdown(&self) -> f64 {
        self.high_water - self.total_pnl()
    }
}

/// Inventory alert
#[derive(Debug, Clone)]
pub struct InventoryAlert {
    /// Alert ID
    pub alert_id: uuid::Uuid,
    /// Market maker ID
    pub mm_id: MMId,
    /// Alert type
    pub alert_type: InventoryAlertType,
    /// Alert message
    pub message: String,
    /// Alert severity
    pub severity: AlertSeverity,
    /// Current value that triggered alert
    pub current_value: f64,
    /// Threshold that was breached
    pub threshold: f64,
    /// Alert timestamp
    pub timestamp: DateTime<Utc>,
    /// Acknowledged
    pub acknowledged: bool,
}

/// Types of inventory alerts
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryAlertType {
    /// Approaching position limit
    PositionLimitWarning,
    /// Position limit breached
    PositionLimitBreach,
    /// Net position limit warning
    NetPositionWarning,
    /// Net position limit breached
    NetPositionBreach,
    /// Notional limit warning
    NotionalWarning,
    /// Notional limit breached
    NotionalBreach,
    /// Daily loss warning
    DailyLossWarning,
    /// Daily loss limit breached
    DailyLossBreach,
    /// Auto-hedge triggered
    AutoHedgeTriggered,
}

/// Alert handler trait
#[async_trait::async_trait]
pub trait AlertHandler: Send + Sync {
    /// Handle an inventory alert
    async fn handle_alert(&self, alert: &InventoryAlert);
}

/// Position update from a fill
#[derive(Debug, Clone)]
pub struct PositionUpdate {
    pub mm_id: MMId,
    pub surface_id: SurfaceId,
    pub side: FillSide,
    pub quantity: u64,
    pub price: f64,
    pub timestamp: DateTime<Utc>,
}

impl InventoryManager {
    /// Create a new inventory manager
    pub fn new() -> Self {
        Self {
            limits: Arc::new(RwLock::new(HashMap::new())),
            positions: Arc::new(RwLock::new(HashMap::new())),
            daily_pnl: Arc::new(RwLock::new(HashMap::new())),
            alerts: Arc::new(RwLock::new(Vec::new())),
            alert_handlers: Arc::new(RwLock::new(Vec::new())),
        }
    }

    /// Register inventory limits for an MM
    pub async fn register_limits(&self, mm_id: &str, limits: InventoryLimits) {
        let mut all_limits = self.limits.write().await;
        all_limits.insert(mm_id.to_string(), limits);
        info!(mm_id = %mm_id, "Registered inventory limits");
    }

    /// Register an alert handler
    pub async fn register_alert_handler(&self, handler: Box<dyn AlertHandler>) {
        let mut handlers = self.alert_handlers.write().await;
        handlers.push(handler);
    }

    /// Get current position for an MM/Surface
    pub async fn get_position(&self, mm_id: &str, surface_id: &str) -> Option<MMPosition> {
        let positions = self.positions.read().await;
        positions
            .get(&(mm_id.to_string(), surface_id.to_string()))
            .cloned()
    }

    /// Get all positions for an MM
    pub async fn get_mm_positions(&self, mm_id: &str) -> Vec<MMPosition> {
        let positions = self.positions.read().await;
        positions
            .iter()
            .filter(|((mm, _), _)| mm == mm_id)
            .map(|(_, pos)| pos.clone())
            .collect()
    }

    /// Update position from a fill
    pub async fn update_position(&self, update: PositionUpdate) -> Result<PositionCheckResult> {
        let key = (update.mm_id.clone(), update.surface_id.clone());

        // Get or create position
        let mut positions = self.positions.write().await;
        let position = positions.entry(key.clone()).or_insert_with(|| MMPosition {
            mm_id: update.mm_id.clone(),
            surface_id: update.surface_id.clone(),
            long_qty: 0,
            short_qty: 0,
            net_qty: 0,
            avg_entry_price: 0.0,
            current_price: update.price,
            unrealized_pnl: 0.0,
            realized_pnl: 0.0,
            updated_at: update.timestamp,
        });

        // Update quantities
        match update.side {
            FillSide::Bought => {
                // Calculate new average entry for longs
                let total_cost = position.avg_entry_price * position.long_qty as f64
                    + update.price * update.quantity as f64;
                position.long_qty += update.quantity;
                if position.long_qty > 0 {
                    position.avg_entry_price = total_cost / position.long_qty as f64;
                }
            }
            FillSide::Sold => {
                position.short_qty += update.quantity;
            }
        }

        // Recalculate net position
        position.net_qty = position.long_qty as i64 - position.short_qty as i64;
        position.current_price = update.price;
        position.updated_at = update.timestamp;

        // Calculate unrealized P&L
        let price_diff = position.current_price - position.avg_entry_price;
        position.unrealized_pnl = price_diff * position.net_qty as f64;

        let position_copy = position.clone();
        drop(positions);

        // Check limits
        let check_result = self.check_limits(&update.mm_id, &position_copy).await?;

        debug!(
            mm_id = %update.mm_id,
            surface = %update.surface_id,
            net_position = position_copy.net_qty,
            "Updated position"
        );

        Ok(check_result)
    }

    /// Check inventory limits
    async fn check_limits(
        &self,
        mm_id: &str,
        position: &MMPosition,
    ) -> Result<PositionCheckResult> {
        let limits = {
            let all_limits = self.limits.read().await;
            all_limits.get(mm_id).cloned()
        };

        let limits = match limits {
            Some(l) => l,
            None => return Ok(PositionCheckResult::ok()),
        };

        let mut result = PositionCheckResult::ok();
        let mut new_alerts = Vec::new();

        // Check gross position
        let gross = position.long_qty + position.short_qty;
        let gross_pct = (gross as f64 / limits.max_gross_position as f64) * 100.0;

        if gross > limits.max_gross_position {
            result.gross_limit_breach = true;
            new_alerts.push(self.create_alert(
                mm_id,
                InventoryAlertType::PositionLimitBreach,
                format!(
                    "Gross position {} exceeds limit {}",
                    gross, limits.max_gross_position
                ),
                AlertSeverity::Critical,
                gross as f64,
                limits.max_gross_position as f64,
            ));
        } else if gross_pct >= 90.0 {
            new_alerts.push(self.create_alert(
                mm_id,
                InventoryAlertType::PositionLimitWarning,
                format!("Gross position at {:.1}% of limit", gross_pct),
                AlertSeverity::Warning,
                gross as f64,
                limits.max_gross_position as f64,
            ));
        }

        // Check net position
        let net_pct = (position.net_qty.abs() as f64 / limits.max_net_position as f64) * 100.0;

        if position.net_qty.abs() > limits.max_net_position {
            result.net_limit_breach = true;
            new_alerts.push(self.create_alert(
                mm_id,
                InventoryAlertType::NetPositionBreach,
                format!(
                    "Net position {} exceeds limit {}",
                    position.net_qty.abs(),
                    limits.max_net_position
                ),
                AlertSeverity::Critical,
                position.net_qty.abs() as f64,
                limits.max_net_position as f64,
            ));
        } else if net_pct >= 90.0 {
            new_alerts.push(self.create_alert(
                mm_id,
                InventoryAlertType::NetPositionWarning,
                format!("Net position at {:.1}% of limit", net_pct),
                AlertSeverity::Warning,
                position.net_qty.abs() as f64,
                limits.max_net_position as f64,
            ));
        }

        // Check if auto-hedge should trigger
        if limits.auto_hedge_enabled {
            if net_pct >= limits.auto_hedge_threshold_pct {
                result.auto_hedge_triggered = true;
                new_alerts.push(self.create_alert(
                    mm_id,
                    InventoryAlertType::AutoHedgeTriggered,
                    format!("Auto-hedge triggered at {:.1}% of net limit", net_pct),
                    AlertSeverity::Info,
                    net_pct,
                    limits.auto_hedge_threshold_pct,
                ));
            }
        }

        // Store and dispatch alerts
        if !new_alerts.is_empty() {
            result.alerts = new_alerts.clone();
            let mut alerts = self.alerts.write().await;
            alerts.extend(new_alerts.clone());

            // Dispatch to handlers
            let handlers = self.alert_handlers.read().await;
            for handler in handlers.iter() {
                for alert in &new_alerts {
                    handler.handle_alert(alert).await;
                }
            }
        }

        Ok(result)
    }

    /// Create an alert
    fn create_alert(
        &self,
        mm_id: &str,
        alert_type: InventoryAlertType,
        message: String,
        severity: AlertSeverity,
        current: f64,
        threshold: f64,
    ) -> InventoryAlert {
        InventoryAlert {
            alert_id: uuid::Uuid::new_v4(),
            mm_id: mm_id.to_string(),
            alert_type,
            message,
            severity,
            current_value: current,
            threshold,
            timestamp: Utc::now(),
            acknowledged: false,
        }
    }

    /// Update daily P&L
    pub async fn update_daily_pnl(
        &self,
        mm_id: &str,
        realized_delta: f64,
        market_prices: &HashMap<SurfaceId, f64>,
    ) {
        let positions = self.get_mm_positions(mm_id).await;

        let mut unrealized = 0.0;
        for pos in &positions {
            if let Some(&current_price) = market_prices.get(&pos.surface_id) {
                let price_diff = current_price - pos.avg_entry_price;
                unrealized += price_diff * pos.net_qty as f64;
            }
        }

        let today = Utc::now().date_naive();
        let mut daily_pnl = self.daily_pnl.write().await;
        let entry = daily_pnl
            .entry(mm_id.to_string())
            .or_insert_with(|| DailyPnL {
                date: today,
                ..Default::default()
            });

        // Reset if new day
        if entry.date != today {
            *entry = DailyPnL {
                date: today,
                sod_value: entry.current_value,
                ..Default::default()
            };
        }

        entry.realized_pnl += realized_delta;
        entry.unrealized_pnl = unrealized;

        let total = entry.total_pnl();
        if total > entry.high_water {
            entry.high_water = total;
        }
        if total < entry.low_water {
            entry.low_water = total;
        }
    }

    /// Check daily loss limits
    pub async fn check_daily_loss(&self, mm_id: &str) -> Result<Option<InventoryAlert>> {
        let limits = {
            let all_limits = self.limits.read().await;
            all_limits.get(mm_id).cloned()
        };

        let limits = match limits {
            Some(l) => l,
            None => return Ok(None),
        };

        let daily_pnl = self.daily_pnl.read().await;
        let pnl = match daily_pnl.get(mm_id) {
            Some(p) => p,
            None => return Ok(None),
        };

        let total_loss = -pnl.total_pnl();

        if total_loss > limits.max_daily_loss {
            let alert = self.create_alert(
                mm_id,
                InventoryAlertType::DailyLossBreach,
                format!(
                    "Daily loss ${:.2} exceeds limit ${:.2}",
                    total_loss, limits.max_daily_loss
                ),
                AlertSeverity::Critical,
                total_loss,
                limits.max_daily_loss,
            );
            warn!(mm_id = %mm_id, loss = total_loss, "Daily loss limit breached");
            return Ok(Some(alert));
        } else if total_loss > limits.loss_warning_threshold {
            let alert = self.create_alert(
                mm_id,
                InventoryAlertType::DailyLossWarning,
                format!(
                    "Daily loss ${:.2} approaching limit ${:.2}",
                    total_loss, limits.max_daily_loss
                ),
                AlertSeverity::Warning,
                total_loss,
                limits.max_daily_loss,
            );
            return Ok(Some(alert));
        }

        Ok(None)
    }

    /// Get daily P&L for an MM
    pub async fn get_daily_pnl(&self, mm_id: &str) -> Option<DailyPnL> {
        let daily_pnl = self.daily_pnl.read().await;
        daily_pnl.get(mm_id).cloned()
    }

    /// Get all active alerts
    pub async fn get_alerts(&self, mm_id: Option<&str>) -> Vec<InventoryAlert> {
        let alerts = self.alerts.read().await;
        match mm_id {
            Some(id) => alerts.iter().filter(|a| a.mm_id == id).cloned().collect(),
            None => alerts.clone(),
        }
    }

    /// Acknowledge an alert
    pub async fn acknowledge_alert(&self, alert_id: uuid::Uuid) -> Result<()> {
        let mut alerts = self.alerts.write().await;
        for alert in alerts.iter_mut() {
            if alert.alert_id == alert_id {
                alert.acknowledged = true;
                return Ok(());
            }
        }
        Err(anyhow!("Alert not found: {}", alert_id))
    }

    /// Calculate total exposure across all surfaces
    pub async fn calculate_total_exposure(&self, mm_id: &str) -> TotalExposure {
        let positions = self.get_mm_positions(mm_id).await;

        let mut total_long_notional = 0.0;
        let mut total_short_notional = 0.0;
        let mut total_unrealized = 0.0;
        let mut total_realized = 0.0;

        for pos in &positions {
            total_long_notional += pos.long_qty as f64 * pos.current_price;
            total_short_notional += pos.short_qty as f64 * pos.current_price;
            total_unrealized += pos.unrealized_pnl;
            total_realized += pos.realized_pnl;
        }

        TotalExposure {
            mm_id: mm_id.to_string(),
            long_notional: total_long_notional,
            short_notional: total_short_notional,
            gross_notional: total_long_notional + total_short_notional,
            net_notional: total_long_notional - total_short_notional,
            unrealized_pnl: total_unrealized,
            realized_pnl: total_realized,
            total_pnl: total_unrealized + total_realized,
            surface_count: positions.len(),
            timestamp: Utc::now(),
        }
    }
}

impl Default for InventoryManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Result of checking position limits
#[derive(Debug, Clone, Default)]
pub struct PositionCheckResult {
    pub gross_limit_breach: bool,
    pub net_limit_breach: bool,
    pub notional_limit_breach: bool,
    pub auto_hedge_triggered: bool,
    pub alerts: Vec<InventoryAlert>,
}

impl PositionCheckResult {
    pub fn ok() -> Self {
        Self::default()
    }

    pub fn has_breach(&self) -> bool {
        self.gross_limit_breach || self.net_limit_breach || self.notional_limit_breach
    }
}

/// Total exposure summary
#[derive(Debug, Clone)]
pub struct TotalExposure {
    pub mm_id: MMId,
    pub long_notional: f64,
    pub short_notional: f64,
    pub gross_notional: f64,
    pub net_notional: f64,
    pub unrealized_pnl: f64,
    pub realized_pnl: f64,
    pub total_pnl: f64,
    pub surface_count: usize,
    pub timestamp: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_inventory_manager_creation() {
        let manager = InventoryManager::new();
        let positions = manager.get_mm_positions("MM-001").await;
        assert!(positions.is_empty());
    }

    #[tokio::test]
    async fn test_register_limits() {
        let manager = InventoryManager::new();
        let limits = InventoryLimits::default();

        manager.register_limits("MM-001", limits).await;

        let positions = manager.get_mm_positions("MM-001").await;
        assert!(positions.is_empty());
    }

    #[tokio::test]
    async fn test_position_update() {
        let manager = InventoryManager::new();
        let limits = InventoryLimits::default();
        manager.register_limits("MM-001", limits).await;

        let update = PositionUpdate {
            mm_id: "MM-001".to_string(),
            surface_id: "TEST".to_string(),
            side: FillSide::Bought,
            quantity: 1000,
            price: 0.65,
            timestamp: Utc::now(),
        };

        let result = manager.update_position(update).await.unwrap();
        assert!(!result.has_breach());

        let position = manager.get_position("MM-001", "TEST").await.unwrap();
        assert_eq!(position.long_qty, 1000);
        assert_eq!(position.net_qty, 1000);
    }

    #[tokio::test]
    async fn test_position_limit_breach() {
        let manager = InventoryManager::new();
        let limits = InventoryLimits {
            max_gross_position: 1000,
            max_net_position: 500,
            ..Default::default()
        };
        manager.register_limits("MM-001", limits).await;

        // This should breach the limit
        let update = PositionUpdate {
            mm_id: "MM-001".to_string(),
            surface_id: "TEST".to_string(),
            side: FillSide::Bought,
            quantity: 1500,
            price: 0.65,
            timestamp: Utc::now(),
        };

        let result = manager.update_position(update).await.unwrap();
        assert!(result.has_breach());
        assert!(result.gross_limit_breach);
        assert!(result.net_limit_breach);
    }

    #[tokio::test]
    async fn test_auto_hedge_trigger() {
        let manager = InventoryManager::new();
        let limits = InventoryLimits {
            max_net_position: 1000,
            auto_hedge_enabled: true,
            auto_hedge_threshold_pct: 80.0,
            ..Default::default()
        };
        manager.register_limits("MM-001", limits).await;

        // Position at 85% of limit
        let update = PositionUpdate {
            mm_id: "MM-001".to_string(),
            surface_id: "TEST".to_string(),
            side: FillSide::Bought,
            quantity: 850,
            price: 0.65,
            timestamp: Utc::now(),
        };

        let result = manager.update_position(update).await.unwrap();
        assert!(result.auto_hedge_triggered);
    }

    #[tokio::test]
    async fn test_calculate_total_exposure() {
        let manager = InventoryManager::new();
        manager
            .register_limits("MM-001", InventoryLimits::default())
            .await;

        // Add positions on multiple surfaces
        let update1 = PositionUpdate {
            mm_id: "MM-001".to_string(),
            surface_id: "SURFACE-1".to_string(),
            side: FillSide::Bought,
            quantity: 1000,
            price: 0.65,
            timestamp: Utc::now(),
        };
        manager.update_position(update1).await.unwrap();

        let update2 = PositionUpdate {
            mm_id: "MM-001".to_string(),
            surface_id: "SURFACE-2".to_string(),
            side: FillSide::Sold,
            quantity: 500,
            price: 0.55,
            timestamp: Utc::now(),
        };
        manager.update_position(update2).await.unwrap();

        let exposure = manager.calculate_total_exposure("MM-001").await;
        assert_eq!(exposure.surface_count, 2);
        assert!(exposure.long_notional > 0.0);
        assert!(exposure.short_notional > 0.0);
    }

    #[tokio::test]
    async fn test_daily_pnl_tracking() {
        let manager = InventoryManager::new();
        manager
            .register_limits("MM-001", InventoryLimits::default())
            .await;

        let mut prices = HashMap::new();
        prices.insert("TEST".to_string(), 0.70);

        manager.update_daily_pnl("MM-001", 100.0, &prices).await;

        let pnl = manager.get_daily_pnl("MM-001").await.unwrap();
        assert_eq!(pnl.realized_pnl, 100.0);
    }
}
