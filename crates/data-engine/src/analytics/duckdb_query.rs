use anyhow::Result;
use duckdb::Connection;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tracing::{debug, info};

/// DuckDB analytics engine for querying Parquet files
pub struct AnalyticsEngine {
    conn: Connection,
    parquet_dir: PathBuf,
}

impl AnalyticsEngine {
    /// Create a new analytics engine
    pub fn new(parquet_dir: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let parquet_dir = parquet_dir.as_ref().to_path_buf();

        // Parquet is built-in in DuckDB 1.0+, no need to install/load
        info!(parquet_dir = ?parquet_dir, "Analytics engine initialized");

        Ok(Self { conn, parquet_dir })
    }

    /// Create a new analytics engine with a persistent database
    pub fn with_database(db_path: impl AsRef<Path>, parquet_dir: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(db_path.as_ref())?;
        let parquet_dir = parquet_dir.as_ref().to_path_buf();

        // Parquet is built-in in DuckDB 1.0+

        Ok(Self { conn, parquet_dir })
    }

    /// Register a Parquet file as a view
    pub fn register_parquet(&self, view_name: &str, filename: &str) -> Result<()> {
        let path = self.parquet_dir.join(filename);
        let sql = format!(
            "CREATE OR REPLACE VIEW {} AS SELECT * FROM read_parquet('{}')",
            view_name,
            path.display()
        );
        self.conn.execute(&sql, [])?;
        debug!(view_name, filename, "Registered Parquet file as view");
        Ok(())
    }

    /// Register all Parquet files in directory matching a pattern
    pub fn register_parquet_glob(&self, view_name: &str, pattern: &str) -> Result<()> {
        let path_pattern = self.parquet_dir.join(pattern);
        let sql = format!(
            "CREATE OR REPLACE VIEW {} AS SELECT * FROM read_parquet('{}')",
            view_name,
            path_pattern.display()
        );
        self.conn.execute(&sql, [])?;
        debug!(view_name, pattern, "Registered Parquet glob as view");
        Ok(())
    }

    /// Execute a raw SQL query and return results as JSON
    pub fn query_json(&self, sql: &str) -> Result<Vec<serde_json::Value>> {
        let mut stmt = self.conn.prepare(sql)?;
        let mut rows = stmt.query([])?;

        let mut results = Vec::new();
        let mut column_names: Option<Vec<String>> = None;

        while let Some(row) = rows.next()? {
            // Get column names on first row
            if column_names.is_none() {
                let stmt = row.as_ref();
                let count = stmt.column_count();
                column_names = Some(
                    (0..count)
                        .map(|i| {
                            stmt.column_name(i)
                                .map_or("col".to_string(), |s| s.to_string())
                        })
                        .collect(),
                );
            }

            let names = column_names.as_ref().unwrap();
            let mut obj = serde_json::Map::new();

            for (i, name) in names.iter().enumerate() {
                let value: duckdb::types::Value = row.get(i)?;
                let json_value = match value {
                    duckdb::types::Value::Null => serde_json::Value::Null,
                    duckdb::types::Value::Boolean(b) => serde_json::Value::Bool(b),
                    duckdb::types::Value::TinyInt(n) => serde_json::Value::Number(n.into()),
                    duckdb::types::Value::SmallInt(n) => serde_json::Value::Number(n.into()),
                    duckdb::types::Value::Int(n) => serde_json::Value::Number(n.into()),
                    duckdb::types::Value::BigInt(n) => serde_json::Value::Number(n.into()),
                    duckdb::types::Value::Float(f) => serde_json::Number::from_f64(f as f64)
                        .map(serde_json::Value::Number)
                        .unwrap_or(serde_json::Value::Null),
                    duckdb::types::Value::Double(f) => serde_json::Number::from_f64(f)
                        .map(serde_json::Value::Number)
                        .unwrap_or(serde_json::Value::Null),
                    duckdb::types::Value::Text(s) => serde_json::Value::String(s),
                    _ => serde_json::Value::String(format!("{:?}", value)),
                };
                obj.insert(name.clone(), json_value);
            }
            results.push(serde_json::Value::Object(obj));
        }

        Ok(results)
    }

    // ==================== Trade Analytics ====================

    /// Get trade volume by surface
    pub fn trade_volume_by_surface(&self) -> Result<Vec<SurfaceVolume>> {
        let sql = r#"
            SELECT
                surface_id,
                COUNT(*) as trade_count,
                SUM(quantity) as total_quantity,
                SUM(price * quantity) as total_value,
                AVG(price) as avg_price,
                MIN(price) as min_price,
                MAX(price) as max_price
            FROM trades
            GROUP BY surface_id
            ORDER BY total_value DESC
        "#;

        let mut stmt = self.conn.prepare(sql)?;
        let mut rows = stmt.query([])?;
        let mut results = Vec::new();

        while let Some(row) = rows.next()? {
            results.push(SurfaceVolume {
                surface_id: row.get(0)?,
                trade_count: row.get(1)?,
                total_quantity: row.get(2)?,
                total_value: row.get(3)?,
                avg_price: row.get(4)?,
                min_price: row.get(5)?,
                max_price: row.get(6)?,
            });
        }

        Ok(results)
    }

    /// Get trade volume over time (hourly buckets)
    pub fn trade_volume_by_hour(&self, surface_id: Option<&str>) -> Result<Vec<TimeVolume>> {
        let sql = if surface_id.is_some() {
            r#"
                SELECT
                    DATE_TRUNC('hour', TO_TIMESTAMP(timestamp)) as hour,
                    COUNT(*) as trade_count,
                    SUM(quantity) as total_quantity,
                    AVG(price) as avg_price
                FROM trades
                WHERE surface_id = ?
                GROUP BY hour
                ORDER BY hour
            "#
        } else {
            r#"
                SELECT
                    DATE_TRUNC('hour', TO_TIMESTAMP(timestamp)) as hour,
                    COUNT(*) as trade_count,
                    SUM(quantity) as total_quantity,
                    AVG(price) as avg_price
                FROM trades
                GROUP BY hour
                ORDER BY hour
            "#
        };

        let mut stmt = self.conn.prepare(sql)?;
        let mut rows = if let Some(sid) = surface_id {
            stmt.query([sid])?
        } else {
            stmt.query([])?
        };

        let mut results = Vec::new();
        while let Some(row) = rows.next()? {
            results.push(TimeVolume {
                time_bucket: row.get::<_, String>(0)?,
                trade_count: row.get(1)?,
                total_quantity: row.get(2)?,
                avg_price: row.get(3)?,
            });
        }

        Ok(results)
    }

    /// Get top traders by volume
    pub fn top_traders(&self, limit: usize) -> Result<Vec<TraderStats>> {
        let sql = format!(
            r#"
            SELECT
                hedger_id,
                COUNT(*) as trade_count,
                SUM(quantity) as total_quantity,
                SUM(CASE WHEN side = 'Buy' THEN quantity ELSE 0 END) as buy_quantity,
                SUM(CASE WHEN side = 'Sell' THEN quantity ELSE 0 END) as sell_quantity
            FROM (
                SELECT buyer_id as hedger_id, quantity, 'Buy' as side FROM trades
                UNION ALL
                SELECT seller_id as hedger_id, quantity, 'Sell' as side FROM trades
            )
            GROUP BY hedger_id
            ORDER BY total_quantity DESC
            LIMIT {}
        "#,
            limit
        );

        let mut stmt = self.conn.prepare(&sql)?;
        let mut rows = stmt.query([])?;
        let mut results = Vec::new();

        while let Some(row) = rows.next()? {
            results.push(TraderStats {
                hedger_id: row.get(0)?,
                trade_count: row.get(1)?,
                total_quantity: row.get(2)?,
                buy_quantity: row.get(3)?,
                sell_quantity: row.get(4)?,
            });
        }

        Ok(results)
    }

    // ==================== Order Analytics ====================

    /// Get order fill rate statistics
    pub fn order_fill_rates(&self) -> Result<Vec<FillRateStats>> {
        let sql = r#"
            SELECT
                surface_id,
                order_type,
                COUNT(*) as total_orders,
                SUM(CASE WHEN status = 'Filled' THEN 1 ELSE 0 END) as filled_orders,
                SUM(CASE WHEN status = 'PartiallyFilled' THEN 1 ELSE 0 END) as partial_orders,
                SUM(CASE WHEN status = 'Cancelled' THEN 1 ELSE 0 END) as cancelled_orders,
                AVG(CAST(filled_quantity AS DOUBLE) / CAST(quantity AS DOUBLE)) as avg_fill_rate
            FROM orders
            WHERE quantity > 0
            GROUP BY surface_id, order_type
            ORDER BY surface_id, order_type
        "#;

        let mut stmt = self.conn.prepare(sql)?;
        let mut rows = stmt.query([])?;
        let mut results = Vec::new();

        while let Some(row) = rows.next()? {
            results.push(FillRateStats {
                surface_id: row.get(0)?,
                order_type: row.get(1)?,
                total_orders: row.get(2)?,
                filled_orders: row.get(3)?,
                partial_orders: row.get(4)?,
                cancelled_orders: row.get(5)?,
                avg_fill_rate: row.get(6)?,
            });
        }

        Ok(results)
    }

    /// Get order latency statistics (time to fill)
    pub fn order_latency_stats(&self) -> Result<LatencyStats> {
        let sql = r#"
            SELECT
                AVG(updated_at - created_at) as avg_latency,
                MIN(updated_at - created_at) as min_latency,
                MAX(updated_at - created_at) as max_latency,
                PERCENTILE_CONT(0.5) WITHIN GROUP (ORDER BY updated_at - created_at) as p50_latency,
                PERCENTILE_CONT(0.95) WITHIN GROUP (ORDER BY updated_at - created_at) as p95_latency,
                PERCENTILE_CONT(0.99) WITHIN GROUP (ORDER BY updated_at - created_at) as p99_latency
            FROM orders
            WHERE status IN ('Filled', 'PartiallyFilled')
        "#;

        let mut stmt = self.conn.prepare(sql)?;
        let row = stmt.query_row([], |row| {
            Ok(LatencyStats {
                avg_latency_ms: row.get(0)?,
                min_latency_ms: row.get(1)?,
                max_latency_ms: row.get(2)?,
                p50_latency_ms: row.get(3)?,
                p95_latency_ms: row.get(4)?,
                p99_latency_ms: row.get(5)?,
            })
        })?;

        Ok(row)
    }

    // ==================== Position Analytics ====================

    /// Get position summary by surface
    pub fn position_summary(&self) -> Result<Vec<PositionSummary>> {
        let sql = r#"
            SELECT
                surface_id,
                position_type,
                COUNT(DISTINCT hedger_id) as unique_hedgers,
                SUM(ABS(quantity)) as total_open_interest,
                SUM(quantity) as net_position,
                SUM(unrealized_pnl) as total_unrealized_pnl,
                SUM(realized_pnl) as total_realized_pnl
            FROM positions
            GROUP BY surface_id, position_type
            ORDER BY surface_id, position_type
        "#;

        let mut stmt = self.conn.prepare(sql)?;
        let mut rows = stmt.query([])?;
        let mut results = Vec::new();

        while let Some(row) = rows.next()? {
            results.push(PositionSummary {
                surface_id: row.get(0)?,
                position_type: row.get(1)?,
                unique_hedgers: row.get(2)?,
                total_open_interest: row.get(3)?,
                net_position: row.get(4)?,
                total_unrealized_pnl: row.get(5)?,
                total_realized_pnl: row.get(6)?,
            });
        }

        Ok(results)
    }

    /// Get hedger position breakdown
    pub fn hedger_positions(&self, hedger_id: &str) -> Result<Vec<HedgerPosition>> {
        let sql = r#"
            SELECT
                surface_id,
                position_type,
                quantity,
                average_price,
                unrealized_pnl,
                realized_pnl,
                last_updated
            FROM positions
            WHERE hedger_id = ?
            ORDER BY surface_id, position_type
        "#;

        let mut stmt = self.conn.prepare(sql)?;
        let mut rows = stmt.query([hedger_id])?;
        let mut results = Vec::new();

        while let Some(row) = rows.next()? {
            results.push(HedgerPosition {
                surface_id: row.get(0)?,
                position_type: row.get(1)?,
                quantity: row.get(2)?,
                average_price: row.get(3)?,
                unrealized_pnl: row.get(4)?,
                realized_pnl: row.get(5)?,
                last_updated: row.get(6)?,
            });
        }

        Ok(results)
    }

    /// Get risk metrics by surface
    pub fn risk_metrics(&self) -> Result<Vec<RiskMetrics>> {
        let sql = r#"
            SELECT
                surface_id,
                SUM(ABS(quantity)) as total_exposure,
                MAX(ABS(quantity)) as max_position_size,
                COUNT(CASE WHEN quantity > 0 THEN 1 END) as long_positions,
                COUNT(CASE WHEN quantity < 0 THEN 1 END) as short_positions,
                SUM(unrealized_pnl) as total_unrealized_pnl,
                MIN(unrealized_pnl) as worst_unrealized_pnl
            FROM positions
            GROUP BY surface_id
            ORDER BY total_exposure DESC
        "#;

        let mut stmt = self.conn.prepare(sql)?;
        let mut rows = stmt.query([])?;
        let mut results = Vec::new();

        while let Some(row) = rows.next()? {
            results.push(RiskMetrics {
                surface_id: row.get(0)?,
                total_exposure: row.get(1)?,
                max_position_size: row.get(2)?,
                long_positions: row.get(3)?,
                short_positions: row.get(4)?,
                total_unrealized_pnl: row.get(5)?,
                worst_unrealized_pnl: row.get(6)?,
            });
        }

        Ok(results)
    }
}

// ==================== Result Types ====================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceVolume {
    pub surface_id: String,
    pub trade_count: i64,
    pub total_quantity: i64,
    pub total_value: i64,
    pub avg_price: f64,
    pub min_price: i64,
    pub max_price: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeVolume {
    pub time_bucket: String,
    pub trade_count: i64,
    pub total_quantity: i64,
    pub avg_price: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraderStats {
    pub hedger_id: String,
    pub trade_count: i64,
    pub total_quantity: i64,
    pub buy_quantity: i64,
    pub sell_quantity: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FillRateStats {
    pub surface_id: String,
    pub order_type: String,
    pub total_orders: i64,
    pub filled_orders: i64,
    pub partial_orders: i64,
    pub cancelled_orders: i64,
    pub avg_fill_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LatencyStats {
    pub avg_latency_ms: f64,
    pub min_latency_ms: f64,
    pub max_latency_ms: f64,
    pub p50_latency_ms: f64,
    pub p95_latency_ms: f64,
    pub p99_latency_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionSummary {
    pub surface_id: String,
    pub position_type: String,
    pub unique_hedgers: i64,
    pub total_open_interest: i64,
    pub net_position: i64,
    pub total_unrealized_pnl: i64,
    pub total_realized_pnl: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HedgerPosition {
    pub surface_id: String,
    pub position_type: String,
    pub quantity: i64,
    pub average_price: i64,
    pub unrealized_pnl: i64,
    pub realized_pnl: i64,
    pub last_updated: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskMetrics {
    pub surface_id: String,
    pub total_exposure: i64,
    pub max_position_size: i64,
    pub long_positions: i64,
    pub short_positions: i64,
    pub total_unrealized_pnl: i64,
    pub worst_unrealized_pnl: i64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analytics::parquet_export::{
        CompressionType, ExportConfig, OrderRecord, ParquetExporter, PositionRecord, TradeRecord,
    };
    use tempfile::tempdir;

    fn setup_test_data() -> (tempfile::TempDir, PathBuf) {
        let temp_dir = tempdir().unwrap();
        let parquet_dir = temp_dir.path().to_path_buf();

        // Create test Parquet files
        let config = ExportConfig {
            output_dir: parquet_dir.clone(),
            compression: CompressionType::None,
            max_rows_per_file: 1000,
            partition_by_date: false,
        };
        let exporter = ParquetExporter::new(config).unwrap();

        // Export trades
        let trades = vec![
            TradeRecord {
                trade_id: "t1".to_string(),
                surface_id: "SURFACE-A".to_string(),
                buyer_id: "hedger-1".to_string(),
                seller_id: "hedger-2".to_string(),
                price: 5000,
                quantity: 100,
                timestamp: 1700000000,
                buyer_order_id: "o1".to_string(),
                seller_order_id: "o2".to_string(),
            },
            TradeRecord {
                trade_id: "t2".to_string(),
                surface_id: "SURFACE-A".to_string(),
                buyer_id: "hedger-3".to_string(),
                seller_id: "hedger-1".to_string(),
                price: 5100,
                quantity: 50,
                timestamp: 1700000100,
                buyer_order_id: "o3".to_string(),
                seller_order_id: "o4".to_string(),
            },
            TradeRecord {
                trade_id: "t3".to_string(),
                surface_id: "SURFACE-B".to_string(),
                buyer_id: "hedger-2".to_string(),
                seller_id: "hedger-3".to_string(),
                price: 3000,
                quantity: 200,
                timestamp: 1700000200,
                buyer_order_id: "o5".to_string(),
                seller_order_id: "o6".to_string(),
            },
        ];
        exporter.export_trades(&trades, "trades.parquet").unwrap();

        // Export orders
        let orders = vec![
            OrderRecord {
                order_id: "o1".to_string(),
                surface_id: "SURFACE-A".to_string(),
                hedger_id: "hedger-1".to_string(),
                side: "Buy".to_string(),
                order_type: "Limit".to_string(),
                quantity: 100,
                price: Some(5000),
                status: "Filled".to_string(),
                filled_quantity: 100,
                created_at: 1700000000,
                updated_at: 1700000001,
            },
            OrderRecord {
                order_id: "o2".to_string(),
                surface_id: "SURFACE-A".to_string(),
                hedger_id: "hedger-2".to_string(),
                side: "Sell".to_string(),
                order_type: "Limit".to_string(),
                quantity: 100,
                price: Some(5000),
                status: "Filled".to_string(),
                filled_quantity: 100,
                created_at: 1699999990,
                updated_at: 1700000001,
            },
        ];
        exporter.export_orders(&orders, "orders.parquet").unwrap();

        // Export positions
        let positions = vec![
            PositionRecord {
                hedger_id: "hedger-1".to_string(),
                surface_id: "SURFACE-A".to_string(),
                position_type: "IntervalClaim".to_string(),
                quantity: 50,
                average_price: 5050,
                unrealized_pnl: 250,
                realized_pnl: 500,
                last_updated: 1700000100,
            },
            PositionRecord {
                hedger_id: "hedger-2".to_string(),
                surface_id: "SURFACE-A".to_string(),
                position_type: "IntervalClaim".to_string(),
                quantity: -100,
                average_price: 5000,
                unrealized_pnl: -500,
                realized_pnl: 0,
                last_updated: 1700000100,
            },
        ];
        exporter
            .export_positions(&positions, "positions.parquet")
            .unwrap();

        (temp_dir, parquet_dir)
    }

    #[test]
    fn test_analytics_engine_creation() {
        let temp_dir = tempdir().unwrap();
        let engine = AnalyticsEngine::new(temp_dir.path()).unwrap();
        assert!(engine.parquet_dir.exists());
    }

    #[test]
    fn test_register_parquet() {
        let (_temp_dir, parquet_dir) = setup_test_data();
        let engine = AnalyticsEngine::new(&parquet_dir).unwrap();

        engine.register_parquet("trades", "trades.parquet").unwrap();

        // Verify we can query the view
        let results = engine
            .query_json("SELECT COUNT(*) as cnt FROM trades")
            .unwrap();
        assert_eq!(results.len(), 1);
    }

    #[test]
    fn test_trade_volume_by_surface() {
        let (_temp_dir, parquet_dir) = setup_test_data();
        let engine = AnalyticsEngine::new(&parquet_dir).unwrap();
        engine.register_parquet("trades", "trades.parquet").unwrap();

        let volumes = engine.trade_volume_by_surface().unwrap();
        assert_eq!(volumes.len(), 2); // SURFACE-A and SURFACE-B

        let surface_a = volumes
            .iter()
            .find(|v| v.surface_id == "SURFACE-A")
            .unwrap();
        assert_eq!(surface_a.trade_count, 2);
        assert_eq!(surface_a.total_quantity, 150); // 100 + 50
    }

    #[test]
    fn test_top_traders() {
        let (_temp_dir, parquet_dir) = setup_test_data();
        let engine = AnalyticsEngine::new(&parquet_dir).unwrap();
        engine.register_parquet("trades", "trades.parquet").unwrap();

        let traders = engine.top_traders(10).unwrap();
        assert!(!traders.is_empty());

        // hedger-1 appears in all 3 trades (buyer t1, seller t2)
        let h1 = traders.iter().find(|t| t.hedger_id == "hedger-1");
        assert!(h1.is_some());
    }

    #[test]
    fn test_order_fill_rates() {
        let (_temp_dir, parquet_dir) = setup_test_data();
        let engine = AnalyticsEngine::new(&parquet_dir).unwrap();
        engine.register_parquet("orders", "orders.parquet").unwrap();

        let fill_rates = engine.order_fill_rates().unwrap();
        assert!(!fill_rates.is_empty());

        let limit_orders = fill_rates
            .iter()
            .find(|f| f.order_type == "Limit" && f.surface_id == "SURFACE-A")
            .unwrap();
        assert_eq!(limit_orders.filled_orders, 2);
        assert!((limit_orders.avg_fill_rate - 1.0).abs() < 0.01); // All filled
    }

    #[test]
    fn test_position_summary() {
        let (_temp_dir, parquet_dir) = setup_test_data();
        let engine = AnalyticsEngine::new(&parquet_dir).unwrap();
        engine
            .register_parquet("positions", "positions.parquet")
            .unwrap();

        let summary = engine.position_summary().unwrap();
        assert!(!summary.is_empty());

        let surface_a = summary
            .iter()
            .find(|s| s.surface_id == "SURFACE-A")
            .unwrap();
        assert_eq!(surface_a.unique_hedgers, 2);
    }

    #[test]
    fn test_hedger_positions() {
        let (_temp_dir, parquet_dir) = setup_test_data();
        let engine = AnalyticsEngine::new(&parquet_dir).unwrap();
        engine
            .register_parquet("positions", "positions.parquet")
            .unwrap();

        let positions = engine.hedger_positions("hedger-1").unwrap();
        assert_eq!(positions.len(), 1);
        assert_eq!(positions[0].quantity, 50);
    }

    #[test]
    fn test_raw_query() {
        let (_temp_dir, parquet_dir) = setup_test_data();
        let engine = AnalyticsEngine::new(&parquet_dir).unwrap();
        engine.register_parquet("trades", "trades.parquet").unwrap();

        let results = engine
            .query_json("SELECT surface_id, SUM(quantity) as vol FROM trades GROUP BY surface_id")
            .unwrap();

        assert_eq!(results.len(), 2);
    }
}
