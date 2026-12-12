use anyhow::Result;
use async_trait::async_trait;
use eventindex_shared::{HealthStatus, Module};
use sqlx::PgPool;
use tracing::info;

pub mod export;
pub mod reports;
pub mod schemas;

pub use export::*;
pub use reports::*;
pub use schemas::*;

/// Configuration for the Reporting module
#[derive(Debug, Clone)]
pub struct ReportingConfig {
    /// Database connection URL
    pub database_url: String,
    /// Reporting thresholds
    pub thresholds: ReportingThresholds,
    /// Export directory
    pub export_dir: String,
}

impl Default for ReportingConfig {
    fn default() -> Self {
        Self {
            database_url: "postgres://localhost/eventindex".to_string(),
            thresholds: ReportingThresholds::default(),
            export_dir: "./reports".to_string(),
        }
    }
}

/// Reporting module for CFTC compliance reports
pub struct ReportingModule {
    name: String,
    running: bool,
    config: ReportingConfig,
    pool: Option<PgPool>,
}

impl ReportingModule {
    pub fn new() -> Self {
        Self {
            name: "reporting".to_string(),
            running: false,
            config: ReportingConfig::default(),
            pool: None,
        }
    }

    pub fn with_config(config: ReportingConfig) -> Self {
        Self {
            name: "reporting".to_string(),
            running: false,
            config,
            pool: None,
        }
    }

    /// Get a report generator instance
    pub fn generator(&self) -> Option<ReportGenerator> {
        self.pool
            .clone()
            .map(|p| ReportGenerator::with_thresholds(p, self.config.thresholds.clone()))
    }

    /// Get the export directory
    pub fn export_dir(&self) -> &str {
        &self.config.export_dir
    }
}

impl Default for ReportingModule {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Module for ReportingModule {
    fn name(&self) -> &str {
        &self.name
    }

    async fn start(&mut self) -> Result<()> {
        info!("Starting Reporting module");

        // Connect to database
        let pool = PgPool::connect(&self.config.database_url).await?;
        self.pool = Some(pool.clone());

        // Initialize schema
        let generator = ReportGenerator::new(pool);
        generator.initialize_schema().await?;

        // Create export directory if it doesn't exist
        std::fs::create_dir_all(&self.config.export_dir)?;

        self.running = true;
        info!("Reporting module started");
        Ok(())
    }

    async fn stop(&mut self) -> Result<()> {
        info!("Stopping Reporting module");

        if let Some(pool) = self.pool.take() {
            pool.close().await;
        }

        self.running = false;
        info!("Reporting module stopped");
        Ok(())
    }

    async fn health_check(&self) -> Result<HealthStatus> {
        if !self.running {
            return Ok(HealthStatus {
                is_healthy: false,
                message: "Reporting module is stopped".to_string(),
            });
        }

        // Check database connectivity
        if let Some(pool) = &self.pool {
            match sqlx::query("SELECT 1").fetch_one(pool).await {
                Ok(_) => {
                    // Get stats
                    let generator = ReportGenerator::new(pool.clone());
                    match generator.get_stats().await {
                        Ok(stats) => Ok(HealthStatus {
                            is_healthy: true,
                            message: format!(
                                "Reporting running: {} CA, {} PCR, {} LTR records, {} unresolved",
                                stats.total_compliance_activities,
                                stats.total_position_reports,
                                stats.total_large_trader_reports,
                                stats.unresolved_activities
                            ),
                        }),
                        Err(e) => Ok(HealthStatus {
                            is_healthy: false,
                            message: format!("Failed to get stats: {}", e),
                        }),
                    }
                }
                Err(e) => Ok(HealthStatus {
                    is_healthy: false,
                    message: format!("Database connection failed: {}", e),
                }),
            }
        } else {
            Ok(HealthStatus {
                is_healthy: false,
                message: "No database connection".to_string(),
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
    use chrono::NaiveDate;

    #[test]
    fn test_reporting_config_default() {
        let config = ReportingConfig::default();
        assert_eq!(config.thresholds.large_trader_notional_threshold, 100_000.0);
        assert_eq!(config.export_dir, "./reports");
    }

    #[test]
    fn test_reporting_module_creation() {
        let module = ReportingModule::new();
        assert_eq!(module.name(), "reporting");
        assert!(!module.is_running());
    }

    #[test]
    fn test_compliance_activity_workflow() {
        // Test creating and serializing a compliance activity
        let activity = ComplianceActivity::new(
            "FDA-APPROVAL-2025",
            "HEDGE-PHARMA-001",
            ComplianceActivityType::MnpiViolation,
            Some(serde_json::json!({
                "violation_details": "Trading during blackout period",
                "trade_id": "TRD-12345",
                "blocked_at": "2025-01-15T10:30:00Z"
            })),
        );

        assert_eq!(activity.surface_id, "FDA-APPROVAL-2025");
        assert_eq!(activity.activity_type, "MNPI_VIOLATION");
        assert!(activity.resolved_at.is_none());

        // Test serialization
        let json = serde_json::to_string(&activity).unwrap();
        assert!(json.contains("MNPI_VIOLATION"));
    }

    #[test]
    fn test_position_concentration_workflow() {
        let pcr = PositionConcentration::new(
            NaiveDate::from_ymd_opt(2025, 1, 15).unwrap(),
            "EPA-CARBON-2025",
            "HEDGE-ENERGY-001",
            10_000,
            500_000.0,
            25.5,
        );

        assert_eq!(pcr.surface_id, "EPA-CARBON-2025");
        assert_eq!(pcr.position_size, 10_000);
    }

    #[test]
    fn test_large_trader_workflow() {
        let surfaces = vec![
            SurfaceTraded {
                surface_id: "FDA-APPROVAL-2025".to_string(),
                position_size: 5000,
                notional_value: 250_000.0,
                trade_count: 45,
            },
            SurfaceTraded {
                surface_id: "EPA-CARBON-2025".to_string(),
                position_size: 3000,
                notional_value: 150_000.0,
                trade_count: 30,
            },
        ];

        let ltr = LargeTraderReport::new(
            NaiveDate::from_ymd_opt(2025, 1, 15).unwrap(),
            "HEDGE-MEGACORP-001",
            surfaces.clone(),
            400_000.0,
            250_000.0,
            75,
        );

        assert_eq!(ltr.trader_id, "HEDGE-MEGACORP-001");
        assert_eq!(ltr.trade_count, 75);

        let parsed_surfaces = ltr.get_surfaces();
        assert_eq!(parsed_surfaces.len(), 2);
    }

    #[test]
    fn test_export_csv() {
        let activities = vec![ComplianceActivity::new(
            "SURFACE-TEST",
            "HEDGER-TEST",
            ComplianceActivityType::GeofenceBlock,
            Some(serde_json::json!({"country": "UK", "reason": "Retail not permitted"})),
        )];

        let csv = ReportExporter::activities_to_csv(&activities).unwrap();
        assert!(csv.contains("SURFACE-TEST"));
        assert!(csv.contains("GEOFENCE_BLOCK"));
    }

    #[test]
    fn test_export_json() {
        let concentrations = vec![PositionConcentration::new(
            NaiveDate::from_ymd_opt(2025, 1, 15).unwrap(),
            "SURFACE-TEST",
            "HEDGER-TEST",
            1000,
            50000.0,
            5.0,
        )];

        let json = ReportExporter::concentrations_to_json(&concentrations).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["report_type"], "Position Concentration Report (PCR)");
        assert_eq!(parsed["record_count"], 1);
    }

    #[test]
    fn test_export_xml() {
        let traders = vec![LargeTraderReport::new(
            NaiveDate::from_ymd_opt(2025, 1, 15).unwrap(),
            "TRADER-TEST",
            vec![],
            100000.0,
            100000.0,
            10,
        )];

        let xml = ReportExporter::traders_to_xml(&traders).unwrap();
        assert!(xml.contains("<?xml version="));
        assert!(xml.contains("<LargeTraderReport>"));
        assert!(xml.contains("<TraderId>TRADER-TEST</TraderId>"));
    }

    #[test]
    fn test_filename_generation() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 15).unwrap();

        let ca_file =
            generate_report_filename(ReportType::ComplianceActivity, date, ExportFormat::Csv);
        assert_eq!(ca_file, "eventindex_ca_20250115.csv");

        let pcr_file =
            generate_report_filename(ReportType::PositionConcentration, date, ExportFormat::Json);
        assert_eq!(pcr_file, "eventindex_pcr_20250115.json");

        let ltr_file = generate_report_filename(ReportType::LargeTrader, date, ExportFormat::Xml);
        assert_eq!(ltr_file, "eventindex_ltr_20250115.xml");
    }

    #[test]
    fn test_activity_types() {
        // Test all activity type conversions
        let types = vec![
            (ComplianceActivityType::MnpiViolation, "MNPI_VIOLATION"),
            (ComplianceActivityType::GeofenceBlock, "GEOFENCE_BLOCK"),
            (
                ComplianceActivityType::PositionLimitBreach,
                "POSITION_LIMIT_BREACH",
            ),
            (ComplianceActivityType::TaxonomyBlock, "TAXONOMY_BLOCK"),
            (
                ComplianceActivityType::ManipulationSuspect,
                "MANIPULATION_SUSPECT",
            ),
            (
                ComplianceActivityType::WashTradeDetected,
                "WASH_TRADE_DETECTED",
            ),
            (
                ComplianceActivityType::SpoofingDetected,
                "SPOOFING_DETECTED",
            ),
            (ComplianceActivityType::OrderRejected, "ORDER_REJECTED"),
            (
                ComplianceActivityType::SurfaceNotApproved,
                "SURFACE_NOT_APPROVED",
            ),
            (
                ComplianceActivityType::AttestationExpired,
                "ATTESTATION_EXPIRED",
            ),
        ];

        for (activity_type, expected_str) in types {
            assert_eq!(activity_type.as_str(), expected_str);
            assert_eq!(
                ComplianceActivityType::from_str(expected_str),
                Some(activity_type)
            );
        }
    }
}
