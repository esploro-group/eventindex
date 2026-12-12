use anyhow::{anyhow, Result};
use chrono::NaiveDate;
use serde::Serialize;
use std::path::Path;
use tracing::info;

use crate::schemas::*;

/// Export format options
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Csv,
    Json,
    Xml,
}

impl ExportFormat {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
            Self::Xml => "xml",
        }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
            Self::Xml => "xml",
        }
    }
}

/// Report exporter for various formats
pub struct ReportExporter;

impl ReportExporter {
    /// Export compliance activities to a file
    pub fn export_compliance_activities<P: AsRef<Path>>(
        activities: &[ComplianceActivity],
        format: ExportFormat,
        path: P,
    ) -> Result<usize> {
        let records = activities.len();
        let content = match format {
            ExportFormat::Csv => Self::activities_to_csv(activities)?,
            ExportFormat::Json => Self::activities_to_json(activities)?,
            ExportFormat::Xml => Self::activities_to_xml(activities)?,
        };

        std::fs::write(&path, content)?;
        info!(
            format = format.as_str(),
            records = records,
            path = %path.as_ref().display(),
            "Exported compliance activities"
        );

        Ok(records)
    }

    /// Export position concentrations to a file
    pub fn export_position_concentrations<P: AsRef<Path>>(
        concentrations: &[PositionConcentration],
        format: ExportFormat,
        path: P,
    ) -> Result<usize> {
        let records = concentrations.len();
        let content = match format {
            ExportFormat::Csv => Self::concentrations_to_csv(concentrations)?,
            ExportFormat::Json => Self::concentrations_to_json(concentrations)?,
            ExportFormat::Xml => Self::concentrations_to_xml(concentrations)?,
        };

        std::fs::write(&path, content)?;
        info!(
            format = format.as_str(),
            records = records,
            path = %path.as_ref().display(),
            "Exported position concentrations"
        );

        Ok(records)
    }

    /// Export large trader reports to a file
    pub fn export_large_traders<P: AsRef<Path>>(
        traders: &[LargeTraderReport],
        format: ExportFormat,
        path: P,
    ) -> Result<usize> {
        let records = traders.len();
        let content = match format {
            ExportFormat::Csv => Self::traders_to_csv(traders)?,
            ExportFormat::Json => Self::traders_to_json(traders)?,
            ExportFormat::Xml => Self::traders_to_xml(traders)?,
        };

        std::fs::write(&path, content)?;
        info!(
            format = format.as_str(),
            records = records,
            path = %path.as_ref().display(),
            "Exported large trader reports"
        );

        Ok(records)
    }

    // ========== CSV Formatters ==========

    pub fn activities_to_csv(activities: &[ComplianceActivity]) -> Result<String> {
        let mut output = String::new();

        // Header
        output.push_str("id,timestamp,surface_id,hedger_id,activity_type,details,resolved_at\n");

        // Data rows
        for activity in activities {
            let details = activity
                .details
                .as_ref()
                .map(|d| d.to_string().replace(',', ";"))
                .unwrap_or_default();

            let resolved = activity
                .resolved_at
                .map(|r| r.to_rfc3339())
                .unwrap_or_default();

            output.push_str(&format!(
                "{},{},{},{},{},\"{}\",{}\n",
                activity.id,
                activity.timestamp.to_rfc3339(),
                activity.surface_id,
                activity.hedger_id,
                activity.activity_type,
                details,
                resolved,
            ));
        }

        Ok(output)
    }

    pub fn concentrations_to_csv(concentrations: &[PositionConcentration]) -> Result<String> {
        let mut output = String::new();

        // Header
        output.push_str("id,report_date,surface_id,hedger_id,position_size,notional_value,percentage_of_surface\n");

        // Data rows
        for pcr in concentrations {
            let notional = pcr
                .notional_value
                .as_ref()
                .map(|v| v.to_string())
                .unwrap_or_default();

            let pct = pcr
                .percentage_of_surface
                .as_ref()
                .map(|v| v.to_string())
                .unwrap_or_default();

            output.push_str(&format!(
                "{},{},{},{},{},{},{}\n",
                pcr.id,
                pcr.report_date,
                pcr.surface_id,
                pcr.hedger_id,
                pcr.position_size,
                notional,
                pct,
            ));
        }

        Ok(output)
    }

    pub fn traders_to_csv(traders: &[LargeTraderReport]) -> Result<String> {
        let mut output = String::new();

        // Header
        output.push_str(
            "id,report_date,trader_id,total_notional,largest_position,trade_count,surfaces_count\n",
        );

        // Data rows
        for ltr in traders {
            let notional = ltr
                .total_notional
                .as_ref()
                .map(|v| v.to_string())
                .unwrap_or_default();

            let largest = ltr
                .largest_position
                .as_ref()
                .map(|v| v.to_string())
                .unwrap_or_default();

            let surfaces_count = ltr.get_surfaces().len();

            output.push_str(&format!(
                "{},{},{},{},{},{},{}\n",
                ltr.id,
                ltr.report_date,
                ltr.trader_id,
                notional,
                largest,
                ltr.trade_count,
                surfaces_count,
            ));
        }

        Ok(output)
    }

    // ========== JSON Formatters ==========

    pub fn activities_to_json(activities: &[ComplianceActivity]) -> Result<String> {
        #[derive(Serialize)]
        struct CAReport {
            report_type: &'static str,
            generated_at: String,
            record_count: usize,
            records: Vec<ComplianceActivityExport>,
        }

        #[derive(Serialize)]
        struct ComplianceActivityExport {
            id: String,
            timestamp: String,
            surface_id: String,
            hedger_id: String,
            activity_type: String,
            details: Option<serde_json::Value>,
            resolved_at: Option<String>,
        }

        let records: Vec<ComplianceActivityExport> = activities
            .iter()
            .map(|a| ComplianceActivityExport {
                id: a.id.to_string(),
                timestamp: a.timestamp.to_rfc3339(),
                surface_id: a.surface_id.clone(),
                hedger_id: a.hedger_id.clone(),
                activity_type: a.activity_type.clone(),
                details: a.details.clone(),
                resolved_at: a.resolved_at.map(|r| r.to_rfc3339()),
            })
            .collect();

        let report = CAReport {
            report_type: "Compliance Activity (CA)",
            generated_at: chrono::Utc::now().to_rfc3339(),
            record_count: records.len(),
            records,
        };

        serde_json::to_string_pretty(&report)
            .map_err(|e| anyhow!("Failed to serialize JSON: {}", e))
    }

    pub fn concentrations_to_json(concentrations: &[PositionConcentration]) -> Result<String> {
        #[derive(Serialize)]
        struct PCRReport {
            report_type: &'static str,
            generated_at: String,
            record_count: usize,
            records: Vec<PositionConcentrationExport>,
        }

        #[derive(Serialize)]
        struct PositionConcentrationExport {
            id: String,
            report_date: String,
            surface_id: String,
            hedger_id: String,
            position_size: i64,
            notional_value: Option<String>,
            percentage_of_surface: Option<String>,
        }

        let records: Vec<PositionConcentrationExport> = concentrations
            .iter()
            .map(|p| PositionConcentrationExport {
                id: p.id.to_string(),
                report_date: p.report_date.to_string(),
                surface_id: p.surface_id.clone(),
                hedger_id: p.hedger_id.clone(),
                position_size: p.position_size,
                notional_value: p.notional_value.as_ref().map(|v| v.to_string()),
                percentage_of_surface: p.percentage_of_surface.as_ref().map(|v| v.to_string()),
            })
            .collect();

        let report = PCRReport {
            report_type: "Position Concentration Report (PCR)",
            generated_at: chrono::Utc::now().to_rfc3339(),
            record_count: records.len(),
            records,
        };

        serde_json::to_string_pretty(&report)
            .map_err(|e| anyhow!("Failed to serialize JSON: {}", e))
    }

    pub fn traders_to_json(traders: &[LargeTraderReport]) -> Result<String> {
        #[derive(Serialize)]
        struct LTRReport {
            report_type: &'static str,
            generated_at: String,
            record_count: usize,
            records: Vec<LargeTraderExport>,
        }

        #[derive(Serialize)]
        struct LargeTraderExport {
            id: String,
            report_date: String,
            trader_id: String,
            surfaces_traded: Vec<SurfaceTraded>,
            total_notional: Option<String>,
            largest_position: Option<String>,
            trade_count: i32,
        }

        let records: Vec<LargeTraderExport> = traders
            .iter()
            .map(|t| LargeTraderExport {
                id: t.id.to_string(),
                report_date: t.report_date.to_string(),
                trader_id: t.trader_id.clone(),
                surfaces_traded: t.get_surfaces(),
                total_notional: t.total_notional.as_ref().map(|v| v.to_string()),
                largest_position: t.largest_position.as_ref().map(|v| v.to_string()),
                trade_count: t.trade_count,
            })
            .collect();

        let report = LTRReport {
            report_type: "Large Trader Report (LTR)",
            generated_at: chrono::Utc::now().to_rfc3339(),
            record_count: records.len(),
            records,
        };

        serde_json::to_string_pretty(&report)
            .map_err(|e| anyhow!("Failed to serialize JSON: {}", e))
    }

    // ========== XML Formatters ==========

    pub fn activities_to_xml(activities: &[ComplianceActivity]) -> Result<String> {
        let mut output = String::new();

        output.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        output.push_str("<ComplianceActivityReport>\n");
        output.push_str(&format!(
            "  <GeneratedAt>{}</GeneratedAt>\n",
            chrono::Utc::now().to_rfc3339()
        ));
        output.push_str(&format!(
            "  <RecordCount>{}</RecordCount>\n",
            activities.len()
        ));
        output.push_str("  <Activities>\n");

        for activity in activities {
            output.push_str("    <Activity>\n");
            output.push_str(&format!("      <Id>{}</Id>\n", activity.id));
            output.push_str(&format!(
                "      <Timestamp>{}</Timestamp>\n",
                activity.timestamp.to_rfc3339()
            ));
            output.push_str(&format!(
                "      <SurfaceId>{}</SurfaceId>\n",
                Self::xml_escape(&activity.surface_id)
            ));
            output.push_str(&format!(
                "      <HedgerId>{}</HedgerId>\n",
                Self::xml_escape(&activity.hedger_id)
            ));
            output.push_str(&format!(
                "      <ActivityType>{}</ActivityType>\n",
                Self::xml_escape(&activity.activity_type)
            ));

            if let Some(details) = &activity.details {
                output.push_str(&format!(
                    "      <Details><![CDATA[{}]]></Details>\n",
                    details
                ));
            }

            if let Some(resolved) = activity.resolved_at {
                output.push_str(&format!(
                    "      <ResolvedAt>{}</ResolvedAt>\n",
                    resolved.to_rfc3339()
                ));
            }

            output.push_str("    </Activity>\n");
        }

        output.push_str("  </Activities>\n");
        output.push_str("</ComplianceActivityReport>\n");

        Ok(output)
    }

    pub fn concentrations_to_xml(concentrations: &[PositionConcentration]) -> Result<String> {
        let mut output = String::new();

        output.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        output.push_str("<PositionConcentrationReport>\n");
        output.push_str(&format!(
            "  <GeneratedAt>{}</GeneratedAt>\n",
            chrono::Utc::now().to_rfc3339()
        ));
        output.push_str(&format!(
            "  <RecordCount>{}</RecordCount>\n",
            concentrations.len()
        ));
        output.push_str("  <Positions>\n");

        for pcr in concentrations {
            output.push_str("    <Position>\n");
            output.push_str(&format!("      <Id>{}</Id>\n", pcr.id));
            output.push_str(&format!(
                "      <ReportDate>{}</ReportDate>\n",
                pcr.report_date
            ));
            output.push_str(&format!(
                "      <SurfaceId>{}</SurfaceId>\n",
                Self::xml_escape(&pcr.surface_id)
            ));
            output.push_str(&format!(
                "      <HedgerId>{}</HedgerId>\n",
                Self::xml_escape(&pcr.hedger_id)
            ));
            output.push_str(&format!(
                "      <PositionSize>{}</PositionSize>\n",
                pcr.position_size
            ));

            if let Some(notional) = &pcr.notional_value {
                output.push_str(&format!(
                    "      <NotionalValue>{}</NotionalValue>\n",
                    notional
                ));
            }

            if let Some(pct) = &pcr.percentage_of_surface {
                output.push_str(&format!(
                    "      <PercentageOfSurface>{}</PercentageOfSurface>\n",
                    pct
                ));
            }

            output.push_str("    </Position>\n");
        }

        output.push_str("  </Positions>\n");
        output.push_str("</PositionConcentrationReport>\n");

        Ok(output)
    }

    pub fn traders_to_xml(traders: &[LargeTraderReport]) -> Result<String> {
        let mut output = String::new();

        output.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        output.push_str("<LargeTraderReport>\n");
        output.push_str(&format!(
            "  <GeneratedAt>{}</GeneratedAt>\n",
            chrono::Utc::now().to_rfc3339()
        ));
        output.push_str(&format!("  <RecordCount>{}</RecordCount>\n", traders.len()));
        output.push_str("  <Traders>\n");

        for ltr in traders {
            output.push_str("    <Trader>\n");
            output.push_str(&format!("      <Id>{}</Id>\n", ltr.id));
            output.push_str(&format!(
                "      <ReportDate>{}</ReportDate>\n",
                ltr.report_date
            ));
            output.push_str(&format!(
                "      <TraderId>{}</TraderId>\n",
                Self::xml_escape(&ltr.trader_id)
            ));

            if let Some(notional) = &ltr.total_notional {
                output.push_str(&format!(
                    "      <TotalNotional>{}</TotalNotional>\n",
                    notional
                ));
            }

            if let Some(largest) = &ltr.largest_position {
                output.push_str(&format!(
                    "      <LargestPosition>{}</LargestPosition>\n",
                    largest
                ));
            }

            output.push_str(&format!(
                "      <TradeCount>{}</TradeCount>\n",
                ltr.trade_count
            ));

            let surfaces = ltr.get_surfaces();
            if !surfaces.is_empty() {
                output.push_str("      <SurfacesTraded>\n");
                for surface in surfaces {
                    output.push_str("        <Surface>\n");
                    output.push_str(&format!(
                        "          <SurfaceId>{}</SurfaceId>\n",
                        Self::xml_escape(&surface.surface_id)
                    ));
                    output.push_str(&format!(
                        "          <PositionSize>{}</PositionSize>\n",
                        surface.position_size
                    ));
                    output.push_str(&format!(
                        "          <NotionalValue>{:.8}</NotionalValue>\n",
                        surface.notional_value
                    ));
                    output.push_str(&format!(
                        "          <TradeCount>{}</TradeCount>\n",
                        surface.trade_count
                    ));
                    output.push_str("        </Surface>\n");
                }
                output.push_str("      </SurfacesTraded>\n");
            }

            output.push_str("    </Trader>\n");
        }

        output.push_str("  </Traders>\n");
        output.push_str("</LargeTraderReport>\n");

        Ok(output)
    }

    /// Escape special XML characters
    fn xml_escape(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;")
    }
}

/// Generate a filename for a report
pub fn generate_report_filename(
    report_type: ReportType,
    date: NaiveDate,
    format: ExportFormat,
) -> String {
    format!(
        "eventindex_{}_{}.{}",
        report_type.as_str().to_lowercase(),
        date.format("%Y%m%d"),
        format.extension()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use uuid::Uuid;

    #[test]
    fn test_export_format() {
        assert_eq!(ExportFormat::Csv.as_str(), "csv");
        assert_eq!(ExportFormat::Json.extension(), "json");
        assert_eq!(ExportFormat::Xml.extension(), "xml");
    }

    #[test]
    fn test_generate_filename() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 15).unwrap();
        let filename =
            generate_report_filename(ReportType::ComplianceActivity, date, ExportFormat::Csv);
        assert_eq!(filename, "eventindex_ca_20250115.csv");
    }

    #[test]
    fn test_activities_to_csv() {
        let activities = vec![ComplianceActivity {
            id: Uuid::new_v4(),
            timestamp: Utc::now(),
            surface_id: "SURFACE-1".to_string(),
            hedger_id: "HEDGER-1".to_string(),
            activity_type: "MNPI_VIOLATION".to_string(),
            details: Some(serde_json::json!({"reason": "test"})),
            resolved_at: None,
            created_at: Some(Utc::now()),
        }];

        let csv = ReportExporter::activities_to_csv(&activities).unwrap();
        assert!(csv.contains("id,timestamp,surface_id"));
        assert!(csv.contains("SURFACE-1"));
        assert!(csv.contains("MNPI_VIOLATION"));
    }

    #[test]
    fn test_activities_to_json() {
        let activities = vec![ComplianceActivity {
            id: Uuid::new_v4(),
            timestamp: Utc::now(),
            surface_id: "SURFACE-1".to_string(),
            hedger_id: "HEDGER-1".to_string(),
            activity_type: "GEOFENCE_BLOCK".to_string(),
            details: None,
            resolved_at: None,
            created_at: Some(Utc::now()),
        }];

        let json = ReportExporter::activities_to_json(&activities).unwrap();
        assert!(json.contains("Compliance Activity"));
        assert!(json.contains("SURFACE-1"));
    }

    #[test]
    fn test_activities_to_xml() {
        let activities = vec![ComplianceActivity {
            id: Uuid::new_v4(),
            timestamp: Utc::now(),
            surface_id: "SURFACE-1".to_string(),
            hedger_id: "HEDGER-1".to_string(),
            activity_type: "POSITION_LIMIT_BREACH".to_string(),
            details: None,
            resolved_at: None,
            created_at: Some(Utc::now()),
        }];

        let xml = ReportExporter::activities_to_xml(&activities).unwrap();
        assert!(xml.contains("<?xml version="));
        assert!(xml.contains("<ComplianceActivityReport>"));
        assert!(xml.contains("<SurfaceId>SURFACE-1</SurfaceId>"));
    }

    #[test]
    fn test_concentrations_to_json() {
        let concentrations = vec![PositionConcentration::new(
            NaiveDate::from_ymd_opt(2025, 1, 15).unwrap(),
            "SURFACE-1",
            "HEDGER-1",
            5000,
            250000.0,
            15.5,
        )];

        let json = ReportExporter::concentrations_to_json(&concentrations).unwrap();
        assert!(json.contains("Position Concentration"));
        assert!(json.contains("SURFACE-1"));
        assert!(json.contains("5000"));
    }

    #[test]
    fn test_traders_to_json() {
        let surfaces = vec![SurfaceTraded {
            surface_id: "SURFACE-1".to_string(),
            position_size: 1000,
            notional_value: 50000.0,
            trade_count: 25,
        }];

        let traders = vec![LargeTraderReport::new(
            NaiveDate::from_ymd_opt(2025, 1, 15).unwrap(),
            "TRADER-1",
            surfaces,
            50000.0,
            50000.0,
            25,
        )];

        let json = ReportExporter::traders_to_json(&traders).unwrap();
        assert!(json.contains("Large Trader Report"));
        assert!(json.contains("TRADER-1"));
        assert!(json.contains("SURFACE-1"));
    }

    #[test]
    fn test_xml_escape() {
        let escaped = ReportExporter::xml_escape("Test <tag> & \"quote\" 'apos'");
        assert_eq!(
            escaped,
            "Test &lt;tag&gt; &amp; &quot;quote&quot; &apos;apos&apos;"
        );
    }
}
