use thiserror::Error;

/// Core EventIndex error types
#[derive(Error, Debug)]
pub enum EventIndexError {
    // Storage errors
    #[error("Storage error: {0}")]
    Storage(#[from] sled::Error),
    
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),
    
    // Serialization errors
    #[error("Serialization error: {0}")]
    Serialization(#[from] bincode::Error),
    
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    
    // Cryptography errors
    #[error("Cryptography error: {0}")]
    Crypto(String),
    
    #[error("Signature verification failed: {0}")]
    SignatureVerification(String),
    
    // Networking errors
    #[error("Network error: {0}")]
    Network(String),
    
    #[error("Message transport error: {0}")]
    Transport(String),
    
    // Business logic errors
    #[error("Order validation failed: {0}")]
    OrderValidation(String),
    
    #[error("Compliance violation: {0}")]
    ComplianceViolation(String),
    
    #[error("Insufficient liquidity")]
    InsufficientLiquidity,
    
    #[error("Surface not found: {0}")]
    SurfaceNotFound(String),
    
    #[error("Hedger not found: {0}")]
    HedgerNotFound(String),
    
    #[error("Order not found: {0}")]
    OrderNotFound(String),
    
    #[error("Position not found")]
    PositionNotFound,
    
    // Policy and compliance errors
    #[error("Policy violation: {0}")]
    PolicyViolation(String),
    
    #[error("Taxonomy blocked: {0}")]
    TaxonomyBlocked(String),
    
    #[error("Jurisdiction blocked: {0}")]
    JurisdictionBlocked(String),
    
    #[error("MNPI violation: {0}")]
    MNPIViolation(String),
    
    #[error("Position limit exceeded")]
    PositionLimitExceeded,
    
    // Oracle and resolution errors
    #[error("Oracle feed error: {0}")]
    OracleFeed(String),
    
    #[error("Resolution pending")]
    ResolutionPending,
    
    #[error("Resolution disputed")]
    ResolutionDisputed,
    
    #[error("Resolution failed: {0}")]
    ResolutionFailed(String),
    
    // Configuration errors
    #[error("Configuration error: {0}")]
    Configuration(String),
    
    #[error("Module not found: {0}")]
    ModuleNotFound(String),
    
    #[error("Feature not enabled: {0}")]
    FeatureNotEnabled(String),
    
    // API errors
    #[error("Authentication failed")]
    AuthenticationFailed,
    
    #[error("Authorization failed")]
    AuthorizationFailed,
    
    #[error("Rate limit exceeded")]
    RateLimitExceeded,
    
    #[error("Invalid request: {0}")]
    InvalidRequest(String),
    
    // Internal errors
    #[error("Internal error: {0}")]
    Internal(String),
    
    #[error("Not implemented: {0}")]
    NotImplemented(String),
    
    #[error("Timeout")]
    Timeout,
}

/// Result type alias for EventIndex operations
pub type Result<T> = std::result::Result<T, EventIndexError>;

/// Error context helpers
impl EventIndexError {
    pub fn crypto(msg: impl Into<String>) -> Self {
        Self::Crypto(msg.into())
    }
    
    pub fn network(msg: impl Into<String>) -> Self {
        Self::Network(msg.into())
    }
    
    pub fn transport(msg: impl Into<String>) -> Self {
        Self::Transport(msg.into())
    }
    
    pub fn order_validation(msg: impl Into<String>) -> Self {
        Self::OrderValidation(msg.into())
    }
    
    pub fn compliance_violation(msg: impl Into<String>) -> Self {
        Self::ComplianceViolation(msg.into())
    }
    
    pub fn surface_not_found(surface_id: impl Into<String>) -> Self {
        Self::SurfaceNotFound(surface_id.into())
    }
    
    pub fn hedger_not_found(hedger_id: impl Into<String>) -> Self {
        Self::HedgerNotFound(hedger_id.into())
    }
    
    pub fn order_not_found(order_id: impl Into<String>) -> Self {
        Self::OrderNotFound(order_id.into())
    }
    
    pub fn policy_violation(msg: impl Into<String>) -> Self {
        Self::PolicyViolation(msg.into())
    }
    
    pub fn taxonomy_blocked(taxonomy: impl Into<String>) -> Self {
        Self::TaxonomyBlocked(taxonomy.into())
    }
    
    pub fn jurisdiction_blocked(jurisdiction: impl Into<String>) -> Self {
        Self::JurisdictionBlocked(jurisdiction.into())
    }
    
    pub fn mnpi_violation(msg: impl Into<String>) -> Self {
        Self::MNPIViolation(msg.into())
    }
    
    pub fn oracle_feed(msg: impl Into<String>) -> Self {
        Self::OracleFeed(msg.into())
    }
    
    pub fn resolution_failed(msg: impl Into<String>) -> Self {
        Self::ResolutionFailed(msg.into())
    }
    
    pub fn configuration(msg: impl Into<String>) -> Self {
        Self::Configuration(msg.into())
    }
    
    pub fn module_not_found(module: impl Into<String>) -> Self {
        Self::ModuleNotFound(module.into())
    }
    
    pub fn feature_not_enabled(feature: impl Into<String>) -> Self {
        Self::FeatureNotEnabled(feature.into())
    }
    
    pub fn invalid_request(msg: impl Into<String>) -> Self {
        Self::InvalidRequest(msg.into())
    }
    
    pub fn internal(msg: impl Into<String>) -> Self {
        Self::Internal(msg.into())
    }
    
    pub fn not_implemented(feature: impl Into<String>) -> Self {
        Self::NotImplemented(feature.into())
    }
}

/// HTTP status code mapping for API errors
impl EventIndexError {
    pub fn http_status(&self) -> u16 {
        match self {
            Self::AuthenticationFailed => 401,
            Self::AuthorizationFailed => 403,
            Self::RateLimitExceeded => 429,
            Self::InvalidRequest(_) => 400,
            Self::SurfaceNotFound(_) => 404,
            Self::HedgerNotFound(_) => 404,
            Self::OrderNotFound(_) => 404,
            Self::PositionNotFound => 404,
            Self::ComplianceViolation(_) => 403,
            Self::PolicyViolation(_) => 403,
            Self::TaxonomyBlocked(_) => 403,
            Self::JurisdictionBlocked(_) => 403,
            Self::MNPIViolation(_) => 403,
            Self::PositionLimitExceeded => 403,
            Self::OrderValidation(_) => 422,
            Self::InsufficientLiquidity => 422,
            Self::ResolutionPending => 202,
            Self::ResolutionDisputed => 409,
            Self::Timeout => 408,
            Self::FeatureNotEnabled(_) => 501,
            Self::NotImplemented(_) => 501,
            _ => 500,
        }
    }
}

/// Error response for API
#[derive(serde::Serialize, serde::Deserialize, Debug)]
pub struct ErrorResponse {
    pub error: String,
    pub error_type: String,
    pub details: Option<serde_json::Value>,
    pub timestamp: chrono::DateTime<chrono::Utc>,
}

impl ErrorResponse {
    pub fn from_error(error: &EventIndexError) -> Self {
        Self {
            error: error.to_string(),
            error_type: match error {
                EventIndexError::Storage(_) => "storage".to_string(),
                EventIndexError::Database(_) => "database".to_string(),
                EventIndexError::Serialization(_) => "serialization".to_string(),
                EventIndexError::Json(_) => "json".to_string(),
                EventIndexError::Crypto(_) => "crypto".to_string(),
                EventIndexError::SignatureVerification(_) => "signature_verification".to_string(),
                EventIndexError::Network(_) => "network".to_string(),
                EventIndexError::Transport(_) => "transport".to_string(),
                EventIndexError::OrderValidation(_) => "order_validation".to_string(),
                EventIndexError::ComplianceViolation(_) => "compliance_violation".to_string(),
                EventIndexError::InsufficientLiquidity => "insufficient_liquidity".to_string(),
                EventIndexError::SurfaceNotFound(_) => "surface_not_found".to_string(),
                EventIndexError::HedgerNotFound(_) => "hedger_not_found".to_string(),
                EventIndexError::OrderNotFound(_) => "order_not_found".to_string(),
                EventIndexError::PositionNotFound => "position_not_found".to_string(),
                EventIndexError::PolicyViolation(_) => "policy_violation".to_string(),
                EventIndexError::TaxonomyBlocked(_) => "taxonomy_blocked".to_string(),
                EventIndexError::JurisdictionBlocked(_) => "jurisdiction_blocked".to_string(),
                EventIndexError::MNPIViolation(_) => "mnpi_violation".to_string(),
                EventIndexError::PositionLimitExceeded => "position_limit_exceeded".to_string(),
                EventIndexError::OracleFeed(_) => "oracle_feed".to_string(),
                EventIndexError::ResolutionPending => "resolution_pending".to_string(),
                EventIndexError::ResolutionDisputed => "resolution_disputed".to_string(),
                EventIndexError::ResolutionFailed(_) => "resolution_failed".to_string(),
                EventIndexError::Configuration(_) => "configuration".to_string(),
                EventIndexError::ModuleNotFound(_) => "module_not_found".to_string(),
                EventIndexError::FeatureNotEnabled(_) => "feature_not_enabled".to_string(),
                EventIndexError::AuthenticationFailed => "authentication_failed".to_string(),
                EventIndexError::AuthorizationFailed => "authorization_failed".to_string(),
                EventIndexError::RateLimitExceeded => "rate_limit_exceeded".to_string(),
                EventIndexError::InvalidRequest(_) => "invalid_request".to_string(),
                EventIndexError::Internal(_) => "internal".to_string(),
                EventIndexError::NotImplemented(_) => "not_implemented".to_string(),
                EventIndexError::Timeout => "timeout".to_string(),
            },
            details: None,
            timestamp: chrono::Utc::now(),
        }
    }
    
    pub fn with_details(mut self, details: serde_json::Value) -> Self {
        self.details = Some(details);
        self
    }
}
