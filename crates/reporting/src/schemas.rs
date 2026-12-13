use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

/// SQL schema definitions for CFTC compliance reporting
pub const SCHEMA_SQL: &str = r#"
-- CA (Compliance Activity) Reports
CREATE TABLE IF NOT EXISTS compliance_activities (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    timestamp TIMESTAMPTZ NOT NULL,
    surface_id VARCHAR(64) NOT NULL,
    hedger_id VARCHAR(64) NOT NULL,
    activity_type VARCHAR(32) NOT NULL,
    details JSONB,
    resolved_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_ca_timestamp ON compliance_activities(timestamp);
CREATE INDEX IF NOT EXISTS idx_ca_surface ON compliance_activities(surface_id);
CREATE INDEX IF NOT EXISTS idx_ca_hedger ON compliance_activities(hedger_id);
CREATE INDEX IF NOT EXISTS idx_ca_type ON compliance_activities(activity_type);

-- PCR (Position Concentration Reports)
CREATE TABLE IF NOT EXISTS position_concentrations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    report_date DATE NOT NULL,
    surface_id VARCHAR(64) NOT NULL,
    hedger_id VARCHAR(64) NOT NULL,
    position_size BIGINT NOT NULL,
    notional_value DECIMAL(18,8),
    percentage_of_surface DECIMAL(5,2),
    created_at TIMESTAMPTZ DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_pcr_date ON position_concentrations(report_date);
CREATE INDEX IF NOT EXISTS idx_pcr_surface ON position_concentrations(surface_id);
CREATE INDEX IF NOT EXISTS idx_pcr_hedger ON position_concentrations(hedger_id);
CREATE UNIQUE INDEX IF NOT EXISTS idx_pcr_unique ON position_concentrations(report_date, surface_id, hedger_id);

-- LTR (Large Trader Reports)
CREATE TABLE IF NOT EXISTS large_trader_reports (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    report_date DATE NOT NULL,
    trader_id VARCHAR(64) NOT NULL,
    surfaces_traded JSONB,
    total_notional DECIMAL(18,8),
    largest_position DECIMAL(18,8),
    trade_count INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_ltr_date ON large_trader_reports(report_date);
CREATE INDEX IF NOT EXISTS idx_ltr_trader ON large_trader_reports(trader_id);
CREATE UNIQUE INDEX IF NOT EXISTS idx_ltr_unique ON large_trader_reports(report_date, trader_id);

-- Report metadata for tracking generation status
CREATE TABLE IF NOT EXISTS report_metadata (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    report_type VARCHAR(32) NOT NULL,
    report_date DATE NOT NULL,
    status VARCHAR(16) NOT NULL DEFAULT 'pending',
    records_count INTEGER NOT NULL DEFAULT 0,
    generated_at TIMESTAMPTZ,
    exported_at TIMESTAMPTZ,
    export_format VARCHAR(16),
    export_path VARCHAR(256),
    error_message TEXT,
    created_at TIMESTAMPTZ DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_rm_type ON report_metadata(report_type);
CREATE INDEX IF NOT EXISTS idx_rm_date ON report_metadata(report_date);
CREATE INDEX IF NOT EXISTS idx_rm_status ON report_metadata(status);
"#;

/// Compliance Activity types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComplianceActivityType {
    /// MNPI violation detected
    MnpiViolation,
    /// Geofence block triggered
    GeofenceBlock,
    /// Position limit breach
    PositionLimitBreach,
    /// Taxonomy restriction
    TaxonomyBlock,
    /// Market manipulation suspected
    ManipulationSuspect,
    /// Wash trade detected
    WashTradeDetected,
    /// Spoofing detected
    SpoofingDetected,
    /// Order rejected
    OrderRejected,
    /// Surface not approved
    SurfaceNotApproved,
    /// Attestation expired
    AttestationExpired,
}

impl ComplianceActivityType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::MnpiViolation => "MNPI_VIOLATION",
            Self::GeofenceBlock => "GEOFENCE_BLOCK",
            Self::PositionLimitBreach => "POSITION_LIMIT_BREACH",
            Self::TaxonomyBlock => "TAXONOMY_BLOCK",
            Self::ManipulationSuspect => "MANIPULATION_SUSPECT",
            Self::WashTradeDetected => "WASH_TRADE_DETECTED",
            Self::SpoofingDetected => "SPOOFING_DETECTED",
            Self::OrderRejected => "ORDER_REJECTED",
            Self::SurfaceNotApproved => "SURFACE_NOT_APPROVED",
            Self::AttestationExpired => "ATTESTATION_EXPIRED",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "MNPI_VIOLATION" => Some(Self::MnpiViolation),
            "GEOFENCE_BLOCK" => Some(Self::GeofenceBlock),
            "POSITION_LIMIT_BREACH" => Some(Self::PositionLimitBreach),
            "TAXONOMY_BLOCK" => Some(Self::TaxonomyBlock),
            "MANIPULATION_SUSPECT" => Some(Self::ManipulationSuspect),
            "WASH_TRADE_DETECTED" => Some(Self::WashTradeDetected),
            "SPOOFING_DETECTED" => Some(Self::SpoofingDetected),
            "ORDER_REJECTED" => Some(Self::OrderRejected),
            "SURFACE_NOT_APPROVED" => Some(Self::SurfaceNotApproved),
            "ATTESTATION_EXPIRED" => Some(Self::AttestationExpired),
            _ => None,
        }
    }
}

/// Report status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReportStatus {
    Pending,
    Generated,
    Exported,
    Failed,
}

impl ReportStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Generated => "generated",
            Self::Exported => "exported",
            Self::Failed => "failed",
        }
    }
}

/// Report type
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReportType {
    ComplianceActivity,
    PositionConcentration,
    LargeTrader,
}

impl ReportType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ComplianceActivity => "CA",
            Self::PositionConcentration => "PCR",
            Self::LargeTrader => "LTR",
        }
    }
}

/// Compliance Activity record
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ComplianceActivity {
    pub id: Uuid,
    pub timestamp: DateTime<Utc>,
    pub surface_id: String,
    pub hedger_id: String,
    pub activity_type: String,
    pub details: Option<serde_json::Value>,
    pub resolved_at: Option<DateTime<Utc>>,
    pub created_at: Option<DateTime<Utc>>,
}

impl ComplianceActivity {
    pub fn new(
        surface_id: &str,
        hedger_id: &str,
        activity_type: ComplianceActivityType,
        details: Option<serde_json::Value>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            timestamp: Utc::now(),
            surface_id: surface_id.to_string(),
            hedger_id: hedger_id.to_string(),
            activity_type: activity_type.as_str().to_string(),
            details,
            resolved_at: None,
            created_at: Some(Utc::now()),
        }
    }

    pub fn activity_type_enum(&self) -> Option<ComplianceActivityType> {
        ComplianceActivityType::from_str(&self.activity_type)
    }
}

/// Position Concentration record
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct PositionConcentration {
    pub id: Uuid,
    pub report_date: NaiveDate,
    pub surface_id: String,
    pub hedger_id: String,
    pub position_size: i64,
    pub notional_value: Option<f64>,
    pub percentage_of_surface: Option<f64>,
    pub created_at: Option<DateTime<Utc>>,
}

impl PositionConcentration {
    pub fn new(
        report_date: NaiveDate,
        surface_id: &str,
        hedger_id: &str,
        position_size: i64,
        notional_value: f64,
        percentage_of_surface: f64,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            report_date,
            surface_id: surface_id.to_string(),
            hedger_id: hedger_id.to_string(),
            position_size,
            notional_value: Some(notional_value),
            percentage_of_surface: Some(percentage_of_surface),
            created_at: Some(Utc::now()),
        }
    }
}

/// Surface position for Large Trader reports
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceTraded {
    pub surface_id: String,
    pub position_size: i64,
    pub notional_value: f64,
    pub trade_count: i32,
}

/// Large Trader Report record
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct LargeTraderReport {
    pub id: Uuid,
    pub report_date: NaiveDate,
    pub trader_id: String,
    pub surfaces_traded: Option<serde_json::Value>,
    pub total_notional: Option<f64>,
    pub largest_position: Option<f64>,
    pub trade_count: i32,
    pub created_at: Option<DateTime<Utc>>,
}

impl LargeTraderReport {
    pub fn new(
        report_date: NaiveDate,
        trader_id: &str,
        surfaces: Vec<SurfaceTraded>,
        total_notional: f64,
        largest_position: f64,
        trade_count: i32,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            report_date,
            trader_id: trader_id.to_string(),
            surfaces_traded: Some(serde_json::to_value(&surfaces).unwrap_or_default()),
            total_notional: Some(total_notional),
            largest_position: Some(largest_position),
            trade_count,
            created_at: Some(Utc::now()),
        }
    }

    pub fn get_surfaces(&self) -> Vec<SurfaceTraded> {
        self.surfaces_traded
            .as_ref()
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default()
    }
}

/// Report metadata record
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ReportMetadata {
    pub id: Uuid,
    pub report_type: String,
    pub report_date: NaiveDate,
    pub status: String,
    pub records_count: i32,
    pub generated_at: Option<DateTime<Utc>>,
    pub exported_at: Option<DateTime<Utc>>,
    pub export_format: Option<String>,
    pub export_path: Option<String>,
    pub error_message: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
}

impl ReportMetadata {
    pub fn new(report_type: ReportType, report_date: NaiveDate) -> Self {
        Self {
            id: Uuid::new_v4(),
            report_type: report_type.as_str().to_string(),
            report_date,
            status: ReportStatus::Pending.as_str().to_string(),
            records_count: 0,
            generated_at: None,
            exported_at: None,
            export_format: None,
            export_path: None,
            error_message: None,
            created_at: Some(Utc::now()),
        }
    }
}

/// Configuration thresholds for report generation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportingThresholds {
    /// Minimum notional value to be considered a large trader
    pub large_trader_notional_threshold: f64,
    /// Minimum position percentage to flag concentration
    pub concentration_threshold_pct: f64,
    /// Days to retain reports
    pub retention_days: i32,
}

impl Default for ReportingThresholds {
    fn default() -> Self {
        Self {
            large_trader_notional_threshold: 100_000.0,
            concentration_threshold_pct: 10.0,
            retention_days: 365 * 7, // 7 years for CFTC
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compliance_activity_type() {
        assert_eq!(
            ComplianceActivityType::MnpiViolation.as_str(),
            "MNPI_VIOLATION"
        );
        assert_eq!(
            ComplianceActivityType::from_str("GEOFENCE_BLOCK"),
            Some(ComplianceActivityType::GeofenceBlock)
        );
    }

    #[test]
    fn test_compliance_activity_creation() {
        let activity = ComplianceActivity::new(
            "SURFACE-1",
            "HEDGER-1",
            ComplianceActivityType::PositionLimitBreach,
            Some(serde_json::json!({"limit": 1000, "actual": 1500})),
        );

        assert_eq!(activity.surface_id, "SURFACE-1");
        assert_eq!(activity.activity_type, "POSITION_LIMIT_BREACH");
        assert!(activity.details.is_some());
    }

    #[test]
    fn test_position_concentration_creation() {
        let pcr = PositionConcentration::new(
            NaiveDate::from_ymd_opt(2025, 1, 15).unwrap(),
            "SURFACE-1",
            "HEDGER-1",
            5000,
            250000.0,
            15.5,
        );

        assert_eq!(pcr.surface_id, "SURFACE-1");
        assert_eq!(pcr.position_size, 5000);
    }

    #[test]
    fn test_large_trader_report_creation() {
        let surfaces = vec![
            SurfaceTraded {
                surface_id: "SURFACE-1".to_string(),
                position_size: 1000,
                notional_value: 50000.0,
                trade_count: 25,
            },
            SurfaceTraded {
                surface_id: "SURFACE-2".to_string(),
                position_size: 2000,
                notional_value: 100000.0,
                trade_count: 50,
            },
        ];

        let ltr = LargeTraderReport::new(
            NaiveDate::from_ymd_opt(2025, 1, 15).unwrap(),
            "TRADER-1",
            surfaces.clone(),
            150000.0,
            100000.0,
            75,
        );

        assert_eq!(ltr.trader_id, "TRADER-1");
        assert_eq!(ltr.trade_count, 75);

        let parsed_surfaces = ltr.get_surfaces();
        assert_eq!(parsed_surfaces.len(), 2);
    }

    #[test]
    fn test_report_thresholds_default() {
        let thresholds = ReportingThresholds::default();
        assert_eq!(thresholds.large_trader_notional_threshold, 100_000.0);
        assert_eq!(thresholds.concentration_threshold_pct, 10.0);
    }
}
