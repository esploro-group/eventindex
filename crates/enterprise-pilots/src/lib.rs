//! Enterprise Pilot Infrastructure
//!
//! Manages enterprise customer pilot deployments including:
//! - Pilot environment setup and configuration
//! - Customer-specific surface configuration
//! - Real-time monitoring and dashboards
//! - Performance metrics collection
//! - User feedback integration
//! - Success criteria tracking
//! - Pilot-to-production migration
//!
//! # Architecture
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────────┐
//! │                    Enterprise Pilot System                       │
//! ├─────────────────────────────────────────────────────────────────┤
//! │  ┌─────────────────┐  ┌─────────────────┐  ┌─────────────────┐ │
//! │  │ Pilot Manager   │  │ Success Tracker │  │   Migration     │ │
//! │  │                 │  │                 │  │   Planner       │ │
//! │  └────────┬────────┘  └────────┬────────┘  └────────┬────────┘ │
//! │           │                    │                    │          │
//! │  ┌────────┴────────────────────┴────────────────────┴────────┐ │
//! │  │                    Monitoring System                       │ │
//! │  │  (Metrics | Health | Alerts | Dashboards)                  │ │
//! │  └────────┬────────────────────┬────────────────────┬────────┘ │
//! │           │                    │                    │          │
//! │  ┌────────┴────────┐  ┌────────┴────────┐  ┌───────┴────────┐ │
//! │  │ Customer Env    │  │   Feedback      │  │   Reporting    │ │
//! │  │ Isolation       │  │   System        │  │   Engine       │ │
//! │  └─────────────────┘  └─────────────────┘  └────────────────┘ │
//! └─────────────────────────────────────────────────────────────────┘
//! ```

pub mod monitoring;
pub mod types;

pub use monitoring::{DashboardData, PilotMetrics, PilotMonitor};
pub use types::*;

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::info;

/// Enterprise Pilot Manager
pub struct PilotManager {
    /// All pilots
    pilots: Arc<RwLock<HashMap<PilotId, EnterprisePilot>>>,
    /// Monitoring system
    monitor: Arc<PilotMonitor>,
    /// Feedback repository
    feedback: Arc<RwLock<Vec<PilotFeedback>>>,
    /// Migration plans
    migrations: Arc<RwLock<HashMap<PilotId, MigrationPlan>>>,
    /// Manager configuration
    config: PilotManagerConfig,
}

/// Manager configuration
#[derive(Debug, Clone)]
pub struct PilotManagerConfig {
    /// Maximum concurrent pilots
    pub max_pilots: usize,
    /// Default pilot duration (days)
    pub default_duration_days: u32,
    /// Enable auto-monitoring
    pub auto_monitoring: bool,
    /// Alert check interval (seconds)
    pub alert_check_interval_secs: u64,
}

impl Default for PilotManagerConfig {
    fn default() -> Self {
        Self {
            max_pilots: 50,
            default_duration_days: 90,
            auto_monitoring: true,
            alert_check_interval_secs: 60,
        }
    }
}

impl PilotManager {
    /// Create new pilot manager
    pub fn new(config: PilotManagerConfig) -> Self {
        Self {
            pilots: Arc::new(RwLock::new(HashMap::new())),
            monitor: Arc::new(PilotMonitor::new()),
            feedback: Arc::new(RwLock::new(Vec::new())),
            migrations: Arc::new(RwLock::new(HashMap::new())),
            config,
        }
    }

    /// Create a new pilot
    pub async fn create_pilot(&self, pilot: EnterprisePilot) -> Result<()> {
        let count = self.pilots.read().await.len();
        if count >= self.config.max_pilots {
            anyhow::bail!("Maximum pilots ({}) reached", self.config.max_pilots);
        }

        let pilot_id = pilot.pilot_id.clone();

        // Initialize monitoring
        self.monitor.init_pilot(&pilot_id).await;

        // Store pilot
        let mut pilots = self.pilots.write().await;
        pilots.insert(pilot_id.clone(), pilot);

        info!(pilot_id = %pilot_id, "Created enterprise pilot");

        Ok(())
    }

    /// Get a pilot
    pub async fn get_pilot(&self, pilot_id: &str) -> Option<EnterprisePilot> {
        let pilots = self.pilots.read().await;
        pilots.get(pilot_id).cloned()
    }

    /// Get all pilots
    pub async fn get_all_pilots(&self) -> Vec<EnterprisePilot> {
        let pilots = self.pilots.read().await;
        pilots.values().cloned().collect()
    }

    /// Get active pilots
    pub async fn get_active_pilots(&self) -> Vec<EnterprisePilot> {
        let pilots = self.pilots.read().await;
        pilots
            .values()
            .filter(|p| p.status == PilotStatus::Active || p.status == PilotStatus::Extended)
            .cloned()
            .collect()
    }

    /// Update pilot status
    pub async fn update_status(&self, pilot_id: &str, new_status: PilotStatus) -> Result<()> {
        let mut pilots = self.pilots.write().await;
        let pilot = pilots
            .get_mut(pilot_id)
            .ok_or_else(|| anyhow::anyhow!("Pilot not found: {}", pilot_id))?;

        pilot.status = new_status;
        pilot.updated_at = Utc::now();

        info!(pilot_id = %pilot_id, status = ?new_status, "Updated pilot status");

        Ok(())
    }

    /// Extend pilot
    pub async fn extend_pilot(&self, pilot_id: &str, new_end_date: NaiveDate) -> Result<()> {
        let mut pilots = self.pilots.write().await;
        let pilot = pilots
            .get_mut(pilot_id)
            .ok_or_else(|| anyhow::anyhow!("Pilot not found: {}", pilot_id))?;

        if !pilot.schedule.extension_allowed {
            anyhow::bail!("Extensions not allowed for this pilot");
        }

        if pilot.schedule.extension_count >= pilot.schedule.max_extensions {
            anyhow::bail!("Maximum extensions reached");
        }

        pilot.schedule.end_date = new_end_date;
        pilot.schedule.extension_count += 1;
        pilot.status = PilotStatus::Extended;
        pilot.updated_at = Utc::now();

        info!(
            pilot_id = %pilot_id,
            new_end_date = %new_end_date,
            extension = pilot.schedule.extension_count,
            "Extended pilot"
        );

        Ok(())
    }

    /// Add surface to pilot
    pub async fn add_surface(&self, pilot_id: &str, surface: PilotSurface) -> Result<()> {
        let mut pilots = self.pilots.write().await;
        let pilot = pilots
            .get_mut(pilot_id)
            .ok_or_else(|| anyhow::anyhow!("Pilot not found: {}", pilot_id))?;

        pilot.surfaces.push(surface.clone());
        pilot.updated_at = Utc::now();

        info!(
            pilot_id = %pilot_id,
            surface_id = %surface.surface_id,
            "Added surface to pilot"
        );

        Ok(())
    }

    /// Submit feedback
    pub async fn submit_feedback(&self, feedback: PilotFeedback) -> Result<()> {
        // Verify pilot exists
        let pilots = self.pilots.read().await;
        if !pilots.contains_key(&feedback.pilot_id) {
            anyhow::bail!("Pilot not found: {}", feedback.pilot_id);
        }
        drop(pilots);

        let mut all_feedback = self.feedback.write().await;
        all_feedback.push(feedback.clone());

        info!(
            pilot_id = %feedback.pilot_id,
            feedback_type = ?feedback.feedback_type,
            "Feedback submitted"
        );

        Ok(())
    }

    /// Get feedback for pilot
    pub async fn get_feedback(&self, pilot_id: &str) -> Vec<PilotFeedback> {
        let feedback = self.feedback.read().await;
        feedback
            .iter()
            .filter(|f| f.pilot_id == pilot_id)
            .cloned()
            .collect()
    }

    /// Update milestone
    pub async fn update_milestone(
        &self,
        pilot_id: &str,
        milestone_id: uuid::Uuid,
        status: MilestoneStatus,
    ) -> Result<()> {
        let mut pilots = self.pilots.write().await;
        let pilot = pilots
            .get_mut(pilot_id)
            .ok_or_else(|| anyhow::anyhow!("Pilot not found: {}", pilot_id))?;

        for milestone in &mut pilot.success_criteria.milestones {
            if milestone.milestone_id == milestone_id {
                milestone.status = status;
                if status == MilestoneStatus::Completed {
                    milestone.completed_at = Some(Utc::now());
                }
                pilot.updated_at = Utc::now();

                info!(
                    pilot_id = %pilot_id,
                    milestone = %milestone.name,
                    status = ?status,
                    "Updated milestone"
                );

                return Ok(());
            }
        }

        anyhow::bail!("Milestone not found: {}", milestone_id)
    }

    /// Update success metric
    pub async fn update_metric(&self, pilot_id: &str, metric_name: &str, value: f64) -> Result<()> {
        let mut pilots = self.pilots.write().await;
        let pilot = pilots
            .get_mut(pilot_id)
            .ok_or_else(|| anyhow::anyhow!("Pilot not found: {}", pilot_id))?;

        for metric in &mut pilot.success_criteria.metrics {
            if metric.name == metric_name {
                metric.current_value = value;
                pilot.updated_at = Utc::now();
                return Ok(());
            }
        }

        anyhow::bail!("Metric not found: {}", metric_name)
    }

    /// Calculate success score
    pub async fn calculate_success_score(&self, pilot_id: &str) -> Result<SuccessScore> {
        let pilots = self.pilots.read().await;
        let pilot = pilots
            .get(pilot_id)
            .ok_or_else(|| anyhow::anyhow!("Pilot not found: {}", pilot_id))?;

        let mut total_score = 0.0;
        let mut total_weight = 0.0;
        let mut metric_scores = Vec::new();

        for metric in &pilot.success_criteria.metrics {
            let achievement = if metric.target_value > 0.0 {
                (metric.current_value / metric.target_value).min(1.0)
            } else {
                0.0
            };

            total_score += achievement * metric.weight;
            total_weight += metric.weight;

            metric_scores.push(MetricScore {
                name: metric.name.clone(),
                target: metric.target_value,
                current: metric.current_value,
                achievement_pct: achievement * 100.0,
                weight: metric.weight,
            });
        }

        let overall = if total_weight > 0.0 {
            (total_score / total_weight) * 100.0
        } else {
            0.0
        };

        // Check milestones
        let completed_milestones = pilot
            .success_criteria
            .milestones
            .iter()
            .filter(|m| m.status == MilestoneStatus::Completed)
            .count();
        let total_milestones = pilot.success_criteria.milestones.len();

        Ok(SuccessScore {
            pilot_id: pilot_id.to_string(),
            overall_score: overall,
            metric_scores,
            milestones_completed: completed_milestones,
            milestones_total: total_milestones,
            ready_for_conversion: self.check_conversion_ready(pilot),
            calculated_at: Utc::now(),
        })
    }

    /// Check if pilot is ready for conversion
    fn check_conversion_ready(&self, pilot: &EnterprisePilot) -> bool {
        let criteria = &pilot.success_criteria.conversion_criteria;

        // Check volume
        let total_volume: u64 = 0; // Would come from metrics
        if total_volume < criteria.min_volume {
            return false;
        }

        // Check required milestones
        for required in &criteria.required_milestones {
            let completed = pilot
                .success_criteria
                .milestones
                .iter()
                .any(|m| &m.name == required && m.status == MilestoneStatus::Completed);
            if !completed {
                return false;
            }
        }

        true
    }

    /// Create migration plan
    pub async fn create_migration_plan(&self, pilot_id: &str, plan: MigrationPlan) -> Result<()> {
        // Verify pilot exists
        let pilots = self.pilots.read().await;
        if !pilots.contains_key(pilot_id) {
            anyhow::bail!("Pilot not found: {}", pilot_id);
        }
        drop(pilots);

        let mut migrations = self.migrations.write().await;
        migrations.insert(pilot_id.to_string(), plan.clone());

        info!(
            pilot_id = %pilot_id,
            target_date = %plan.target_date,
            "Created migration plan"
        );

        Ok(())
    }

    /// Get migration plan
    pub async fn get_migration_plan(&self, pilot_id: &str) -> Option<MigrationPlan> {
        let migrations = self.migrations.read().await;
        migrations.get(pilot_id).cloned()
    }

    /// Get monitoring system
    pub fn monitor(&self) -> &Arc<PilotMonitor> {
        &self.monitor
    }

    /// Generate pilot report
    pub async fn generate_report(&self, pilot_id: &str) -> Result<PilotReport> {
        let pilot = self
            .get_pilot(pilot_id)
            .await
            .ok_or_else(|| anyhow::anyhow!("Pilot not found: {}", pilot_id))?;

        let dashboard = self.monitor.generate_dashboard(pilot_id).await;
        let feedback = self.get_feedback(pilot_id).await;
        let success_score = self.calculate_success_score(pilot_id).await?;
        let migration = self.get_migration_plan(pilot_id).await;

        Ok(PilotReport {
            pilot,
            dashboard,
            feedback_summary: FeedbackSummary {
                total_feedback: feedback.len(),
                open_issues: feedback
                    .iter()
                    .filter(|f| f.status != FeedbackStatus::Resolved)
                    .count(),
                by_type: feedback.iter().fold(HashMap::new(), |mut acc, f| {
                    *acc.entry(format!("{:?}", f.feedback_type)).or_insert(0) += 1;
                    acc
                }),
            },
            success_score,
            migration_plan: migration,
            generated_at: Utc::now(),
        })
    }
}

impl Default for PilotManager {
    fn default() -> Self {
        Self::new(PilotManagerConfig::default())
    }
}

/// Success score
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuccessScore {
    pub pilot_id: PilotId,
    pub overall_score: f64,
    pub metric_scores: Vec<MetricScore>,
    pub milestones_completed: usize,
    pub milestones_total: usize,
    pub ready_for_conversion: bool,
    pub calculated_at: DateTime<Utc>,
}

/// Individual metric score
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricScore {
    pub name: String,
    pub target: f64,
    pub current: f64,
    pub achievement_pct: f64,
    pub weight: f64,
}

/// Pilot report
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PilotReport {
    pub pilot: EnterprisePilot,
    pub dashboard: Option<DashboardData>,
    pub feedback_summary: FeedbackSummary,
    pub success_score: SuccessScore,
    pub migration_plan: Option<MigrationPlan>,
    pub generated_at: DateTime<Utc>,
}

/// Feedback summary
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedbackSummary {
    pub total_feedback: usize,
    pub open_issues: usize,
    pub by_type: HashMap<String, usize>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_pilot(id: &str) -> EnterprisePilot {
        EnterprisePilot {
            pilot_id: id.to_string(),
            customer: CustomerInfo {
                customer_id: "CUST-001".to_string(),
                company_name: "Test Corp".to_string(),
                industry: Industry::Pharmaceutical,
                primary_contact: ContactInfo {
                    name: "John Doe".to_string(),
                    email: "john@test.com".to_string(),
                    phone: None,
                    role: "CEO".to_string(),
                },
                technical_contact: ContactInfo {
                    name: "Jane Smith".to_string(),
                    email: "jane@test.com".to_string(),
                    phone: None,
                    role: "CTO".to_string(),
                },
                tier: CustomerTier::Enterprise,
                regulatory_requirements: vec![RegulatoryRequirement::SOC2],
            },
            environment: PilotEnvironment {
                environment_id: "ENV-001".to_string(),
                env_type: EnvironmentType::Staging,
                api_endpoint: "https://api.test.com".to_string(),
                ws_endpoint: None,
                auth_config: AuthConfig {
                    api_key: "test-key".to_string(),
                    api_secret_hash: "hash".to_string(),
                    allowed_ips: vec![],
                    oauth_client_id: None,
                    sso_config: None,
                },
                rate_limits: RateLimits::default(),
                data_retention_days: 90,
                isolation: IsolationLevel::Shared,
            },
            surfaces: vec![],
            success_criteria: SuccessCriteria {
                metrics: vec![SuccessMetric {
                    name: "Volume".to_string(),
                    metric_type: MetricType::Volume,
                    target_value: 100000.0,
                    current_value: 0.0,
                    weight: 1.0,
                }],
                milestones: vec![Milestone {
                    milestone_id: uuid::Uuid::new_v4(),
                    name: "Kickoff".to_string(),
                    description: "Initial kickoff".to_string(),
                    target_date: NaiveDate::from_ymd_opt(2024, 1, 15).unwrap(),
                    status: MilestoneStatus::Pending,
                    completed_at: None,
                }],
                conversion_criteria: ConversionCriteria {
                    min_volume: 50000,
                    min_trades: 100,
                    min_active_days: 30,
                    required_milestones: vec!["Kickoff".to_string()],
                    min_nps: Some(7),
                },
            },
            schedule: PilotSchedule {
                start_date: NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
                end_date: NaiveDate::from_ymd_opt(2024, 3, 31).unwrap(),
                extension_allowed: true,
                max_extensions: 2,
                extension_count: 0,
                review_dates: vec![],
            },
            status: PilotStatus::Active,
            support_team: SupportTeam {
                account_exec: "AE Name".to_string(),
                solutions_engineer: "SE Name".to_string(),
                csm: "CSM Name".to_string(),
                tech_support: None,
            },
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[tokio::test]
    async fn test_pilot_manager_creation() {
        let manager = PilotManager::new(PilotManagerConfig::default());
        let pilots = manager.get_all_pilots().await;
        assert!(pilots.is_empty());
    }

    #[tokio::test]
    async fn test_create_pilot() {
        let manager = PilotManager::new(PilotManagerConfig::default());
        let pilot = create_test_pilot("PILOT-001");

        manager.create_pilot(pilot).await.unwrap();

        let retrieved = manager.get_pilot("PILOT-001").await.unwrap();
        assert_eq!(retrieved.pilot_id, "PILOT-001");
    }

    #[tokio::test]
    async fn test_update_status() {
        let manager = PilotManager::new(PilotManagerConfig::default());
        let pilot = create_test_pilot("PILOT-001");

        manager.create_pilot(pilot).await.unwrap();
        manager
            .update_status("PILOT-001", PilotStatus::Evaluating)
            .await
            .unwrap();

        let retrieved = manager.get_pilot("PILOT-001").await.unwrap();
        assert_eq!(retrieved.status, PilotStatus::Evaluating);
    }

    #[tokio::test]
    async fn test_extend_pilot() {
        let manager = PilotManager::new(PilotManagerConfig::default());
        let pilot = create_test_pilot("PILOT-001");

        manager.create_pilot(pilot).await.unwrap();

        let new_end = NaiveDate::from_ymd_opt(2024, 6, 30).unwrap();
        manager.extend_pilot("PILOT-001", new_end).await.unwrap();

        let retrieved = manager.get_pilot("PILOT-001").await.unwrap();
        assert_eq!(retrieved.schedule.end_date, new_end);
        assert_eq!(retrieved.schedule.extension_count, 1);
        assert_eq!(retrieved.status, PilotStatus::Extended);
    }

    #[tokio::test]
    async fn test_submit_feedback() {
        let manager = PilotManager::new(PilotManagerConfig::default());
        let pilot = create_test_pilot("PILOT-001");
        manager.create_pilot(pilot).await.unwrap();

        let feedback = PilotFeedback {
            feedback_id: uuid::Uuid::new_v4(),
            pilot_id: "PILOT-001".to_string(),
            submitter: "john@test.com".to_string(),
            feedback_type: FeedbackType::FeatureRequest,
            category: FeedbackCategory::API,
            content: "Need more endpoints".to_string(),
            priority: FeedbackPriority::Medium,
            status: FeedbackStatus::New,
            submitted_at: Utc::now(),
            resolved_at: None,
            resolution_notes: None,
        };

        manager.submit_feedback(feedback).await.unwrap();

        let retrieved = manager.get_feedback("PILOT-001").await;
        assert_eq!(retrieved.len(), 1);
    }

    #[tokio::test]
    async fn test_calculate_success_score() {
        let manager = PilotManager::new(PilotManagerConfig::default());
        let mut pilot = create_test_pilot("PILOT-001");

        // Update metric value
        pilot.success_criteria.metrics[0].current_value = 50000.0;
        manager.create_pilot(pilot).await.unwrap();

        let score = manager.calculate_success_score("PILOT-001").await.unwrap();

        // 50% achievement
        assert!((score.overall_score - 50.0).abs() < 1.0);
    }

    #[tokio::test]
    async fn test_generate_report() {
        let manager = PilotManager::new(PilotManagerConfig::default());
        let pilot = create_test_pilot("PILOT-001");
        manager.create_pilot(pilot).await.unwrap();

        let report = manager.generate_report("PILOT-001").await.unwrap();

        assert_eq!(report.pilot.pilot_id, "PILOT-001");
        assert!(report.success_score.overall_score >= 0.0);
    }
}
