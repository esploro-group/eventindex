use anyhow::{anyhow, Result};
use chrono::NaiveDate;
use sqlx::{PgPool, Row};
use tracing::info;
use uuid::Uuid;

use crate::schemas::*;

/// Report generator for CFTC compliance reports
pub struct ReportGenerator {
    pool: PgPool,
    thresholds: ReportingThresholds,
}

impl ReportGenerator {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            thresholds: ReportingThresholds::default(),
        }
    }

    pub fn with_thresholds(pool: PgPool, thresholds: ReportingThresholds) -> Self {
        Self { pool, thresholds }
    }

    /// Initialize database schema
    pub async fn initialize_schema(&self) -> Result<()> {
        sqlx::raw_sql(SCHEMA_SQL)
            .execute(&self.pool)
            .await
            .map_err(|e| anyhow!("Failed to initialize schema: {}", e))?;

        info!("Reporting schema initialized");
        Ok(())
    }

    // ========== Compliance Activity (CA) Reports ==========

    /// Record a compliance activity
    pub async fn record_activity(&self, activity: &ComplianceActivity) -> Result<Uuid> {
        let id = sqlx::query_scalar(
            r#"
            INSERT INTO compliance_activities
                (id, timestamp, surface_id, hedger_id, activity_type, details, resolved_at)
            VALUES
                ($1, $2, $3, $4, $5, $6, $7)
            RETURNING id
            "#,
        )
        .bind(activity.id)
        .bind(activity.timestamp)
        .bind(&activity.surface_id)
        .bind(&activity.hedger_id)
        .bind(&activity.activity_type)
        .bind(&activity.details)
        .bind(activity.resolved_at)
        .fetch_one(&self.pool)
        .await?;

        info!(
            activity_id = %id,
            activity_type = %activity.activity_type,
            "Recorded compliance activity"
        );

        Ok(id)
    }

    /// Resolve a compliance activity
    pub async fn resolve_activity(&self, activity_id: Uuid) -> Result<()> {
        sqlx::query(
            r#"
            UPDATE compliance_activities
            SET resolved_at = NOW()
            WHERE id = $1
            "#,
        )
        .bind(activity_id)
        .execute(&self.pool)
        .await?;

        info!(activity_id = %activity_id, "Resolved compliance activity");
        Ok(())
    }

    /// Get compliance activities for a date range
    pub async fn get_activities(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
        activity_type: Option<ComplianceActivityType>,
        surface_id: Option<&str>,
    ) -> Result<Vec<ComplianceActivity>> {
        let base_query = r#"
            SELECT id, timestamp, surface_id, hedger_id, activity_type, details, resolved_at, created_at
            FROM compliance_activities
            WHERE timestamp >= $1::date AND timestamp < $2::date + INTERVAL '1 day'
        "#;

        let mut query = base_query.to_string();

        if activity_type.is_some() {
            query.push_str(" AND activity_type = $3");
        }
        if surface_id.is_some() {
            let param = if activity_type.is_some() { "$4" } else { "$3" };
            query.push_str(&format!(" AND surface_id = {}", param));
        }
        query.push_str(" ORDER BY timestamp DESC");
        // Only the fixed fragments above are appended; every value is bound.
        let query = sqlx::AssertSqlSafe(query);

        let activities: Vec<ComplianceActivity> = match (activity_type, surface_id) {
            (Some(at), Some(sid)) => {
                sqlx::query_as(query)
                    .bind(start_date)
                    .bind(end_date)
                    .bind(at.as_str())
                    .bind(sid)
                    .fetch_all(&self.pool)
                    .await?
            }
            (Some(at), None) => {
                sqlx::query_as(query)
                    .bind(start_date)
                    .bind(end_date)
                    .bind(at.as_str())
                    .fetch_all(&self.pool)
                    .await?
            }
            (None, Some(sid)) => {
                sqlx::query_as(query)
                    .bind(start_date)
                    .bind(end_date)
                    .bind(sid)
                    .fetch_all(&self.pool)
                    .await?
            }
            (None, None) => {
                sqlx::query_as(query)
                    .bind(start_date)
                    .bind(end_date)
                    .fetch_all(&self.pool)
                    .await?
            }
        };

        Ok(activities)
    }

    /// Get unresolved compliance activities
    pub async fn get_unresolved_activities(&self) -> Result<Vec<ComplianceActivity>> {
        let activities: Vec<ComplianceActivity> = sqlx::query_as(
            r#"
            SELECT id, timestamp, surface_id, hedger_id, activity_type, details, resolved_at, created_at
            FROM compliance_activities
            WHERE resolved_at IS NULL
            ORDER BY timestamp DESC
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(activities)
    }

    /// Get activity counts by type for a date range
    pub async fn get_activity_summary(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<(String, i64)>> {
        let rows = sqlx::query(
            r#"
            SELECT activity_type, COUNT(*) as count
            FROM compliance_activities
            WHERE timestamp >= $1::date AND timestamp < $2::date + INTERVAL '1 day'
            GROUP BY activity_type
            ORDER BY count DESC
            "#,
        )
        .bind(start_date)
        .bind(end_date)
        .fetch_all(&self.pool)
        .await?;

        let summary: Vec<(String, i64)> = rows
            .iter()
            .map(|row| (row.get("activity_type"), row.get("count")))
            .collect();

        Ok(summary)
    }

    // ========== Position Concentration (PCR) Reports ==========

    /// Record a position concentration
    pub async fn record_position_concentration(&self, pcr: &PositionConcentration) -> Result<Uuid> {
        let id = sqlx::query_scalar(
            r#"
            INSERT INTO position_concentrations
                (id, report_date, surface_id, hedger_id, position_size, notional_value, percentage_of_surface)
            VALUES
                ($1, $2, $3, $4, $5, $6, $7)
            ON CONFLICT (report_date, surface_id, hedger_id)
            DO UPDATE SET
                position_size = EXCLUDED.position_size,
                notional_value = EXCLUDED.notional_value,
                percentage_of_surface = EXCLUDED.percentage_of_surface
            RETURNING id
            "#,
        )
        .bind(pcr.id)
        .bind(pcr.report_date)
        .bind(&pcr.surface_id)
        .bind(&pcr.hedger_id)
        .bind(pcr.position_size)
        .bind(pcr.notional_value)
        .bind(pcr.percentage_of_surface)
        .fetch_one(&self.pool)
        .await?;

        Ok(id)
    }

    /// Get position concentrations for a date
    pub async fn get_position_concentrations(
        &self,
        report_date: NaiveDate,
        surface_id: Option<&str>,
    ) -> Result<Vec<PositionConcentration>> {
        let concentrations: Vec<PositionConcentration> = if let Some(sid) = surface_id {
            sqlx::query_as(
                r#"
                SELECT id, report_date, surface_id, hedger_id, position_size, notional_value,
                       percentage_of_surface, created_at
                FROM position_concentrations
                WHERE report_date = $1 AND surface_id = $2
                ORDER BY percentage_of_surface DESC NULLS LAST
                "#,
            )
            .bind(report_date)
            .bind(sid)
            .fetch_all(&self.pool)
            .await?
        } else {
            sqlx::query_as(
                r#"
                SELECT id, report_date, surface_id, hedger_id, position_size, notional_value,
                       percentage_of_surface, created_at
                FROM position_concentrations
                WHERE report_date = $1
                ORDER BY percentage_of_surface DESC NULLS LAST
                "#,
            )
            .bind(report_date)
            .fetch_all(&self.pool)
            .await?
        };

        Ok(concentrations)
    }

    /// Get concentrated positions above threshold
    pub async fn get_concentrated_positions(
        &self,
        report_date: NaiveDate,
    ) -> Result<Vec<PositionConcentration>> {
        let concentrations: Vec<PositionConcentration> = sqlx::query_as(
            r#"
            SELECT id, report_date, surface_id, hedger_id, position_size, notional_value,
                   percentage_of_surface, created_at
            FROM position_concentrations
            WHERE report_date = $1 AND percentage_of_surface >= $2
            ORDER BY percentage_of_surface DESC
            "#,
        )
        .bind(report_date)
        .bind(self.thresholds.concentration_threshold_pct)
        .fetch_all(&self.pool)
        .await?;

        Ok(concentrations)
    }

    // ========== Large Trader (LTR) Reports ==========

    /// Record a large trader report
    pub async fn record_large_trader(&self, ltr: &LargeTraderReport) -> Result<Uuid> {
        let id = sqlx::query_scalar(
            r#"
            INSERT INTO large_trader_reports
                (id, report_date, trader_id, surfaces_traded, total_notional, largest_position, trade_count)
            VALUES
                ($1, $2, $3, $4, $5, $6, $7)
            ON CONFLICT (report_date, trader_id)
            DO UPDATE SET
                surfaces_traded = EXCLUDED.surfaces_traded,
                total_notional = EXCLUDED.total_notional,
                largest_position = EXCLUDED.largest_position,
                trade_count = EXCLUDED.trade_count
            RETURNING id
            "#,
        )
        .bind(ltr.id)
        .bind(ltr.report_date)
        .bind(&ltr.trader_id)
        .bind(&ltr.surfaces_traded)
        .bind(ltr.total_notional)
        .bind(ltr.largest_position)
        .bind(ltr.trade_count)
        .fetch_one(&self.pool)
        .await?;

        Ok(id)
    }

    /// Get large trader reports for a date
    pub async fn get_large_traders(
        &self,
        report_date: NaiveDate,
    ) -> Result<Vec<LargeTraderReport>> {
        let traders: Vec<LargeTraderReport> = sqlx::query_as(
            r#"
            SELECT id, report_date, trader_id, surfaces_traded, total_notional,
                   largest_position, trade_count, created_at
            FROM large_trader_reports
            WHERE report_date = $1
            ORDER BY total_notional DESC NULLS LAST
            "#,
        )
        .bind(report_date)
        .fetch_all(&self.pool)
        .await?;

        Ok(traders)
    }

    /// Get large traders above notional threshold
    pub async fn get_traders_above_threshold(
        &self,
        report_date: NaiveDate,
    ) -> Result<Vec<LargeTraderReport>> {
        let traders: Vec<LargeTraderReport> = sqlx::query_as(
            r#"
            SELECT id, report_date, trader_id, surfaces_traded, total_notional,
                   largest_position, trade_count, created_at
            FROM large_trader_reports
            WHERE report_date = $1 AND total_notional >= $2
            ORDER BY total_notional DESC
            "#,
        )
        .bind(report_date)
        .bind(self.thresholds.large_trader_notional_threshold)
        .fetch_all(&self.pool)
        .await?;

        Ok(traders)
    }

    // ========== Report Metadata ==========

    /// Create report metadata entry
    pub async fn create_report_metadata(
        &self,
        report_type: ReportType,
        report_date: NaiveDate,
    ) -> Result<Uuid> {
        let metadata = ReportMetadata::new(report_type, report_date);

        let id = sqlx::query_scalar(
            r#"
            INSERT INTO report_metadata
                (id, report_type, report_date, status, records_count)
            VALUES
                ($1, $2, $3, $4, $5)
            RETURNING id
            "#,
        )
        .bind(metadata.id)
        .bind(&metadata.report_type)
        .bind(metadata.report_date)
        .bind(&metadata.status)
        .bind(metadata.records_count)
        .fetch_one(&self.pool)
        .await?;

        Ok(id)
    }

    /// Update report metadata after generation
    pub async fn update_report_generated(&self, report_id: Uuid, records_count: i32) -> Result<()> {
        sqlx::query(
            r#"
            UPDATE report_metadata
            SET status = 'generated',
                records_count = $2,
                generated_at = NOW()
            WHERE id = $1
            "#,
        )
        .bind(report_id)
        .bind(records_count)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// Update report metadata after export
    pub async fn update_report_exported(
        &self,
        report_id: Uuid,
        format: &str,
        path: &str,
    ) -> Result<()> {
        sqlx::query(
            r#"
            UPDATE report_metadata
            SET status = 'exported',
                export_format = $2,
                export_path = $3,
                exported_at = NOW()
            WHERE id = $1
            "#,
        )
        .bind(report_id)
        .bind(format)
        .bind(path)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// Mark report as failed
    pub async fn mark_report_failed(&self, report_id: Uuid, error: &str) -> Result<()> {
        sqlx::query(
            r#"
            UPDATE report_metadata
            SET status = 'failed',
                error_message = $2
            WHERE id = $1
            "#,
        )
        .bind(report_id)
        .bind(error)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// Get report metadata for a date range
    pub async fn get_report_history(
        &self,
        start_date: NaiveDate,
        end_date: NaiveDate,
        report_type: Option<ReportType>,
    ) -> Result<Vec<ReportMetadata>> {
        let reports: Vec<ReportMetadata> = if let Some(rt) = report_type {
            sqlx::query_as(
                r#"
                SELECT id, report_type, report_date, status, records_count, generated_at,
                       exported_at, export_format, export_path, error_message, created_at
                FROM report_metadata
                WHERE report_date >= $1 AND report_date <= $2 AND report_type = $3
                ORDER BY report_date DESC, created_at DESC
                "#,
            )
            .bind(start_date)
            .bind(end_date)
            .bind(rt.as_str())
            .fetch_all(&self.pool)
            .await?
        } else {
            sqlx::query_as(
                r#"
                SELECT id, report_type, report_date, status, records_count, generated_at,
                       exported_at, export_format, export_path, error_message, created_at
                FROM report_metadata
                WHERE report_date >= $1 AND report_date <= $2
                ORDER BY report_date DESC, created_at DESC
                "#,
            )
            .bind(start_date)
            .bind(end_date)
            .fetch_all(&self.pool)
            .await?
        };

        Ok(reports)
    }

    // ========== Statistics ==========

    /// Get reporting statistics
    pub async fn get_stats(&self) -> Result<ReportingStats> {
        let ca_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM compliance_activities")
            .fetch_one(&self.pool)
            .await?;

        let pcr_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM position_concentrations")
            .fetch_one(&self.pool)
            .await?;

        let ltr_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM large_trader_reports")
            .fetch_one(&self.pool)
            .await?;

        let unresolved_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM compliance_activities WHERE resolved_at IS NULL",
        )
        .fetch_one(&self.pool)
        .await?;

        Ok(ReportingStats {
            total_compliance_activities: ca_count,
            total_position_reports: pcr_count,
            total_large_trader_reports: ltr_count,
            unresolved_activities: unresolved_count,
        })
    }
}

/// Reporting statistics
#[derive(Debug, Clone)]
pub struct ReportingStats {
    pub total_compliance_activities: i64,
    pub total_position_reports: i64,
    pub total_large_trader_reports: i64,
    pub unresolved_activities: i64,
}

#[cfg(test)]
mod tests {
    // Integration tests would require a PostgreSQL test database
    // Unit tests for the structures are in schemas.rs
}
