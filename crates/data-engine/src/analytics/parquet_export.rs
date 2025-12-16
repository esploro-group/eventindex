use anyhow::{Result, anyhow};
use parquet::arrow::ArrowWriter;
use parquet::file::properties::WriterProperties;
use parquet::basic::Compression;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tracing::info;
use chrono::{DateTime, Utc};

/// Trade record for Parquet export
#[derive(Debug, Clone)]
pub struct TradeRecord {
    pub trade_id: String,
    pub surface_id: String,
    pub buyer_id: String,
    pub seller_id: String,
    pub price: i64,
    pub quantity: i64,
    pub timestamp: i64,
    pub buyer_order_id: String,
    pub seller_order_id: String,
}

/// Order record for Parquet export
#[derive(Debug, Clone)]
pub struct OrderRecord {
    pub order_id: String,
    pub surface_id: String,
    pub hedger_id: String,
    pub side: String,        // "Buy" or "Sell"
    pub order_type: String,  // "Market", "Limit", "IntervalClaim", "EdgeStrike"
    pub quantity: i64,
    pub price: Option<i64>,
    pub status: String,      // "Pending", "PartiallyFilled", "Filled", "Cancelled"
    pub filled_quantity: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Position record for Parquet export
#[derive(Debug, Clone)]
pub struct PositionRecord {
    pub hedger_id: String,
    pub surface_id: String,
    pub position_type: String,  // "IntervalClaim", "EdgeStrike"
    pub quantity: i64,
    pub average_price: i64,
    pub unrealized_pnl: i64,
    pub realized_pnl: i64,
    pub last_updated: i64,
}

/// Audit event record for Parquet export
#[derive(Debug, Clone)]
pub struct AuditRecord {
    pub event_id: String,
    pub sequence: i64,
    pub timestamp: i64,
    pub event_type: String,
    pub severity: String,
    pub actor: String,
    pub surface_id: Option<String>,
    pub order_id: Option<String>,
    pub trade_id: Option<String>,
    pub payload_json: String,
}

/// Configuration for Parquet export
#[derive(Debug, Clone)]
pub struct ExportConfig {
    /// Output directory for Parquet files
    pub output_dir: PathBuf,
    /// Compression algorithm
    pub compression: CompressionType,
    /// Maximum rows per file
    pub max_rows_per_file: usize,
    /// Whether to partition by date
    pub partition_by_date: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum CompressionType {
    None,
    Snappy,
    Gzip,
    Zstd,
}

impl Default for ExportConfig {
    fn default() -> Self {
        Self {
            output_dir: PathBuf::from("./data/exports"),
            compression: CompressionType::Snappy,
            max_rows_per_file: 100_000,
            partition_by_date: true,
        }
    }
}

impl CompressionType {
    fn to_parquet(&self) -> Compression {
        match self {
            CompressionType::None => Compression::UNCOMPRESSED,
            CompressionType::Snappy => Compression::SNAPPY,
            CompressionType::Gzip => Compression::GZIP(Default::default()),
            CompressionType::Zstd => Compression::ZSTD(Default::default()),
        }
    }
}

/// Parquet exporter for analytics data using Arrow
pub struct ParquetExporter {
    config: ExportConfig,
}

impl ParquetExporter {
    pub fn new(config: ExportConfig) -> Result<Self> {
        // Ensure output directory exists
        std::fs::create_dir_all(&config.output_dir)?;

        Ok(Self { config })
    }

    /// Export trades to Parquet using Arrow
    pub fn export_trades(&self, trades: &[TradeRecord], filename: &str) -> Result<PathBuf> {
        use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
        use parquet::arrow::ArrowWriter;
        use parquet::file::properties::WriterProperties;

        // Build Arrow arrays
        let trade_ids: Vec<&str> = trades.iter().map(|t| t.trade_id.as_str()).collect();
        let surface_ids: Vec<&str> = trades.iter().map(|t| t.surface_id.as_str()).collect();
        let buyer_ids: Vec<&str> = trades.iter().map(|t| t.buyer_id.as_str()).collect();
        let seller_ids: Vec<&str> = trades.iter().map(|t| t.seller_id.as_str()).collect();
        let prices: Vec<i64> = trades.iter().map(|t| t.price).collect();
        let quantities: Vec<i64> = trades.iter().map(|t| t.quantity).collect();
        let timestamps: Vec<i64> = trades.iter().map(|t| t.timestamp).collect();
        let buyer_order_ids: Vec<&str> = trades.iter().map(|t| t.buyer_order_id.as_str()).collect();
        let seller_order_ids: Vec<&str> = trades.iter().map(|t| t.seller_order_id.as_str()).collect();

        // Create Arrow arrays
        use parquet::arrow::arrow_reader::ArrowReaderOptions;

        let trade_id_array = arrow_array::StringArray::from(trade_ids);
        let surface_id_array = arrow_array::StringArray::from(surface_ids);
        let buyer_id_array = arrow_array::StringArray::from(buyer_ids);
        let seller_id_array = arrow_array::StringArray::from(seller_ids);
        let price_array = arrow_array::Int64Array::from(prices);
        let quantity_array = arrow_array::Int64Array::from(quantities);
        let timestamp_array = arrow_array::Int64Array::from(timestamps);
        let buyer_order_id_array = arrow_array::StringArray::from(buyer_order_ids);
        let seller_order_id_array = arrow_array::StringArray::from(seller_order_ids);

        // Create schema
        let schema = Arc::new(arrow_schema::Schema::new(vec![
            arrow_schema::Field::new("trade_id", arrow_schema::DataType::Utf8, false),
            arrow_schema::Field::new("surface_id", arrow_schema::DataType::Utf8, false),
            arrow_schema::Field::new("buyer_id", arrow_schema::DataType::Utf8, false),
            arrow_schema::Field::new("seller_id", arrow_schema::DataType::Utf8, false),
            arrow_schema::Field::new("price", arrow_schema::DataType::Int64, false),
            arrow_schema::Field::new("quantity", arrow_schema::DataType::Int64, false),
            arrow_schema::Field::new("timestamp", arrow_schema::DataType::Int64, false),
            arrow_schema::Field::new("buyer_order_id", arrow_schema::DataType::Utf8, false),
            arrow_schema::Field::new("seller_order_id", arrow_schema::DataType::Utf8, false),
        ]));

        // Create record batch
        let batch = arrow_array::RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(trade_id_array),
                Arc::new(surface_id_array),
                Arc::new(buyer_id_array),
                Arc::new(seller_id_array),
                Arc::new(price_array),
                Arc::new(quantity_array),
                Arc::new(timestamp_array),
                Arc::new(buyer_order_id_array),
                Arc::new(seller_order_id_array),
            ],
        )?;

        // Write to Parquet
        let path = self.config.output_dir.join(filename);
        let file = File::create(&path)?;

        let props = WriterProperties::builder()
            .set_compression(self.config.compression.to_parquet())
            .build();

        let mut writer = ArrowWriter::try_new(file, schema, Some(props))?;
        writer.write(&batch)?;
        writer.close()?;

        info!(
            path = ?path,
            records = trades.len(),
            "Exported trades to Parquet"
        );

        Ok(path)
    }

    /// Export orders to Parquet using Arrow
    pub fn export_orders(&self, orders: &[OrderRecord], filename: &str) -> Result<PathBuf> {
        // Build Arrow arrays
        let order_ids: Vec<&str> = orders.iter().map(|o| o.order_id.as_str()).collect();
        let surface_ids: Vec<&str> = orders.iter().map(|o| o.surface_id.as_str()).collect();
        let hedger_ids: Vec<&str> = orders.iter().map(|o| o.hedger_id.as_str()).collect();
        let sides: Vec<&str> = orders.iter().map(|o| o.side.as_str()).collect();
        let order_types: Vec<&str> = orders.iter().map(|o| o.order_type.as_str()).collect();
        let quantities: Vec<i64> = orders.iter().map(|o| o.quantity).collect();
        let prices: Vec<Option<i64>> = orders.iter().map(|o| o.price).collect();
        let statuses: Vec<&str> = orders.iter().map(|o| o.status.as_str()).collect();
        let filled_quantities: Vec<i64> = orders.iter().map(|o| o.filled_quantity).collect();
        let created_ats: Vec<i64> = orders.iter().map(|o| o.created_at).collect();
        let updated_ats: Vec<i64> = orders.iter().map(|o| o.updated_at).collect();

        // Create Arrow arrays
        let order_id_array = arrow_array::StringArray::from(order_ids);
        let surface_id_array = arrow_array::StringArray::from(surface_ids);
        let hedger_id_array = arrow_array::StringArray::from(hedger_ids);
        let side_array = arrow_array::StringArray::from(sides);
        let order_type_array = arrow_array::StringArray::from(order_types);
        let quantity_array = arrow_array::Int64Array::from(quantities);
        let price_array = arrow_array::Int64Array::from(prices);
        let status_array = arrow_array::StringArray::from(statuses);
        let filled_quantity_array = arrow_array::Int64Array::from(filled_quantities);
        let created_at_array = arrow_array::Int64Array::from(created_ats);
        let updated_at_array = arrow_array::Int64Array::from(updated_ats);

        // Create schema
        let schema = Arc::new(arrow_schema::Schema::new(vec![
            arrow_schema::Field::new("order_id", arrow_schema::DataType::Utf8, false),
            arrow_schema::Field::new("surface_id", arrow_schema::DataType::Utf8, false),
            arrow_schema::Field::new("hedger_id", arrow_schema::DataType::Utf8, false),
            arrow_schema::Field::new("side", arrow_schema::DataType::Utf8, false),
            arrow_schema::Field::new("order_type", arrow_schema::DataType::Utf8, false),
            arrow_schema::Field::new("quantity", arrow_schema::DataType::Int64, false),
            arrow_schema::Field::new("price", arrow_schema::DataType::Int64, true),
            arrow_schema::Field::new("status", arrow_schema::DataType::Utf8, false),
            arrow_schema::Field::new("filled_quantity", arrow_schema::DataType::Int64, false),
            arrow_schema::Field::new("created_at", arrow_schema::DataType::Int64, false),
            arrow_schema::Field::new("updated_at", arrow_schema::DataType::Int64, false),
        ]));

        // Create record batch
        let batch = arrow_array::RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(order_id_array),
                Arc::new(surface_id_array),
                Arc::new(hedger_id_array),
                Arc::new(side_array),
                Arc::new(order_type_array),
                Arc::new(quantity_array),
                Arc::new(price_array),
                Arc::new(status_array),
                Arc::new(filled_quantity_array),
                Arc::new(created_at_array),
                Arc::new(updated_at_array),
            ],
        )?;

        // Write to Parquet
        let path = self.config.output_dir.join(filename);
        let file = File::create(&path)?;

        let props = WriterProperties::builder()
            .set_compression(self.config.compression.to_parquet())
            .build();

        let mut writer = ArrowWriter::try_new(file, schema, Some(props))?;
        writer.write(&batch)?;
        writer.close()?;

        info!(
            path = ?path,
            records = orders.len(),
            "Exported orders to Parquet"
        );

        Ok(path)
    }

    /// Export positions to Parquet using Arrow
    pub fn export_positions(&self, positions: &[PositionRecord], filename: &str) -> Result<PathBuf> {
        // Build Arrow arrays
        let hedger_ids: Vec<&str> = positions.iter().map(|p| p.hedger_id.as_str()).collect();
        let surface_ids: Vec<&str> = positions.iter().map(|p| p.surface_id.as_str()).collect();
        let position_types: Vec<&str> = positions.iter().map(|p| p.position_type.as_str()).collect();
        let quantities: Vec<i64> = positions.iter().map(|p| p.quantity).collect();
        let average_prices: Vec<i64> = positions.iter().map(|p| p.average_price).collect();
        let unrealized_pnls: Vec<i64> = positions.iter().map(|p| p.unrealized_pnl).collect();
        let realized_pnls: Vec<i64> = positions.iter().map(|p| p.realized_pnl).collect();
        let last_updateds: Vec<i64> = positions.iter().map(|p| p.last_updated).collect();

        // Create Arrow arrays
        let hedger_id_array = arrow_array::StringArray::from(hedger_ids);
        let surface_id_array = arrow_array::StringArray::from(surface_ids);
        let position_type_array = arrow_array::StringArray::from(position_types);
        let quantity_array = arrow_array::Int64Array::from(quantities);
        let average_price_array = arrow_array::Int64Array::from(average_prices);
        let unrealized_pnl_array = arrow_array::Int64Array::from(unrealized_pnls);
        let realized_pnl_array = arrow_array::Int64Array::from(realized_pnls);
        let last_updated_array = arrow_array::Int64Array::from(last_updateds);

        // Create schema
        let schema = Arc::new(arrow_schema::Schema::new(vec![
            arrow_schema::Field::new("hedger_id", arrow_schema::DataType::Utf8, false),
            arrow_schema::Field::new("surface_id", arrow_schema::DataType::Utf8, false),
            arrow_schema::Field::new("position_type", arrow_schema::DataType::Utf8, false),
            arrow_schema::Field::new("quantity", arrow_schema::DataType::Int64, false),
            arrow_schema::Field::new("average_price", arrow_schema::DataType::Int64, false),
            arrow_schema::Field::new("unrealized_pnl", arrow_schema::DataType::Int64, false),
            arrow_schema::Field::new("realized_pnl", arrow_schema::DataType::Int64, false),
            arrow_schema::Field::new("last_updated", arrow_schema::DataType::Int64, false),
        ]));

        // Create record batch
        let batch = arrow_array::RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(hedger_id_array),
                Arc::new(surface_id_array),
                Arc::new(position_type_array),
                Arc::new(quantity_array),
                Arc::new(average_price_array),
                Arc::new(unrealized_pnl_array),
                Arc::new(realized_pnl_array),
                Arc::new(last_updated_array),
            ],
        )?;

        // Write to Parquet
        let path = self.config.output_dir.join(filename);
        let file = File::create(&path)?;

        let props = WriterProperties::builder()
            .set_compression(self.config.compression.to_parquet())
            .build();

        let mut writer = ArrowWriter::try_new(file, schema, Some(props))?;
        writer.write(&batch)?;
        writer.close()?;

        info!(
            path = ?path,
            records = positions.len(),
            "Exported positions to Parquet"
        );

        Ok(path)
    }

    /// Get the output directory
    pub fn output_dir(&self) -> &Path {
        &self.config.output_dir
    }

    /// Generate a filename with optional date partition
    pub fn generate_filename(&self, base_name: &str, extension: &str) -> String {
        if self.config.partition_by_date {
            let date = Utc::now().format("%Y-%m-%d");
            format!("{}_{}.{}", base_name, date, extension)
        } else {
            format!("{}.{}", base_name, extension)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

    fn create_test_exporter() -> (ParquetExporter, tempfile::TempDir) {
        let temp_dir = tempdir().unwrap();
        let config = ExportConfig {
            output_dir: temp_dir.path().to_path_buf(),
            compression: CompressionType::Snappy,
            max_rows_per_file: 1000,
            partition_by_date: false,
        };
        let exporter = ParquetExporter::new(config).unwrap();
        (exporter, temp_dir)
    }

    #[test]
    fn test_export_trades() {
        let (exporter, _temp_dir) = create_test_exporter();

        let trades = vec![
            TradeRecord {
                trade_id: "trade-1".to_string(),
                surface_id: "SURFACE-1".to_string(),
                buyer_id: "buyer-1".to_string(),
                seller_id: "seller-1".to_string(),
                price: 5000,
                quantity: 100,
                timestamp: 1700000000,
                buyer_order_id: "order-1".to_string(),
                seller_order_id: "order-2".to_string(),
            },
            TradeRecord {
                trade_id: "trade-2".to_string(),
                surface_id: "SURFACE-1".to_string(),
                buyer_id: "buyer-2".to_string(),
                seller_id: "seller-2".to_string(),
                price: 5100,
                quantity: 50,
                timestamp: 1700000001,
                buyer_order_id: "order-3".to_string(),
                seller_order_id: "order-4".to_string(),
            },
        ];

        let path = exporter.export_trades(&trades, "trades.parquet").unwrap();
        assert!(path.exists());

        // Verify file is valid parquet
        let file = File::open(&path).unwrap();
        let reader = ParquetRecordBatchReaderBuilder::try_new(file).unwrap();
        assert!(reader.metadata().file_metadata().num_rows() > 0);
    }

    #[test]
    fn test_export_orders() {
        let (exporter, _temp_dir) = create_test_exporter();

        let orders = vec![
            OrderRecord {
                order_id: "order-1".to_string(),
                surface_id: "SURFACE-1".to_string(),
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
        ];

        let path = exporter.export_orders(&orders, "orders.parquet").unwrap();
        assert!(path.exists());
    }

    #[test]
    fn test_export_positions() {
        let (exporter, _temp_dir) = create_test_exporter();

        let positions = vec![
            PositionRecord {
                hedger_id: "hedger-1".to_string(),
                surface_id: "SURFACE-1".to_string(),
                position_type: "IntervalClaim".to_string(),
                quantity: 100,
                average_price: 5000,
                unrealized_pnl: 500,
                realized_pnl: 0,
                last_updated: 1700000000,
            },
        ];

        let path = exporter.export_positions(&positions, "positions.parquet").unwrap();
        assert!(path.exists());
    }

    #[test]
    fn test_empty_export() {
        let (exporter, _temp_dir) = create_test_exporter();

        // Empty trades should still create valid file
        let path = exporter.export_trades(&[], "empty_trades.parquet").unwrap();
        assert!(path.exists());
    }

    #[test]
    fn test_filename_generation() {
        let temp_dir = tempdir().unwrap();

        // Without date partition
        let config = ExportConfig {
            output_dir: temp_dir.path().to_path_buf(),
            partition_by_date: false,
            ..Default::default()
        };
        let exporter = ParquetExporter::new(config).unwrap();
        assert_eq!(exporter.generate_filename("trades", "parquet"), "trades.parquet");

        // With date partition
        let config = ExportConfig {
            output_dir: temp_dir.path().to_path_buf(),
            partition_by_date: true,
            ..Default::default()
        };
        let exporter = ParquetExporter::new(config).unwrap();
        let filename = exporter.generate_filename("trades", "parquet");
        assert!(filename.starts_with("trades_"));
        assert!(filename.ends_with(".parquet"));
    }
}
