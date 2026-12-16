//! DuckDB Analytics Storage Backend
//!
//! High-performance embedded analytics using DuckDB.
//! Supports columnar storage, efficient aggregations, and Parquet export.

#[cfg(feature = "duckdb-backend")]
mod implementation {
    use async_trait::async_trait;
    use chrono::{DateTime, Utc};
    use duckdb::{params, Connection};
    use std::sync::{Arc, Mutex};
    use uuid::Uuid;

    use crate::store::*;
    use crate::types::*;

    /// DuckDB-based analytics store.
    ///
    /// Timestamps are stored as `TIMESTAMP` (UTC) and read back through
    /// `strftime(..., '%Y-%m-%dT%H:%M:%S.%fZ')` so they parse as RFC 3339.
    pub struct DuckDBStore {
        conn: Arc<Mutex<Connection>>,
        #[allow(dead_code)]
        db_path: Option<String>,
    }

    impl DuckDBStore {
        /// Create an in-memory DuckDB store
        pub fn in_memory() -> AnalyticsResult<Self> {
            let conn = Connection::open_in_memory()
                .map_err(|e| AnalyticsError::Connection(e.to_string()))?;

            let store = Self {
                conn: Arc::new(Mutex::new(conn)),
                db_path: None,
            };

            store.initialize_schema()?;
            Ok(store)
        }

        /// Create a file-backed DuckDB store
        pub fn open(path: &str) -> AnalyticsResult<Self> {
            let conn =
                Connection::open(path).map_err(|e| AnalyticsError::Connection(e.to_string()))?;

            let store = Self {
                conn: Arc::new(Mutex::new(conn)),
                db_path: Some(path.to_string()),
            };

            store.initialize_schema()?;
            Ok(store)
        }

        /// Initialize database schema
        fn initialize_schema(&self) -> AnalyticsResult<()> {
            let conn = self.conn.lock().unwrap();

            // Prices table
            conn.execute(
                r#"
                CREATE TABLE IF NOT EXISTS prices (
                    id VARCHAR PRIMARY KEY,
                    surface_id VARCHAR NOT NULL,
                    timestamp TIMESTAMP NOT NULL,
                    bid DOUBLE,
                    ask DOUBLE,
                    mid DOUBLE NOT NULL,
                    trade_price DOUBLE,
                    volume BIGINT,
                    source VARCHAR NOT NULL
                )
                "#,
                [],
            )
            .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            // Index on surface_id and timestamp for efficient queries
            conn.execute(
                "CREATE INDEX IF NOT EXISTS idx_prices_surface_time ON prices(surface_id, timestamp)",
                [],
            )
            .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            // Probability curves table
            conn.execute(
                r#"
                CREATE TABLE IF NOT EXISTS probability_curves (
                    id VARCHAR PRIMARY KEY,
                    surface_id VARCHAR NOT NULL,
                    timestamp TIMESTAMP NOT NULL,
                    resolution_date TIMESTAMP NOT NULL,
                    days_to_resolution INTEGER NOT NULL,
                    implied_probability DOUBLE NOT NULL,
                    curve_points_json VARCHAR,
                    confidence_lower DOUBLE NOT NULL,
                    confidence_upper DOUBLE NOT NULL,
                    method VARCHAR NOT NULL
                )
                "#,
                [],
            )
            .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            conn.execute(
                "CREATE INDEX IF NOT EXISTS idx_curves_surface_time ON probability_curves(surface_id, timestamp)",
                [],
            )
            .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            // Heatmaps table
            conn.execute(
                r#"
                CREATE TABLE IF NOT EXISTS heatmaps (
                    id VARCHAR PRIMARY KEY,
                    surface_id VARCHAR NOT NULL,
                    timestamp TIMESTAMP NOT NULL,
                    resolution_date TIMESTAMP NOT NULL,
                    cells_json VARCHAR,
                    max_delta DOUBLE NOT NULL,
                    min_delta DOUBLE NOT NULL,
                    avg_delta DOUBLE NOT NULL
                )
                "#,
                [],
            )
            .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            conn.execute(
                "CREATE INDEX IF NOT EXISTS idx_heatmaps_surface_time ON heatmaps(surface_id, timestamp)",
                [],
            )
            .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            Ok(())
        }

        /// Export data to Parquet file
        pub fn export_to_parquet(&self, table: &str, path: &str) -> AnalyticsResult<()> {
            let conn = self.conn.lock().unwrap();
            conn.execute(
                &format!("COPY {} TO '{}' (FORMAT PARQUET)", table, path),
                [],
            )
            .map_err(|e| AnalyticsError::Query(e.to_string()))?;
            Ok(())
        }
    }

    #[async_trait]
    impl AnalyticsStore for DuckDBStore {
        fn backend_name(&self) -> &str {
            "duckdb"
        }

        async fn health_check(&self) -> AnalyticsResult<bool> {
            let conn = self.conn.lock().unwrap();
            conn.execute("SELECT 1", [])
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;
            Ok(true)
        }

        // ============ Price/Trade Data ============

        async fn store_price(&self, price: PriceObservation) -> AnalyticsResult<()> {
            let conn = self.conn.lock().unwrap();
            conn.execute(
                r#"
                INSERT INTO prices (id, surface_id, timestamp, bid, ask, mid, trade_price, volume, source)
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
                "#,
                params![
                    price.id.to_string(),
                    price.surface_id,
                    price.timestamp.to_rfc3339(),
                    price.bid,
                    price.ask,
                    price.mid,
                    price.trade_price,
                    price.volume.map(|v| v as i64),
                    price.source,
                ],
            )
            .map_err(|e| AnalyticsError::Query(e.to_string()))?;
            Ok(())
        }

        async fn store_prices_batch(&self, prices: Vec<PriceObservation>) -> AnalyticsResult<()> {
            let conn = self.conn.lock().unwrap();

            // Use a transaction for batch insert
            conn.execute("BEGIN TRANSACTION", [])
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            for price in prices {
                conn.execute(
                    r#"
                    INSERT INTO prices (id, surface_id, timestamp, bid, ask, mid, trade_price, volume, source)
                    VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
                    "#,
                    params![
                        price.id.to_string(),
                        price.surface_id,
                        price.timestamp.to_rfc3339(),
                        price.bid,
                        price.ask,
                        price.mid,
                        price.trade_price,
                        price.volume.map(|v| v as i64),
                        price.source,
                    ],
                )
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;
            }

            conn.execute("COMMIT", [])
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            Ok(())
        }

        async fn query_prices(
            &self,
            surface_id: &str,
            from: DateTime<Utc>,
            to: DateTime<Utc>,
            _resolution: TimeResolution,
        ) -> AnalyticsResult<Vec<PriceObservation>> {
            let conn = self.conn.lock().unwrap();
            let mut stmt = conn
                .prepare(
                    r#"
                    SELECT id, surface_id, strftime(timestamp, '%Y-%m-%dT%H:%M:%S.%fZ'), bid, ask, mid, trade_price, volume, source
                    FROM prices
                    WHERE surface_id = ? AND timestamp >= ? AND timestamp <= ?
                    ORDER BY timestamp
                    "#,
                )
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            let rows = stmt
                .query_map(
                    params![surface_id, from.to_rfc3339(), to.to_rfc3339()],
                    |row| {
                        let id_str: String = row.get(0)?;
                        let ts_str: String = row.get(2)?;
                        Ok(PriceObservation {
                            id: Uuid::parse_str(&id_str).unwrap_or_else(|_| Uuid::new_v4()),
                            surface_id: row.get(1)?,
                            timestamp: DateTime::parse_from_rfc3339(&ts_str)
                                .map(|dt| dt.with_timezone(&Utc))
                                .unwrap_or_else(|_| Utc::now()),
                            bid: row.get(3)?,
                            ask: row.get(4)?,
                            mid: row.get(5)?,
                            trade_price: row.get(6)?,
                            volume: row.get::<_, Option<i64>>(7)?.map(|v| v as u64),
                            source: row.get(8)?,
                        })
                    },
                )
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            let prices: Vec<PriceObservation> = rows.filter_map(|r| r.ok()).collect();
            Ok(prices)
        }

        async fn get_latest_price(
            &self,
            surface_id: &str,
        ) -> AnalyticsResult<Option<PriceObservation>> {
            let conn = self.conn.lock().unwrap();
            let mut stmt = conn
                .prepare(
                    r#"
                    SELECT id, surface_id, strftime(timestamp, '%Y-%m-%dT%H:%M:%S.%fZ'), bid, ask, mid, trade_price, volume, source
                    FROM prices
                    WHERE surface_id = ?
                    ORDER BY timestamp DESC
                    LIMIT 1
                    "#,
                )
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            let result = stmt
                .query_row(params![surface_id], |row| {
                    let id_str: String = row.get(0)?;
                    let ts_str: String = row.get(2)?;
                    Ok(PriceObservation {
                        id: Uuid::parse_str(&id_str).unwrap_or_else(|_| Uuid::new_v4()),
                        surface_id: row.get(1)?,
                        timestamp: DateTime::parse_from_rfc3339(&ts_str)
                            .map(|dt| dt.with_timezone(&Utc))
                            .unwrap_or_else(|_| Utc::now()),
                        bid: row.get(3)?,
                        ask: row.get(4)?,
                        mid: row.get(5)?,
                        trade_price: row.get(6)?,
                        volume: row.get::<_, Option<i64>>(7)?.map(|v| v as u64),
                        source: row.get(8)?,
                    })
                })
                .ok();

            Ok(result)
        }

        // ============ Probability Curves ============

        async fn store_probability_curve(&self, curve: ProbabilityCurve) -> AnalyticsResult<()> {
            let conn = self.conn.lock().unwrap();
            let curve_points_json = serde_json::to_string(&curve.curve_points).unwrap_or_default();
            let method = format!("{:?}", curve.method);

            conn.execute(
                r#"
                INSERT INTO probability_curves
                (id, surface_id, timestamp, resolution_date, days_to_resolution,
                 implied_probability, curve_points_json, confidence_lower, confidence_upper, method)
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                "#,
                params![
                    curve.id.to_string(),
                    curve.surface_id,
                    curve.timestamp.to_rfc3339(),
                    curve.resolution_date.to_rfc3339(),
                    curve.days_to_resolution,
                    curve.implied_probability,
                    curve_points_json,
                    curve.confidence_lower,
                    curve.confidence_upper,
                    method,
                ],
            )
            .map_err(|e| AnalyticsError::Query(e.to_string()))?;
            Ok(())
        }

        async fn query_probability_curves(
            &self,
            surface_id: &str,
            from: DateTime<Utc>,
            to: DateTime<Utc>,
        ) -> AnalyticsResult<Vec<ProbabilityCurve>> {
            let conn = self.conn.lock().unwrap();
            let mut stmt = conn
                .prepare(
                    r#"
                    SELECT id, surface_id, strftime(timestamp, '%Y-%m-%dT%H:%M:%S.%fZ'), strftime(resolution_date, '%Y-%m-%dT%H:%M:%S.%fZ'), days_to_resolution,
                           implied_probability, curve_points_json, confidence_lower, confidence_upper, method
                    FROM probability_curves
                    WHERE surface_id = ? AND timestamp >= ? AND timestamp <= ?
                    ORDER BY timestamp
                    "#,
                )
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            let rows = stmt
                .query_map(
                    params![surface_id, from.to_rfc3339(), to.to_rfc3339()],
                    |row| {
                        let id_str: String = row.get(0)?;
                        let ts_str: String = row.get(2)?;
                        let res_str: String = row.get(3)?;
                        let points_json: String = row.get(6)?;
                        let method_str: String = row.get(9)?;

                        Ok(ProbabilityCurve {
                            id: Uuid::parse_str(&id_str).unwrap_or_else(|_| Uuid::new_v4()),
                            surface_id: row.get(1)?,
                            timestamp: DateTime::parse_from_rfc3339(&ts_str)
                                .map(|dt| dt.with_timezone(&Utc))
                                .unwrap_or_else(|_| Utc::now()),
                            resolution_date: DateTime::parse_from_rfc3339(&res_str)
                                .map(|dt| dt.with_timezone(&Utc))
                                .unwrap_or_else(|_| Utc::now()),
                            days_to_resolution: row.get(4)?,
                            implied_probability: row.get(5)?,
                            curve_points: serde_json::from_str(&points_json).unwrap_or_default(),
                            confidence_lower: row.get(7)?,
                            confidence_upper: row.get(8)?,
                            method: match method_str.as_str() {
                                "MarketPrice" => ProbabilityMethod::MarketPrice,
                                "VWAPAdjusted" => ProbabilityMethod::VWAPAdjusted,
                                "Bayesian" => ProbabilityMethod::Bayesian,
                                _ => ProbabilityMethod::Ensemble,
                            },
                        })
                    },
                )
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            let curves: Vec<ProbabilityCurve> = rows.filter_map(|r| r.ok()).collect();
            Ok(curves)
        }

        async fn get_latest_probability_curve(
            &self,
            surface_id: &str,
        ) -> AnalyticsResult<Option<ProbabilityCurve>> {
            let curves = self
                .query_probability_curves(
                    surface_id,
                    DateTime::from_timestamp(0, 0).unwrap(),
                    Utc::now(),
                )
                .await?;
            Ok(curves.into_iter().last())
        }

        // ============ Heatmap Data ============

        async fn store_heatmap(&self, heatmap: DeltaHeatmap) -> AnalyticsResult<()> {
            let conn = self.conn.lock().unwrap();
            let cells_json = serde_json::to_string(&heatmap.cells).unwrap_or_default();

            conn.execute(
                r#"
                INSERT INTO heatmaps
                (id, surface_id, timestamp, resolution_date, cells_json, max_delta, min_delta, avg_delta)
                VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                "#,
                params![
                    heatmap.id.to_string(),
                    heatmap.surface_id,
                    heatmap.timestamp.to_rfc3339(),
                    heatmap.resolution_date.to_rfc3339(),
                    cells_json,
                    heatmap.max_delta,
                    heatmap.min_delta,
                    heatmap.avg_delta,
                ],
            )
            .map_err(|e| AnalyticsError::Query(e.to_string()))?;
            Ok(())
        }

        async fn query_heatmaps(
            &self,
            surface_id: &str,
            from: DateTime<Utc>,
            to: DateTime<Utc>,
        ) -> AnalyticsResult<Vec<DeltaHeatmap>> {
            let conn = self.conn.lock().unwrap();
            let mut stmt = conn
                .prepare(
                    r#"
                    SELECT id, surface_id, strftime(timestamp, '%Y-%m-%dT%H:%M:%S.%fZ'), strftime(resolution_date, '%Y-%m-%dT%H:%M:%S.%fZ'), cells_json, max_delta, min_delta, avg_delta
                    FROM heatmaps
                    WHERE surface_id = ? AND timestamp >= ? AND timestamp <= ?
                    ORDER BY timestamp
                    "#,
                )
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            let rows = stmt
                .query_map(
                    params![surface_id, from.to_rfc3339(), to.to_rfc3339()],
                    |row| {
                        let id_str: String = row.get(0)?;
                        let ts_str: String = row.get(2)?;
                        let res_str: String = row.get(3)?;
                        let cells_json: String = row.get(4)?;

                        Ok(DeltaHeatmap {
                            id: Uuid::parse_str(&id_str).unwrap_or_else(|_| Uuid::new_v4()),
                            surface_id: row.get(1)?,
                            timestamp: DateTime::parse_from_rfc3339(&ts_str)
                                .map(|dt| dt.with_timezone(&Utc))
                                .unwrap_or_else(|_| Utc::now()),
                            resolution_date: DateTime::parse_from_rfc3339(&res_str)
                                .map(|dt| dt.with_timezone(&Utc))
                                .unwrap_or_else(|_| Utc::now()),
                            cells: serde_json::from_str(&cells_json).unwrap_or_default(),
                            max_delta: row.get(5)?,
                            min_delta: row.get(6)?,
                            avg_delta: row.get(7)?,
                        })
                    },
                )
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            let heatmaps: Vec<DeltaHeatmap> = rows.filter_map(|r| r.ok()).collect();
            Ok(heatmaps)
        }

        async fn get_latest_heatmap(
            &self,
            surface_id: &str,
        ) -> AnalyticsResult<Option<DeltaHeatmap>> {
            let heatmaps = self
                .query_heatmaps(
                    surface_id,
                    DateTime::from_timestamp(0, 0).unwrap(),
                    Utc::now(),
                )
                .await?;
            Ok(heatmaps.into_iter().last())
        }

        // ============ Aggregations ============

        async fn get_ohlcv(
            &self,
            surface_id: &str,
            from: DateTime<Utc>,
            to: DateTime<Utc>,
            resolution: TimeResolution,
        ) -> AnalyticsResult<Vec<OHLCVBar>> {
            let conn = self.conn.lock().unwrap();
            let interval = resolution.as_sql_interval();

            let query = format!(
                r#"
                SELECT
                    strftime(time_bucket(INTERVAL '{}', timestamp), '%Y-%m-%dT%H:%M:%S.%fZ') as bucket,
                    FIRST(mid) as open,
                    MAX(mid) as high,
                    MIN(mid) as low,
                    LAST(mid) as close,
                    COALESCE(SUM(volume), 0) as volume,
                    COUNT(*) FILTER (WHERE trade_price IS NOT NULL) as trade_count
                FROM prices
                WHERE surface_id = ? AND timestamp >= ? AND timestamp <= ?
                GROUP BY bucket
                ORDER BY bucket
                "#,
                interval
            );

            let mut stmt = conn
                .prepare(&query)
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            let rows = stmt
                .query_map(
                    params![surface_id, from.to_rfc3339(), to.to_rfc3339()],
                    |row| {
                        let ts_str: String = row.get(0)?;
                        Ok(OHLCVBar {
                            timestamp: DateTime::parse_from_rfc3339(&ts_str)
                                .map(|dt| dt.with_timezone(&Utc))
                                .unwrap_or_else(|_| Utc::now()),
                            open: row.get(1)?,
                            high: row.get(2)?,
                            low: row.get(3)?,
                            close: row.get(4)?,
                            volume: row.get::<_, i64>(5)? as u64,
                            trade_count: row.get::<_, i64>(6)? as u64,
                        })
                    },
                )
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            let bars: Vec<OHLCVBar> = rows.filter_map(|r| r.ok()).collect();
            Ok(bars)
        }

        async fn get_volume_profile(
            &self,
            surface_id: &str,
            from: DateTime<Utc>,
            to: DateTime<Utc>,
            bucket_count: usize,
        ) -> AnalyticsResult<VolumeProfile> {
            let conn = self.conn.lock().unwrap();

            // Get min/max prices
            let mut stmt = conn
                .prepare(
                    r#"
                    SELECT MIN(mid), MAX(mid)
                    FROM prices
                    WHERE surface_id = ? AND timestamp >= ? AND timestamp <= ?
                    "#,
                )
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            let (min_price, max_price): (f64, f64) = stmt
                .query_row(
                    params![surface_id, from.to_rfc3339(), to.to_rfc3339()],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            let bucket_size = (max_price - min_price) / bucket_count as f64;

            // Get volume by bucket
            let query = r#"
                SELECT
                    FLOOR((mid - ?) / ?) as bucket_idx,
                    SUM(COALESCE(volume, 0)) as volume
                FROM prices
                WHERE surface_id = ? AND timestamp >= ? AND timestamp <= ? AND volume IS NOT NULL
                GROUP BY bucket_idx
                ORDER BY bucket_idx
                "#
            .to_string();

            let mut stmt = conn
                .prepare(&query)
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            let rows = stmt
                .query_map(
                    params![
                        min_price,
                        bucket_size,
                        surface_id,
                        from.to_rfc3339(),
                        to.to_rfc3339()
                    ],
                    |row| {
                        let idx: i64 = row.get(0)?;
                        let vol: i64 = row.get(1)?;
                        let price = min_price + (idx as f64 + 0.5) * bucket_size;
                        Ok(VolumeBucket {
                            price,
                            volume: vol as u64,
                            buy_volume: 0,
                            sell_volume: 0,
                        })
                    },
                )
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            let buckets: Vec<VolumeBucket> = rows.filter_map(|r| r.ok()).collect();

            let poc = buckets
                .iter()
                .max_by_key(|b| b.volume)
                .map(|b| b.price)
                .unwrap_or(0.0);

            Ok(VolumeProfile {
                surface_id: surface_id.to_string(),
                from,
                to,
                buckets,
                poc,
                value_area_high: max_price,
                value_area_low: min_price,
            })
        }

        async fn get_twap(
            &self,
            surface_id: &str,
            from: DateTime<Utc>,
            to: DateTime<Utc>,
        ) -> AnalyticsResult<f64> {
            let conn = self.conn.lock().unwrap();
            let mut stmt = conn
                .prepare(
                    r#"
                    WITH intervals AS (
                        SELECT mid, rowid, timestamp,
                               epoch_us(LEAD(timestamp, 1, CAST($3 AS TIMESTAMP))
                                   OVER (ORDER BY timestamp, rowid)) - epoch_us(timestamp) AS duration
                        FROM prices
                        WHERE surface_id = $1 AND timestamp >= $2 AND timestamp <= $3
                    )
                    SELECT COALESCE(
                        SUM(mid * duration) / NULLIF(SUM(duration), 0),
                        LAST(mid ORDER BY timestamp, rowid)
                    )
                    FROM intervals
                    "#,
                )
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            let twap: Option<f64> = stmt
                .query_row(
                    params![surface_id, from.to_rfc3339(), to.to_rfc3339()],
                    |row| row.get(0),
                )
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;

            twap.ok_or_else(|| {
                AnalyticsError::NotFound(format!("No prices for {} in range", surface_id))
            })
        }

        async fn get_vwap(
            &self,
            surface_id: &str,
            from: DateTime<Utc>,
            to: DateTime<Utc>,
        ) -> AnalyticsResult<f64> {
            // Release the connection lock before any `.await` so the future stays `Send`.
            let result: Option<f64> = {
                let conn = self.conn.lock().unwrap();
                let mut stmt = conn
                    .prepare(
                        r#"
                        SELECT SUM(mid * volume) / NULLIF(SUM(volume), 0)
                        FROM prices
                        WHERE surface_id = ? AND timestamp >= ? AND timestamp <= ? AND volume IS NOT NULL
                        "#,
                    )
                    .map_err(|e| AnalyticsError::Query(e.to_string()))?;

                let result: Option<f64> = stmt
                    .query_row(
                        params![surface_id, from.to_rfc3339(), to.to_rfc3339()],
                        |row| row.get(0),
                    )
                    .ok()
                    .flatten();
                result
            };

            match result {
                Some(vwap) => Ok(vwap),
                None => self.get_twap(surface_id, from, to).await,
            }
        }

        // ============ Cross-Surface Analytics ============

        async fn get_correlation_matrix(
            &self,
            surface_ids: &[String],
            from: DateTime<Utc>,
            to: DateTime<Utc>,
        ) -> AnalyticsResult<CorrelationMatrix> {
            // For DuckDB, we'll use SQL-based correlation calculation
            let conn = self.conn.lock().unwrap();
            let n = surface_ids.len();
            let mut correlations = vec![0.0; n * n];

            for i in 0..n {
                for j in 0..n {
                    if i == j {
                        correlations[i * n + j] = 1.0;
                    } else {
                        let query = r#"
                            SELECT CORR(a.mid, b.mid)
                            FROM prices a
                            JOIN prices b ON a.timestamp = b.timestamp
                            WHERE a.surface_id = ? AND b.surface_id = ?
                            AND a.timestamp >= ? AND a.timestamp <= ?
                        "#;

                        let mut stmt = conn
                            .prepare(query)
                            .map_err(|e| AnalyticsError::Query(e.to_string()))?;

                        let corr: Option<f64> = stmt
                            .query_row(
                                params![
                                    &surface_ids[i],
                                    &surface_ids[j],
                                    from.to_rfc3339(),
                                    to.to_rfc3339()
                                ],
                                |row| row.get(0),
                            )
                            .ok()
                            .flatten();

                        correlations[i * n + j] = corr.unwrap_or(0.0);
                    }
                }
            }

            Ok(CorrelationMatrix {
                surface_ids: surface_ids.to_vec(),
                correlations,
                from,
                to,
                data_points: 0,
            })
        }

        async fn get_category_stats(
            &self,
            _category: &str,
            from: DateTime<Utc>,
            to: DateTime<Utc>,
        ) -> AnalyticsResult<CategoryStats> {
            // Simplified - would need category metadata
            Ok(CategoryStats {
                category: _category.to_string(),
                surface_count: 0,
                total_volume: 0,
                avg_probability: 0.0,
                avg_spread: 0.0,
                volatility: 0.0,
                most_active_surface: None,
                from,
                to,
            })
        }

        // ============ Maintenance ============

        async fn compact(&self) -> AnalyticsResult<()> {
            let conn = self.conn.lock().unwrap();
            conn.execute("CHECKPOINT", [])
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;
            Ok(())
        }

        async fn get_storage_stats(&self) -> AnalyticsResult<StorageStats> {
            let conn = self.conn.lock().unwrap();

            let mut stmt = conn
                .prepare("SELECT COUNT(*) FROM prices")
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;
            let price_count: i64 = stmt.query_row([], |row| row.get(0)).unwrap_or(0);

            let mut stmt = conn
                .prepare(
                    "SELECT strftime(MIN(timestamp), '%Y-%m-%dT%H:%M:%S.%fZ'), strftime(MAX(timestamp), '%Y-%m-%dT%H:%M:%S.%fZ') FROM prices",
                )
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;
            let (oldest, newest): (Option<String>, Option<String>) = stmt
                .query_row([], |row| Ok((row.get(0)?, row.get(1)?)))
                .unwrap_or((None, None));

            let mut stmt = conn
                .prepare("SELECT COUNT(DISTINCT surface_id) FROM prices")
                .map_err(|e| AnalyticsError::Query(e.to_string()))?;
            let surface_count: i64 = stmt.query_row([], |row| row.get(0)).unwrap_or(0);

            Ok(StorageStats {
                backend: "duckdb".to_string(),
                total_records: price_count as u64,
                disk_usage_bytes: None,
                memory_usage_bytes: None,
                oldest_record: oldest.and_then(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .map(|dt| dt.with_timezone(&Utc))
                        .ok()
                }),
                newest_record: newest.and_then(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .map(|dt| dt.with_timezone(&Utc))
                        .ok()
                }),
                surface_count: surface_count as u64,
            })
        }
    }
}

#[cfg(feature = "duckdb-backend")]
pub use implementation::DuckDBStore;

#[cfg(all(test, feature = "duckdb-backend"))]
mod tests {
    use super::*;
    use crate::store::AnalyticsStore;
    use crate::types::PriceObservation;

    #[tokio::test]
    async fn test_duckdb_store_creation() {
        let store = DuckDBStore::in_memory().unwrap();
        assert!(store.health_check().await.unwrap());
    }

    #[tokio::test]
    async fn test_duckdb_price_storage() {
        let store = DuckDBStore::in_memory().unwrap();

        let price = PriceObservation::new("FDA-DRUG-001", 0.65, "test");
        store.store_price(price).await.unwrap();

        let latest = store.get_latest_price("FDA-DRUG-001").await.unwrap();
        assert!(latest.is_some());
        assert_eq!(latest.unwrap().mid, 0.65);
    }

    #[tokio::test]
    async fn test_duckdb_batch_storage() {
        let store = DuckDBStore::in_memory().unwrap();

        let prices: Vec<PriceObservation> = (0..100)
            .map(|i| PriceObservation::new("FDA-DRUG-001", 0.50 + (i as f64 * 0.001), "test"))
            .collect();

        store.store_prices_batch(prices).await.unwrap();

        let stats = store.get_storage_stats().await.unwrap();
        assert_eq!(stats.total_records, 100);
    }

    #[tokio::test]
    async fn test_duckdb_twap() {
        let store = DuckDBStore::in_memory().unwrap();
        crate::store::tests::check_twap(&store).await;
    }

    #[tokio::test]
    async fn test_duckdb_twap_boundaries() {
        let store = DuckDBStore::in_memory().unwrap();
        crate::store::tests::check_twap_boundaries(&store).await;
    }
}
