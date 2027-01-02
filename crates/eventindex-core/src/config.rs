use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub system: SystemConfig,
    pub messaging: MessagingConfig,
    pub storage: StorageConfig,
    pub crypto: CryptoConfig,
    pub modules: ModulesConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemConfig {
    pub node_id: String,
    pub cluster_name: String,
    pub bind_address: String,
    pub api_port: u16,
    pub metrics_port: u16,
    pub health_check_interval_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessagingConfig {
    pub control_endpoint: String,
    pub market_data_endpoint: String,
    pub audit_endpoint: String,
    pub oracle_endpoint: String,
    pub connection_timeout_ms: u64,
    pub reconnection_interval_ms: u64,
    pub max_message_size: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageConfig {
    pub sled_path: String,
    pub max_cache_size: u64,
    pub sync_interval_secs: u64,
    pub snapshot_interval_secs: u64,
    pub parquet_export_path: String,
    pub s3_bucket: Option<String>,
    pub postgres_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CryptoConfig {
    /// Deprecated: hex seed for deterministic keys. Keeps the root secret in
    /// the configuration file; use the keystore, or
    /// `EVENTINDEX_KEY_DERIVATION_SEED` for tests.
    pub key_derivation_seed: Option<String>,
    /// Directory holding one signing key and one public key history per
    /// domain (see `eventindex_shared::FileKeyStore`).
    pub keystore_path: String,
    pub rotate_keys_interval_hours: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModulesConfig {
    pub market_engine: Option<MarketEngineConfig>,
    pub compliance_router: Option<ComplianceRouterConfig>,
    pub oracle: Option<OracleConfig>,
    pub data_engine: Option<DataEngineConfig>,
    pub api_gateway: Option<ApiGatewayConfig>,
    pub audit: Option<AuditConfig>,
    pub reporting: Option<ReportingConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketEngineConfig {
    pub tick_size: f64,
    pub min_order_quantity: u64,
    pub max_order_quantity: u64,
    pub order_timeout_secs: u64,
    pub matching_interval_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComplianceRouterConfig {
    pub policy_refresh_interval_secs: u64,
    pub wasm_module_timeout_ms: u64,
    pub max_wasm_memory_mb: u32,
    /// Surface taxonomies blocked in addition to the policy defaults.
    pub blocked_taxonomies: Vec<String>,
    /// ISO 3166-1 alpha-2 codes where retail participation is blocked.
    /// `EU` is accepted as shorthand for the EU member states in the policy.
    pub blocked_jurisdictions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OracleConfig {
    pub feed_sources: HashMap<String, FeedSourceConfig>,
    pub aggregation_window_secs: u64,
    pub min_confidence_threshold: f64,
    pub dispute_window_hours: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedSourceConfig {
    pub source_type: String, // "http", "websocket", "manual"
    pub endpoint: Option<String>,
    pub api_key: Option<String>,
    pub refresh_interval_secs: u64,
    pub reliability_weight: f64,
    /// Hex-encoded Ed25519 public keys allowed to sign feeds for this
    /// source. The table key under `feed_sources` is the source id
    /// (`FeedSource::primary_id()`). Feeds from a source with no keys are
    /// rejected.
    #[serde(default)]
    pub publisher_keys: Vec<String>,
    /// Whether these keys belong to a first-party adjudicator. Only such
    /// keys may sign `FeedSource::FirstParty` feeds.
    #[serde(default)]
    pub first_party_adjudicator: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataEngineConfig {
    pub duckdb_path: String,
    pub parquet_batch_size: u32,
    pub analytics_refresh_interval_secs: u64,
    pub forecasting_models: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiGatewayConfig {
    pub rest_port: u16,
    pub grpc_port: u16,
    pub websocket_port: u16,
    pub max_connections: u32,
    pub rate_limit_per_minute: u32,
    pub cors_origins: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditConfig {
    pub batch_size: u32,
    pub flush_interval_secs: u64,
    pub retention_days: u32,
    pub compression_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportingConfig {
    pub output_path: String,
    pub daily_reports_enabled: bool,
    pub weekly_reports_enabled: bool,
    pub cftc_reporting_enabled: bool,
    pub export_formats: Vec<String>, // "json", "csv", "xml"
}

impl Default for Config {
    fn default() -> Self {
        Self {
            system: SystemConfig {
                node_id: uuid::Uuid::new_v4().to_string(),
                cluster_name: "eventindex-cluster".to_string(),
                bind_address: "127.0.0.1".to_string(),
                api_port: 8080,
                metrics_port: 9090,
                health_check_interval_secs: 30,
            },
            messaging: MessagingConfig {
                control_endpoint: "tcp://127.0.0.1:5555".to_string(),
                market_data_endpoint: "tcp://127.0.0.1:5556".to_string(),
                audit_endpoint: "tcp://127.0.0.1:5557".to_string(),
                oracle_endpoint: "tcp://127.0.0.1:5558".to_string(),
                connection_timeout_ms: 5000,
                reconnection_interval_ms: 1000,
                max_message_size: 1024 * 1024, // 1MB
            },
            storage: StorageConfig {
                sled_path: "./data/sled".to_string(),
                max_cache_size: 1024 * 1024 * 1024, // 1GB
                sync_interval_secs: 60,
                snapshot_interval_secs: 3600,
                parquet_export_path: "./data/exports".to_string(),
                s3_bucket: None,
                postgres_url: None,
            },
            crypto: CryptoConfig {
                key_derivation_seed: None,
                keystore_path: "./keys".to_string(),
                rotate_keys_interval_hours: None,
            },
            modules: ModulesConfig {
                market_engine: Some(MarketEngineConfig {
                    tick_size: 0.01,
                    min_order_quantity: 1,
                    max_order_quantity: 1_000_000,
                    order_timeout_secs: 86400, // 24 hours
                    matching_interval_ms: 100,
                }),
                compliance_router: Some(ComplianceRouterConfig {
                    policy_refresh_interval_secs: 300, // 5 minutes
                    wasm_module_timeout_ms: 1000,
                    max_wasm_memory_mb: 32,
                    blocked_taxonomies: vec![
                        "sports".to_string(),
                        "entertainment".to_string(),
                        "crime".to_string(),
                        "assassination".to_string(),
                        "mass-casualty".to_string(),
                        "lottery".to_string(),
                        "youth".to_string(),
                    ],
                    blocked_jurisdictions: vec![
                        "GB".to_string(),
                        "EU".to_string(),
                        "CA".to_string(),
                        "AU".to_string(),
                        "SG".to_string(),
                    ],
                }),
                oracle: Some(OracleConfig {
                    feed_sources: HashMap::new(),
                    aggregation_window_secs: 300, // 5 minutes
                    min_confidence_threshold: 0.7,
                    dispute_window_hours: 24,
                }),
                data_engine: Some(DataEngineConfig {
                    duckdb_path: "./data/analytics.duckdb".to_string(),
                    parquet_batch_size: 10000,
                    analytics_refresh_interval_secs: 3600, // 1 hour
                    forecasting_models: vec!["bayesian".to_string(), "ensemble".to_string()],
                }),
                api_gateway: Some(ApiGatewayConfig {
                    rest_port: 8080,
                    grpc_port: 8081,
                    websocket_port: 8082,
                    max_connections: 1000,
                    rate_limit_per_minute: 1000,
                    cors_origins: Vec::new(),
                }),
                audit: Some(AuditConfig {
                    batch_size: 1000,
                    flush_interval_secs: 60,
                    retention_days: 2555, // 7 years
                    compression_enabled: true,
                }),
                reporting: Some(ReportingConfig {
                    output_path: "./reports".to_string(),
                    daily_reports_enabled: true,
                    weekly_reports_enabled: true,
                    cftc_reporting_enabled: true,
                    export_formats: vec!["json".to_string(), "csv".to_string()],
                }),
            },
        }
    }
}

impl Config {
    /// Load configuration from TOML file
    pub fn load<P: AsRef<Path>>(path: P) -> Result<Self> {
        let path = path.as_ref();

        if !path.exists() {
            // Create default configuration file
            let default_config = Config::default();
            let toml_content = toml::to_string_pretty(&default_config)?;
            std::fs::write(path, toml_content)?;
            tracing::info!("Created default configuration file at: {}", path.display());
            return Ok(default_config);
        }

        let content = std::fs::read_to_string(path)?;
        let config: Config = toml::from_str(&content)
            .map_err(|e| anyhow!("Failed to parse configuration file: {}", e))?;

        // Validate configuration
        config.validate()?;

        Ok(config)
    }

    /// Validate configuration values
    pub fn validate(&self) -> Result<()> {
        // Validate ports
        if self.system.api_port == 0 || self.system.metrics_port == 0 {
            return Err(anyhow!("Port numbers must be greater than 0"));
        }

        // Validate messaging endpoints
        if self.messaging.control_endpoint.is_empty() {
            return Err(anyhow!("Control endpoint cannot be empty"));
        }

        // Validate storage paths
        if self.storage.sled_path.is_empty() {
            return Err(anyhow!("Sled path cannot be empty"));
        }

        if let Some(compliance) = &self.modules.compliance_router {
            for code in &compliance.blocked_jurisdictions {
                validate_jurisdiction_code(code)?;
            }
        }

        // Create necessary directories
        std::fs::create_dir_all(&self.storage.sled_path)?;
        std::fs::create_dir_all(&self.storage.parquet_export_path)?;
        // The keystore directory is created (mode 0700) when keys are loaded.
        if self.crypto.keystore_path.trim().is_empty() {
            return Err(anyhow!("[crypto].keystore_path cannot be empty"));
        }

        if let Some(reporting_config) = &self.modules.reporting {
            std::fs::create_dir_all(&reporting_config.output_path)?;
        }

        tracing::info!("Configuration validation passed");
        Ok(())
    }
}

/// Check that a configured jurisdiction is an ISO 3166-1 alpha-2 code.
///
/// `UK` is rejected with a pointer to `GB`; `EU` is allowed as a group code.
fn validate_jurisdiction_code(code: &str) -> Result<()> {
    let upper = code.trim().to_ascii_uppercase();
    if upper == "UK" {
        return Err(anyhow!(
            "blocked_jurisdictions: 'UK' is not ISO 3166-1 alpha-2; use 'GB'"
        ));
    }
    if upper.len() != 2 || !upper.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(anyhow!(
            "blocked_jurisdictions: '{}' is not an ISO 3166-1 alpha-2 code",
            code
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_config(mut cfg: Config) -> (tempfile::TempDir, Config) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().to_string();
        cfg.storage.sled_path = format!("{root}/sled");
        cfg.storage.parquet_export_path = format!("{root}/exports");
        cfg.crypto.keystore_path = format!("{root}/keys");
        if let Some(r) = cfg.modules.reporting.as_mut() {
            r.output_path = format!("{root}/reports");
        }
        (dir, cfg)
    }

    #[test]
    fn default_blocked_jurisdictions_are_iso_alpha2() {
        let cfg = Config::default();
        let codes = &cfg
            .modules
            .compliance_router
            .as_ref()
            .unwrap()
            .blocked_jurisdictions;
        assert!(codes.contains(&"GB".to_string()));
        assert!(!codes.contains(&"UK".to_string()));
        for code in codes {
            validate_jurisdiction_code(code).unwrap();
        }
    }

    #[test]
    fn shipped_eventindex_toml_parses_and_uses_iso_codes() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../eventindex.toml");
        let raw = std::fs::read_to_string(path).unwrap();
        let cfg: Config = toml::from_str(&raw).unwrap();
        let compliance = cfg.modules.compliance_router.as_ref().unwrap();
        assert!(compliance.blocked_jurisdictions.contains(&"GB".to_string()));
        for code in &compliance.blocked_jurisdictions {
            validate_jurisdiction_code(code).unwrap();
        }
        let (_dir, cfg) = temp_config(cfg);
        cfg.validate().unwrap();
    }

    #[test]
    fn validate_rejects_uk_jurisdiction() {
        let (_dir, mut cfg) = temp_config(Config::default());
        cfg.modules
            .compliance_router
            .as_mut()
            .unwrap()
            .blocked_jurisdictions = vec!["UK".to_string()];
        let err = cfg.validate().unwrap_err().to_string();
        assert!(err.contains("GB"), "{err}");
    }
}
