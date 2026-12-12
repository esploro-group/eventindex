//! Pilot Monitoring
//!
//! Real-time monitoring, performance metrics collection, and dashboard support.

use crate::types::*;
use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{debug, info, warn};

/// Pilot monitoring system
pub struct PilotMonitor {
    /// Metrics by pilot
    metrics: Arc<RwLock<HashMap<PilotId, PilotMetrics>>>,
    /// Health status by pilot
    health: Arc<RwLock<HashMap<PilotId, HealthStatus>>>,
    /// Alert rules
    alert_rules: Arc<RwLock<Vec<AlertRule>>>,
    /// Active alerts
    active_alerts: Arc<RwLock<Vec<PilotAlert>>>,
    /// Metric history
    history: Arc<RwLock<HashMap<PilotId, Vec<MetricSnapshot>>>>,
}

/// Pilot metrics
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PilotMetrics {
    /// Total API calls
    pub total_api_calls: u64,
    /// API calls today
    pub api_calls_today: u64,
    /// Total trades
    pub total_trades: u64,
    /// Trades today
    pub trades_today: u64,
    /// Total volume
    pub total_volume: u64,
    /// Volume today
    pub volume_today: u64,
    /// Unique active users
    pub active_users: u32,
    /// Average response time (ms)
    pub avg_response_time_ms: f64,
    /// P99 response time (ms)
    pub p99_response_time_ms: f64,
    /// Error rate
    pub error_rate: f64,
    /// Uptime percentage
    pub uptime_pct: f64,
    /// Last activity
    pub last_activity: Option<DateTime<Utc>>,
    /// Last updated
    pub updated_at: DateTime<Utc>,
}

/// Metric snapshot for history
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricSnapshot {
    pub timestamp: DateTime<Utc>,
    pub api_calls: u64,
    pub trades: u64,
    pub volume: u64,
    pub response_time_ms: f64,
    pub error_rate: f64,
}

/// Health status
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthStatus {
    /// Overall health
    pub overall: Health,
    /// Component health
    pub components: HashMap<String, ComponentHealth>,
    /// Last check
    pub last_check: DateTime<Utc>,
    /// Issues
    pub issues: Vec<HealthIssue>,
}

/// Health levels
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Health {
    Healthy,
    Degraded,
    Unhealthy,
    Unknown,
}

/// Component health
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentHealth {
    pub name: String,
    pub status: Health,
    pub latency_ms: Option<f64>,
    pub message: Option<String>,
}

/// Health issue
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthIssue {
    pub component: String,
    pub severity: IssueSeverity,
    pub message: String,
    pub detected_at: DateTime<Utc>,
}

/// Issue severity
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IssueSeverity {
    Info,
    Warning,
    Error,
    Critical,
}

/// Alert rule
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertRule {
    pub rule_id: uuid::Uuid,
    pub name: String,
    pub condition: AlertCondition,
    pub severity: IssueSeverity,
    pub cooldown_minutes: u32,
    pub enabled: bool,
}

/// Alert condition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AlertCondition {
    /// Error rate above threshold
    ErrorRateAbove { threshold: f64 },
    /// Response time above threshold
    ResponseTimeAbove { threshold_ms: f64 },
    /// Volume below threshold
    VolumeBelow { threshold: u64 },
    /// No activity for duration
    NoActivity { minutes: u32 },
    /// Component unhealthy
    ComponentUnhealthy { component: String },
}

/// Pilot alert
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PilotAlert {
    pub alert_id: uuid::Uuid,
    pub pilot_id: PilotId,
    pub rule_id: uuid::Uuid,
    pub severity: IssueSeverity,
    pub message: String,
    pub triggered_at: DateTime<Utc>,
    pub acknowledged: bool,
    pub acknowledged_by: Option<String>,
    pub resolved: bool,
    pub resolved_at: Option<DateTime<Utc>>,
}

impl PilotMonitor {
    /// Create new monitor
    pub fn new() -> Self {
        Self {
            metrics: Arc::new(RwLock::new(HashMap::new())),
            health: Arc::new(RwLock::new(HashMap::new())),
            alert_rules: Arc::new(RwLock::new(Vec::new())),
            active_alerts: Arc::new(RwLock::new(Vec::new())),
            history: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Initialize monitoring for a pilot
    pub async fn init_pilot(&self, pilot_id: &str) {
        let mut metrics = self.metrics.write().await;
        metrics.insert(
            pilot_id.to_string(),
            PilotMetrics {
                updated_at: Utc::now(),
                ..Default::default()
            },
        );

        let mut health = self.health.write().await;
        health.insert(
            pilot_id.to_string(),
            HealthStatus {
                overall: Health::Unknown,
                components: HashMap::new(),
                last_check: Utc::now(),
                issues: vec![],
            },
        );

        info!(pilot_id = %pilot_id, "Initialized pilot monitoring");
    }

    /// Record API call
    pub async fn record_api_call(&self, pilot_id: &str, response_time_ms: f64, is_error: bool) {
        let mut metrics = self.metrics.write().await;
        if let Some(m) = metrics.get_mut(pilot_id) {
            m.total_api_calls += 1;
            m.api_calls_today += 1;
            m.last_activity = Some(Utc::now());
            m.updated_at = Utc::now();

            // Update rolling average response time
            let n = m.total_api_calls as f64;
            m.avg_response_time_ms = ((n - 1.0) * m.avg_response_time_ms + response_time_ms) / n;

            // Update P99 (simplified - just track max for now)
            if response_time_ms > m.p99_response_time_ms {
                m.p99_response_time_ms = response_time_ms;
            }

            // Update error rate
            if is_error {
                m.error_rate = (m.error_rate * (n - 1.0) + 1.0) / n;
            } else {
                m.error_rate = (m.error_rate * (n - 1.0)) / n;
            }
        }
    }

    /// Record trade
    pub async fn record_trade(&self, pilot_id: &str, volume: u64) {
        let mut metrics = self.metrics.write().await;
        if let Some(m) = metrics.get_mut(pilot_id) {
            m.total_trades += 1;
            m.trades_today += 1;
            m.total_volume += volume;
            m.volume_today += volume;
            m.last_activity = Some(Utc::now());
            m.updated_at = Utc::now();
        }
    }

    /// Update component health
    pub async fn update_component_health(&self, pilot_id: &str, component: ComponentHealth) {
        let mut health = self.health.write().await;
        if let Some(h) = health.get_mut(pilot_id) {
            h.components
                .insert(component.name.clone(), component.clone());
            h.last_check = Utc::now();

            // Recalculate overall health
            h.overall = self.calculate_overall_health(&h.components);

            // Add issue if unhealthy
            if component.status == Health::Unhealthy {
                h.issues.push(HealthIssue {
                    component: component.name,
                    severity: IssueSeverity::Error,
                    message: component
                        .message
                        .unwrap_or_else(|| "Component unhealthy".to_string()),
                    detected_at: Utc::now(),
                });
            }
        }
    }

    /// Calculate overall health from components
    fn calculate_overall_health(&self, components: &HashMap<String, ComponentHealth>) -> Health {
        if components.is_empty() {
            return Health::Unknown;
        }

        let mut unhealthy = 0;
        let mut degraded = 0;

        for c in components.values() {
            match c.status {
                Health::Unhealthy => unhealthy += 1,
                Health::Degraded => degraded += 1,
                _ => {}
            }
        }

        if unhealthy > 0 {
            Health::Unhealthy
        } else if degraded > 0 {
            Health::Degraded
        } else {
            Health::Healthy
        }
    }

    /// Get current metrics
    pub async fn get_metrics(&self, pilot_id: &str) -> Option<PilotMetrics> {
        let metrics = self.metrics.read().await;
        metrics.get(pilot_id).cloned()
    }

    /// Get health status
    pub async fn get_health(&self, pilot_id: &str) -> Option<HealthStatus> {
        let health = self.health.read().await;
        health.get(pilot_id).cloned()
    }

    /// Add alert rule
    pub async fn add_alert_rule(&self, rule: AlertRule) {
        let mut rules = self.alert_rules.write().await;
        rules.push(rule);
    }

    /// Check alerts for a pilot
    pub async fn check_alerts(&self, pilot_id: &str) -> Vec<PilotAlert> {
        let metrics = self.metrics.read().await;
        let health = self.health.read().await;
        let rules = self.alert_rules.read().await;

        let pilot_metrics = match metrics.get(pilot_id) {
            Some(m) => m,
            None => return vec![],
        };

        let pilot_health = health.get(pilot_id);
        let mut triggered = Vec::new();

        for rule in rules.iter().filter(|r| r.enabled) {
            let should_alert = match &rule.condition {
                AlertCondition::ErrorRateAbove { threshold } => {
                    pilot_metrics.error_rate > *threshold
                }
                AlertCondition::ResponseTimeAbove { threshold_ms } => {
                    pilot_metrics.avg_response_time_ms > *threshold_ms
                }
                AlertCondition::VolumeBelow { threshold } => {
                    pilot_metrics.volume_today < *threshold
                }
                AlertCondition::NoActivity { minutes } => {
                    if let Some(last) = pilot_metrics.last_activity {
                        let elapsed = (Utc::now() - last).num_minutes();
                        elapsed > *minutes as i64
                    } else {
                        true
                    }
                }
                AlertCondition::ComponentUnhealthy { component } => {
                    if let Some(h) = pilot_health {
                        h.components
                            .get(component)
                            .map(|c| c.status == Health::Unhealthy)
                            .unwrap_or(false)
                    } else {
                        false
                    }
                }
            };

            if should_alert {
                triggered.push(PilotAlert {
                    alert_id: uuid::Uuid::new_v4(),
                    pilot_id: pilot_id.to_string(),
                    rule_id: rule.rule_id,
                    severity: rule.severity,
                    message: format!("Alert: {}", rule.name),
                    triggered_at: Utc::now(),
                    acknowledged: false,
                    acknowledged_by: None,
                    resolved: false,
                    resolved_at: None,
                });
            }
        }

        if !triggered.is_empty() {
            let mut alerts = self.active_alerts.write().await;
            alerts.extend(triggered.clone());
            warn!(pilot_id = %pilot_id, count = triggered.len(), "Alerts triggered");
        }

        triggered
    }

    /// Take metric snapshot
    pub async fn take_snapshot(&self, pilot_id: &str) {
        let metrics = self.metrics.read().await;
        if let Some(m) = metrics.get(pilot_id) {
            let snapshot = MetricSnapshot {
                timestamp: Utc::now(),
                api_calls: m.api_calls_today,
                trades: m.trades_today,
                volume: m.volume_today,
                response_time_ms: m.avg_response_time_ms,
                error_rate: m.error_rate,
            };

            let mut history = self.history.write().await;
            history
                .entry(pilot_id.to_string())
                .or_insert_with(Vec::new)
                .push(snapshot);

            debug!(pilot_id = %pilot_id, "Metric snapshot taken");
        }
    }

    /// Reset daily metrics
    pub async fn reset_daily_metrics(&self, pilot_id: &str) {
        let mut metrics = self.metrics.write().await;
        if let Some(m) = metrics.get_mut(pilot_id) {
            m.api_calls_today = 0;
            m.trades_today = 0;
            m.volume_today = 0;
            m.updated_at = Utc::now();
        }
    }

    /// Get metric history
    pub async fn get_history(&self, pilot_id: &str) -> Vec<MetricSnapshot> {
        let history = self.history.read().await;
        history.get(pilot_id).cloned().unwrap_or_default()
    }

    /// Get active alerts
    pub async fn get_active_alerts(&self, pilot_id: Option<&str>) -> Vec<PilotAlert> {
        let alerts = self.active_alerts.read().await;
        match pilot_id {
            Some(id) => alerts
                .iter()
                .filter(|a| a.pilot_id == id && !a.resolved)
                .cloned()
                .collect(),
            None => alerts.iter().filter(|a| !a.resolved).cloned().collect(),
        }
    }

    /// Acknowledge alert
    pub async fn acknowledge_alert(&self, alert_id: uuid::Uuid, by: &str) -> Result<()> {
        let mut alerts = self.active_alerts.write().await;
        for alert in alerts.iter_mut() {
            if alert.alert_id == alert_id {
                alert.acknowledged = true;
                alert.acknowledged_by = Some(by.to_string());
                return Ok(());
            }
        }
        anyhow::bail!("Alert not found: {}", alert_id)
    }

    /// Resolve alert
    pub async fn resolve_alert(&self, alert_id: uuid::Uuid) -> Result<()> {
        let mut alerts = self.active_alerts.write().await;
        for alert in alerts.iter_mut() {
            if alert.alert_id == alert_id {
                alert.resolved = true;
                alert.resolved_at = Some(Utc::now());
                return Ok(());
            }
        }
        anyhow::bail!("Alert not found: {}", alert_id)
    }

    /// Generate dashboard data
    pub async fn generate_dashboard(&self, pilot_id: &str) -> Option<DashboardData> {
        let metrics = self.get_metrics(pilot_id).await?;
        let health = self.get_health(pilot_id).await?;
        let history = self.get_history(pilot_id).await;
        let alerts = self.get_active_alerts(Some(pilot_id)).await;

        Some(DashboardData {
            pilot_id: pilot_id.to_string(),
            metrics,
            health,
            history,
            active_alerts: alerts,
            generated_at: Utc::now(),
        })
    }
}

impl Default for PilotMonitor {
    fn default() -> Self {
        Self::new()
    }
}

/// Dashboard data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardData {
    pub pilot_id: PilotId,
    pub metrics: PilotMetrics,
    pub health: HealthStatus,
    pub history: Vec<MetricSnapshot>,
    pub active_alerts: Vec<PilotAlert>,
    pub generated_at: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_monitor_creation() {
        let monitor = PilotMonitor::new();
        let metrics = monitor.get_metrics("test").await;
        assert!(metrics.is_none());
    }

    #[tokio::test]
    async fn test_init_pilot() {
        let monitor = PilotMonitor::new();
        monitor.init_pilot("PILOT-001").await;

        let metrics = monitor.get_metrics("PILOT-001").await;
        assert!(metrics.is_some());

        let health = monitor.get_health("PILOT-001").await;
        assert!(health.is_some());
    }

    #[tokio::test]
    async fn test_record_api_call() {
        let monitor = PilotMonitor::new();
        monitor.init_pilot("PILOT-001").await;

        monitor.record_api_call("PILOT-001", 50.0, false).await;
        monitor.record_api_call("PILOT-001", 100.0, true).await;

        let metrics = monitor.get_metrics("PILOT-001").await.unwrap();
        assert_eq!(metrics.total_api_calls, 2);
        assert!(metrics.error_rate > 0.0);
        assert!(metrics.avg_response_time_ms > 0.0);
    }

    #[tokio::test]
    async fn test_record_trade() {
        let monitor = PilotMonitor::new();
        monitor.init_pilot("PILOT-001").await;

        monitor.record_trade("PILOT-001", 1000).await;
        monitor.record_trade("PILOT-001", 2000).await;

        let metrics = monitor.get_metrics("PILOT-001").await.unwrap();
        assert_eq!(metrics.total_trades, 2);
        assert_eq!(metrics.total_volume, 3000);
    }

    #[tokio::test]
    async fn test_update_component_health() {
        let monitor = PilotMonitor::new();
        monitor.init_pilot("PILOT-001").await;

        monitor
            .update_component_health(
                "PILOT-001",
                ComponentHealth {
                    name: "API".to_string(),
                    status: Health::Healthy,
                    latency_ms: Some(50.0),
                    message: None,
                },
            )
            .await;

        let health = monitor.get_health("PILOT-001").await.unwrap();
        assert_eq!(health.overall, Health::Healthy);
    }

    #[tokio::test]
    async fn test_alert_rules() {
        let monitor = PilotMonitor::new();
        monitor.init_pilot("PILOT-001").await;

        let rule = AlertRule {
            rule_id: uuid::Uuid::new_v4(),
            name: "High Error Rate".to_string(),
            condition: AlertCondition::ErrorRateAbove { threshold: 0.05 },
            severity: IssueSeverity::Critical,
            cooldown_minutes: 5,
            enabled: true,
        };

        monitor.add_alert_rule(rule).await;

        // Trigger high error rate
        for _ in 0..10 {
            monitor.record_api_call("PILOT-001", 50.0, true).await;
        }

        let alerts = monitor.check_alerts("PILOT-001").await;
        assert!(!alerts.is_empty());
    }

    #[tokio::test]
    async fn test_snapshot() {
        let monitor = PilotMonitor::new();
        monitor.init_pilot("PILOT-001").await;

        monitor.record_trade("PILOT-001", 1000).await;
        monitor.take_snapshot("PILOT-001").await;

        let history = monitor.get_history("PILOT-001").await;
        assert_eq!(history.len(), 1);
    }

    #[tokio::test]
    async fn test_dashboard_generation() {
        let monitor = PilotMonitor::new();
        monitor.init_pilot("PILOT-001").await;
        monitor.record_trade("PILOT-001", 1000).await;

        let dashboard = monitor.generate_dashboard("PILOT-001").await.unwrap();
        assert_eq!(dashboard.pilot_id, "PILOT-001");
        assert_eq!(dashboard.metrics.total_trades, 1);
    }
}
